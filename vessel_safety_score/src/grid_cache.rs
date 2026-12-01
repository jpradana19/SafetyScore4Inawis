//! Write / publish `safety_score.zarr` (time × lat × lon × 4 classes).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use ndarray::Array2;
use zarrs::array::data_type::{float32, float64, int32};
use zarrs::array::{Array, ArrayBuilder};
use zarrs::filesystem::FilesystemStore;
use zarrs::group::GroupBuilder;

use crate::baserun::SAFETY_SCORE_ZARR;
use crate::publish::publish_dir_rename;
use crate::score::SliceScores;
use crate::zarr_store::{open_fs_store, zpath};

pub const STAGING_NAME: &str = "safety_score.zarr.staging";
pub const SCORE_VARS: &[&str] = &["nelayan", "tongkang", "ferry", "kapal_besar"];

pub fn score_path(out_dir: &Path) -> PathBuf {
    out_dir.join(SAFETY_SCORE_ZARR)
}

pub struct SafetyScoreWriter {
    store: Arc<FilesystemStore>,
    staging: PathBuf,
    out_dir: PathBuf,
    arrays: Vec<(String, Array<FilesystemStore>)>,
    ntime: u64,
}

impl SafetyScoreWriter {
    pub fn create(
        out_dir: &Path,
        ntime: u64,
        nlat: u64,
        nlon: u64,
        time_hours: &[f64],
        lat: &[f64],
        lon: &[f64],
        root_attrs: serde_json::Map<String, serde_json::Value>,
    ) -> Result<Self> {
        let staging = out_dir.join(STAGING_NAME);
        if staging.exists() {
            fs::remove_dir_all(&staging)
                .with_context(|| format!("remove {}", staging.display()))?;
        }
        fs::create_dir_all(out_dir)?;
        let store = open_fs_store(&staging)?;

        let mut group = GroupBuilder::new()
            .build(store.clone(), "/")
            .context("create safety_score root group")?;
        *group.attributes_mut() = root_attrs;
        group.store_metadata()?;

        // time as int32 hours-since-1970 (match OFS)
        let time_i32: Vec<i32> = time_hours.iter().map(|h| *h as i32).collect();
        write_coord_i32(&store, "time", &time_i32)?;
        write_coord_f64(&store, "lat", lat)?;
        write_coord_f64(&store, "lon", lon)?;

        let chunk_t = 1u64;
        let chunk_y = 200u64.min(nlat).max(1);
        let chunk_x = 200u64.min(nlon).max(1);

        let mut arrays = Vec::new();
        for name in SCORE_VARS {
            let path = zpath(name);
            let mut builder = ArrayBuilder::new(
                vec![ntime, nlat, nlon],
                vec![chunk_t, chunk_y, chunk_x],
                float32(),
                f32::NAN,
            );
            builder
                .dimension_names(Some(["time", "lat", "lon"]))
                .attributes(
                    serde_json::json!({
                        "long_name": format!("Safety score {name}"),
                        "units": "0-100",
                        "_ARRAY_DIMENSIONS": ["time", "lat", "lon"],
                    })
                    .as_object()
                    .unwrap()
                    .clone(),
                );
            let arr = builder
                .build(store.clone(), &path)
                .with_context(|| format!("build {name}"))?;
            arr.store_metadata()?;
            arrays.push(((*name).to_string(), arr));
        }

        Ok(Self {
            store,
            staging,
            out_dir: out_dir.to_path_buf(),
            arrays,
            ntime,
        })
    }

    pub fn write_time_slice(&self, t_index: u64, scores: &SliceScores) -> Result<()> {
        if t_index >= self.ntime {
            anyhow::bail!("time index {t_index} >= ntime {}", self.ntime);
        }
        let map = [
            ("nelayan", &scores.nelayan),
            ("tongkang", &scores.tongkang),
            ("ferry", &scores.ferry),
            ("kapal_besar", &scores.kapal_besar),
        ];
        for (name, data) in map {
            let arr = self
                .arrays
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, a)| a)
                .with_context(|| format!("missing array {name}"))?;
            // store as [1, nlat, nlon] starting at [t,0,0]
            let view = data.view();
            // reshape to 3D view: ndarray Array2 -> store with start [t,0,0]
            let view3 = view.insert_axis(ndarray::Axis(0));
            arr.store_array_subset_ndarray(&[t_index, 0, 0], &view3)
                .with_context(|| format!("store {name} t={t_index}"))?;
        }
        Ok(())
    }

    pub fn publish(self) -> Result<PathBuf> {
        drop(self.arrays);
        drop(self.store);
        publish_dir_rename(&self.staging, &score_path(&self.out_dir))
    }
}

fn write_coord_f64(store: &Arc<FilesystemStore>, name: &str, data: &[f64]) -> Result<()> {
    let n = data.len() as u64;
    let mut builder = ArrayBuilder::new(vec![n], vec![n], float64(), f64::NAN);
    builder.dimension_names(Some([name])).attributes(
        serde_json::json!({ "_ARRAY_DIMENSIONS": [name] })
            .as_object()
            .unwrap()
            .clone(),
    );
    let arr = builder.build(store.clone(), &zpath(name))?;
    arr.store_metadata()?;
    let view = ndarray::Array1::from(data.to_vec());
    arr.store_array_subset_ndarray(&[0], &view.view())?;
    Ok(())
}

fn write_coord_i32(store: &Arc<FilesystemStore>, name: &str, data: &[i32]) -> Result<()> {
    let n = data.len() as u64;
    let mut builder = ArrayBuilder::new(vec![n], vec![n], int32(), 0i32);
    builder.dimension_names(Some([name])).attributes(
        serde_json::json!({
            "_ARRAY_DIMENSIONS": [name],
            "units": "hours since 1970-01-01",
            "calendar": "proleptic_gregorian",
        })
        .as_object()
        .unwrap()
        .clone(),
    );
    let arr = builder.build(store.clone(), &zpath(name))?;
    arr.store_metadata()?;
    let view = ndarray::Array1::from(data.to_vec());
    arr.store_array_subset_ndarray(&[0], &view.view())?;
    Ok(())
}

/// Bilinear sample helper for join API consumers (also used in tests).
pub fn sample_bilinear(
    grid: &Array2<f32>,
    lat: &[f64],
    lon: &[f64],
    y: f64,
    x: f64,
) -> Option<f32> {
    let nlat = lat.len();
    let nlon = lon.len();
    if nlat < 2 || nlon < 2 {
        return None;
    }
    if y < lat[0] || y > lat[nlat - 1] || x < lon[0] || x > lon[nlon - 1] {
        return None;
    }
    let i1 = lat.iter().position(|&v| v >= y).unwrap_or(nlat - 1).max(1);
    let j1 = lon.iter().position(|&v| v >= x).unwrap_or(nlon - 1).max(1);
    let i0 = i1 - 1;
    let j0 = j1 - 1;
    let ty = if (lat[i1] - lat[i0]).abs() < 1e-12 {
        0.0
    } else {
        (y - lat[i0]) / (lat[i1] - lat[i0])
    };
    let tx = if (lon[j1] - lon[j0]).abs() < 1e-12 {
        0.0
    } else {
        (x - lon[j0]) / (lon[j1] - lon[j0])
    };
    let v00 = grid[[i0, j0]];
    let v01 = grid[[i0, j1]];
    let v10 = grid[[i1, j0]];
    let v11 = grid[[i1, j1]];
    if v00.is_nan() || v01.is_nan() || v10.is_nan() || v11.is_nan() {
        let mut best = f32::NAN;
        let mut best_d = f64::INFINITY;
        for (ii, jj, vv) in [(i0, j0, v00), (i0, j1, v01), (i1, j0, v10), (i1, j1, v11)] {
            if vv.is_nan() {
                continue;
            }
            let d = (lat[ii] - y).hypot(lon[jj] - x);
            if d < best_d {
                best_d = d;
                best = vv;
            }
        }
        return if best.is_nan() { None } else { Some(best) };
    }
    let a = f64::from(v00) * (1.0 - tx) + f64::from(v01) * tx;
    let b = f64::from(v10) * (1.0 - tx) + f64::from(v11) * tx;
    Some((a * (1.0 - ty) + b * ty) as f32)
}
