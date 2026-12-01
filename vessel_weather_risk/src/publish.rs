//! Atomic publish of `risk.zarr` + `risk_manifest.json` + `latest/` + `_SUCCESS`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use ndarray::Array2;
use serde::Serialize;
use serde_json::{json, Value};
use zarrs::array::data_type::{float64, int32, uint8};
use zarrs::array::{Array, ArrayBuilder};
use zarrs::filesystem::FilesystemStore;
use zarrs::group::GroupBuilder;

use crate::baserun::SUCCESS_MARKER;
use crate::coefs::CutpointsConfig;
use crate::score::SliceLevels;
use crate::zarr_store::{open_fs_store, zpath};

pub const STAGING_NAME: &str = "risk.zarr.staging";
pub const RISK_ZARR_NAME: &str = "risk.zarr";
pub const MANIFEST: &str = "risk_manifest.json";
const MANIFEST_STAGING: &str = "risk_manifest.json.staging";
const MANIFEST_TMP: &str = "risk_manifest.json.tmp";

pub const RISK_VARS: &[&str] = &[
    "risk_nelayan",
    "risk_tongkang",
    "risk_ferry",
    "risk_kapalbesar",
];

pub const STATUS_IN_PROGRESS: &str = "in_progress";
pub const STATUS_COMPLETE: &str = "complete";
pub const STATUS_FAILED: &str = "failed";

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn remove_if_exists(path: &Path) -> Result<()> {
    if path.is_file() {
        fs::remove_file(path).with_context(|| format!("remove {}", path.display()))?;
    } else if path.is_dir() {
        fs::remove_dir_all(path).with_context(|| format!("remove {}", path.display()))?;
    }
    Ok(())
}

pub fn atomic_write_bytes(final_path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = final_path
        .parent()
        .with_context(|| format!("parent missing for {}", final_path.display()))?;
    fs::create_dir_all(parent).with_context(|| format!("create_dir {}", parent.display()))?;
    let tmp = parent.join(format!(
        "{}.tmp",
        final_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("out")
    ));
    {
        let mut f = fs::File::create(&tmp).with_context(|| format!("create {}", tmp.display()))?;
        f.write_all(bytes)
            .with_context(|| format!("write {}", tmp.display()))?;
        f.sync_all().ok();
    }
    fs::rename(&tmp, final_path)
        .with_context(|| format!("rename {} -> {}", tmp.display(), final_path.display()))?;
    Ok(())
}

pub fn atomic_write_string(final_path: &Path, body: &str) -> Result<()> {
    atomic_write_bytes(final_path, body.as_bytes())
}

pub fn atomic_write_json<T: Serialize>(final_path: &Path, value: &T) -> Result<()> {
    let body = serde_json::to_string_pretty(value)?;
    atomic_write_string(final_path, &body)
}

pub fn atomic_write_json_value(final_path: &Path, value: &Value) -> Result<()> {
    let body = serde_json::to_string_pretty(value)?;
    atomic_write_string(final_path, &body)
}

/// Write JSON via tmp+rename in the same directory (manifest path).
fn atomic_write_manifest_json(final_path: &Path, value: &Value) -> Result<()> {
    let parent = final_path
        .parent()
        .with_context(|| format!("manifest parent missing for {}", final_path.display()))?;
    fs::create_dir_all(parent).with_context(|| format!("create_dir {}", parent.display()))?;
    let tmp = parent.join(MANIFEST_TMP);
    let body = serde_json::to_string_pretty(value)?;
    fs::write(&tmp, &body).with_context(|| format!("write {}", tmp.display()))?;
    fs::rename(&tmp, final_path)
        .with_context(|| format!("rename {} -> {}", tmp.display(), final_path.display()))?;
    Ok(())
}

pub fn cleanup_staging(out_dir: &Path) -> Result<()> {
    remove_if_exists(&out_dir.join(STAGING_NAME))?;
    remove_if_exists(&out_dir.join(MANIFEST_STAGING))?;
    remove_if_exists(&out_dir.join(MANIFEST_TMP))?;
    Ok(())
}

pub fn write_in_progress(out_dir: &Path, baserun: &str) -> Result<()> {
    let value = json!({
        "status": STATUS_IN_PROGRESS,
        "baserun": baserun,
        "started_at_epoch": now_epoch_secs(),
        "risk_zarr": RISK_ZARR_NAME,
        "message": "vessel weather risk computation in progress",
    });
    atomic_write_manifest_json(&out_dir.join(MANIFEST), &value)
}

pub fn write_failed(out_dir: &Path, baserun: &str, error: &str) -> Result<()> {
    let value = json!({
        "status": STATUS_FAILED,
        "baserun": baserun,
        "failed_at_epoch": now_epoch_secs(),
        "error": error,
    });
    atomic_write_manifest_json(&out_dir.join(MANIFEST), &value)
}

pub fn publish_manifest(out_dir: &Path, value: &Value) -> Result<PathBuf> {
    let staging = out_dir.join(MANIFEST_STAGING);
    let final_path = out_dir.join(MANIFEST);
    remove_if_exists(&staging)?;
    atomic_write_manifest_json(&staging, value)?;
    fs::rename(&staging, &final_path).with_context(|| {
        format!(
            "publish manifest {} -> {}",
            staging.display(),
            final_path.display()
        )
    })?;
    Ok(final_path)
}

pub fn publish_dir_rename(staging: &Path, final_path: &Path) -> Result<PathBuf> {
    if !staging.is_dir() {
        anyhow::bail!("missing staging dir {}", staging.display());
    }
    let backup = PathBuf::from(format!("{}.replaced", final_path.display()));
    remove_if_exists(&backup)?;
    if final_path.exists() {
        fs::rename(final_path, &backup)
            .with_context(|| format!("backup {}", final_path.display()))?;
    }
    match fs::rename(staging, final_path) {
        Ok(()) => {
            let _ = remove_if_exists(&backup);
            Ok(final_path.to_path_buf())
        }
        Err(e) => {
            if backup.exists() && !final_path.exists() {
                let _ = fs::rename(&backup, final_path);
            }
            Err(e).with_context(|| format!("publish {}", final_path.display()))
        }
    }
}

pub fn latest_dir(output_root: &Path) -> PathBuf {
    output_root.join("latest")
}

pub fn write_baserun_pointer(latest: &Path, baserun: &str) -> Result<()> {
    fs::create_dir_all(latest).with_context(|| format!("create_dir {}", latest.display()))?;
    atomic_write_string(&latest.join("baserun.txt"), &format!("{baserun}\n"))
}

pub fn write_success_marker(out_dir: &Path) -> Result<()> {
    atomic_write_string(&out_dir.join(SUCCESS_MARKER), "ok\n")
}

pub fn build_complete_manifest(
    baserun: &str,
    wave_model: &Option<String>,
    flow_model: &Option<String>,
    atmos_model: &Option<String>,
    wave_grid_shape: &[u64],
    time_length: usize,
    day_hours: &[i32],
    cut: &CutpointsConfig,
    coefs_version: &str,
    source_wave_zarr: &str,
    elapsed_secs: f64,
) -> Value {
    json!({
        "status": STATUS_COMPLETE,
        "baserun": baserun,
        "completed_at_epoch": now_epoch_secs(),
        "elapsed_secs": elapsed_secs,
        "risk_zarr": RISK_ZARR_NAME,
        "method": cut.method,
        "temporal_aggregation": cut.temporal_aggregation,
        "risk_cutpoints": {
            "low": cut.low,
            "high": cut.high,
        },
        "encoding": {
            "nodata": cut.encoding.nodata,
            "low": cut.encoding.low,
            "moderate": cut.encoding.moderate,
            "high": cut.encoding.high,
        },
        "coefs_version": coefs_version,
        "wave_model": wave_model,
        "flow_model": flow_model,
        "atmos_model": atmos_model,
        "wave_grid_shape": wave_grid_shape,
        "time_length": time_length,
        "time_day_hours_utc": day_hours,
        "source_wave_zarr": source_wave_zarr,
        "risk_vars": RISK_VARS,
        "wind_units": "knot",
        "worker": env!("CARGO_PKG_NAME"),
        "version": env!("CARGO_PKG_VERSION"),
    })
}

fn write_coord_f64(store: &Arc<FilesystemStore>, name: &str, data: &[f64]) -> Result<()> {
    let n = data.len() as u64;
    let mut builder = ArrayBuilder::new(vec![n], vec![n], float64(), f64::NAN);
    builder.dimension_names(Some([name])).attributes(
        json!({ "_ARRAY_DIMENSIONS": [name] })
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
        json!({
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

/// Writes daily uint8 risk arrays under `risk.zarr.staging`, then renames to `risk.zarr`.
pub struct RiskZarrWriter {
    store: Arc<FilesystemStore>,
    staging: PathBuf,
    out_dir: PathBuf,
    arrays: Vec<(String, Array<FilesystemStore>)>,
    ntime: u64,
}

impl RiskZarrWriter {
    pub fn create(
        out_dir: &Path,
        day_hours: &[i32],
        lat: &[f64],
        lon: &[f64],
        root_attrs: serde_json::Map<String, Value>,
    ) -> Result<Self> {
        let ntime = day_hours.len() as u64;
        let nlat = lat.len() as u64;
        let nlon = lon.len() as u64;
        if ntime == 0 || nlat == 0 || nlon == 0 {
            anyhow::bail!("empty dims for risk.zarr (ntime={ntime} nlat={nlat} nlon={nlon})");
        }

        let staging = out_dir.join(STAGING_NAME);
        if staging.exists() {
            fs::remove_dir_all(&staging)
                .with_context(|| format!("remove {}", staging.display()))?;
        }
        fs::create_dir_all(out_dir)?;
        let store = open_fs_store(&staging)?;

        let mut group = GroupBuilder::new()
            .build(store.clone(), "/")
            .context("create risk.zarr root group")?;
        *group.attributes_mut() = root_attrs;
        group.store_metadata()?;

        write_coord_i32(&store, "time", day_hours)?;
        write_coord_f64(&store, "lat", lat)?;
        write_coord_f64(&store, "lon", lon)?;

        let chunk_t = 1u64;
        let chunk_y = 200u64.min(nlat).max(1);
        let chunk_x = 200u64.min(nlon).max(1);

        let mut arrays = Vec::new();
        for name in RISK_VARS {
            let path = zpath(name);
            let mut builder = ArrayBuilder::new(
                vec![ntime, nlat, nlon],
                vec![chunk_t, chunk_y, chunk_x],
                uint8(),
                0u8,
            );
            builder
                .dimension_names(Some(["time", "lat", "lon"]))
                .attributes(
                    json!({
                        "long_name": format!("Vessel weather risk {name}"),
                        "scores": "0=Nodata, 2=Low, 3=Moderate, 4=High",
                        "method": "EALD-BMKG-2026",
                        "temporal_aggregation": "daily_max_utc",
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

    pub fn write_day_slice(&self, t_index: u64, levels: &SliceLevels) -> Result<()> {
        if t_index >= self.ntime {
            anyhow::bail!("time index {t_index} >= ntime {}", self.ntime);
        }
        let map: [(&str, &Array2<u8>); 4] = [
            ("risk_nelayan", &levels.nelayan),
            ("risk_tongkang", &levels.tongkang),
            ("risk_ferry", &levels.ferry),
            ("risk_kapalbesar", &levels.kapal_besar),
        ];
        for (name, data) in map {
            let arr = self
                .arrays
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, a)| a)
                .with_context(|| format!("missing array {name}"))?;
            let view3 = data.view().insert_axis(ndarray::Axis(0));
            arr.store_array_subset_ndarray(&[t_index, 0, 0], &view3)
                .with_context(|| format!("store {name} t={t_index}"))?;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<PathBuf> {
        drop(self.arrays);
        drop(self.store);
        let final_path = self.out_dir.join(RISK_ZARR_NAME);
        publish_dir_rename(&self.staging, &final_path)
    }
}
