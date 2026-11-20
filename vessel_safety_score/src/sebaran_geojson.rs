//! Band-polygon GeoJSON for spatial safety-score overlays (downsample 2× + RLE merge).

use std::path::Path;

use anyhow::{Context, Result};
use geojson::{Feature, FeatureCollection, Geometry, Value as GValue};
use ndarray::Array2;
use serde_json::{json, Map};

use crate::publish::atomic_write_string;

const BANDS: &[(f32, f32, &str)] = &[
    (0.0, 20.0, "0-20"),
    (20.0, 40.0, "20-40"),
    (40.0, 60.0, "40-60"),
    (60.0, 80.0, "60-80"),
    (80.0, 100.01, "80-100"),
];

fn band_index(score: f32) -> Option<usize> {
    if score.is_nan() {
        return None;
    }
    let s = score.clamp(0.0, 100.0);
    for (i, (lo, hi, _)) in BANDS.iter().enumerate() {
        if s >= *lo && s < *hi {
            return Some(i);
        }
    }
    Some(BANDS.len() - 1)
}

fn downsample2(grid: &Array2<f32>) -> Array2<f32> {
    let (nlat, nlon) = grid.dim();
    let out_y = (nlat + 1) / 2;
    let out_x = (nlon + 1) / 2;
    let mut out = Array2::<f32>::from_elem((out_y, out_x), f32::NAN);
    for iy in 0..out_y {
        for ix in 0..out_x {
            let mut sum = 0.0f64;
            let mut n = 0u32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let y = iy * 2 + dy;
                    let x = ix * 2 + dx;
                    if y < nlat && x < nlon {
                        let v = grid[[y, x]];
                        if !v.is_nan() {
                            sum += f64::from(v);
                            n += 1;
                        }
                    }
                }
            }
            if n > 0 {
                out[[iy, ix]] = (sum / f64::from(n)) as f32;
            }
        }
    }
    out
}

fn cell_polygon(lat0: f64, lat1: f64, lon0: f64, lon1: f64) -> Geometry {
    Geometry::new(GValue::Polygon(vec![vec![
        vec![lon0, lat0],
        vec![lon1, lat0],
        vec![lon1, lat1],
        vec![lon0, lat1],
        vec![lon0, lat0],
    ]]))
}

fn edge_coord(coords: &[f64], idx: usize, low: bool) -> f64 {
    let n = coords.len();
    if n < 2 {
        return coords.get(idx).copied().unwrap_or(0.0);
    }
    let i = idx.min(n - 1);
    if low {
        if i == 0 {
            coords[0] - 0.5 * (coords[1] - coords[0])
        } else {
            0.5 * (coords[i - 1] + coords[i])
        }
    } else if i >= n - 1 {
        coords[n - 1] + 0.5 * (coords[n - 1] - coords[n - 2])
    } else {
        0.5 * (coords[i] + coords[i + 1])
    }
}

/// Merge horizontal runs of same band into rectangles, then emit features.
pub fn write_sebaran_geojson(
    path: &Path,
    vessel_type: &str,
    grid: &Array2<f32>,
    lat: &[f64],
    lon: &[f64],
) -> Result<()> {
    let ds = downsample2(grid);
    let (ny, nx) = ds.dim();
    if ny == 0 || nx == 0 || lat.len() < 2 || lon.len() < 2 {
        let empty = FeatureCollection {
            bbox: None,
            features: vec![],
            foreign_members: None,
        };
        return atomic_write_string(path, &empty.to_string())
            .with_context(|| format!("write empty sebaran {}", path.display()));
    }

    let mut features = Vec::new();
    let mut visited = Array2::<bool>::from_elem((ny, nx), false);

    for iy in 0..ny {
        let mut ix = 0usize;
        while ix < nx {
            if visited[[iy, ix]] {
                ix += 1;
                continue;
            }
            let Some(b) = band_index(ds[[iy, ix]]) else {
                visited[[iy, ix]] = true;
                ix += 1;
                continue;
            };
            let mut ix_end = ix + 1;
            while ix_end < nx
                && !visited[[iy, ix_end]]
                && band_index(ds[[iy, ix_end]]) == Some(b)
            {
                ix_end += 1;
            }
            let mut iy_end = iy + 1;
            'grow: while iy_end < ny {
                for x in ix..ix_end {
                    if visited[[iy_end, x]] || band_index(ds[[iy_end, x]]) != Some(b) {
                        break 'grow;
                    }
                }
                iy_end += 1;
            }
            for y in iy..iy_end {
                for x in ix..ix_end {
                    visited[[y, x]] = true;
                }
            }

            let y0_src = iy * 2;
            let y1_src = (iy_end * 2).min(lat.len().saturating_sub(1));
            let x0_src = ix * 2;
            let x1_src = (ix_end * 2).min(lon.len().saturating_sub(1));
            let lat0 = edge_coord(lat, y0_src, true);
            let lat1 = edge_coord(lat, y1_src, false);
            let lon0 = edge_coord(lon, x0_src, true);
            let lon1 = edge_coord(lon, x1_src, false);

            let (score_min, score_max, band_name) = BANDS[b];
            let mut props = Map::new();
            props.insert("vessel_type".into(), json!(vessel_type));
            props.insert("score_band".into(), json!(band_name));
            props.insert("score_min".into(), json!(score_min));
            props.insert(
                "score_max".into(),
                json!(if band_name == "80-100" {
                    100.0
                } else {
                    score_max
                }),
            );

            features.push(Feature {
                bbox: None,
                geometry: Some(cell_polygon(lat0, lat1, lon0, lon1)),
                id: None,
                properties: Some(props),
                foreign_members: None,
            });

            ix = ix_end;
        }
    }

    let fc = FeatureCollection {
        bbox: None,
        features,
        foreign_members: None,
    };
    atomic_write_string(path, &fc.to_string())
        .with_context(|| format!("write sebaran {}", path.display()))?;
    Ok(())
}

pub fn write_all_sebaran(
    out_dir: &Path,
    grids: &crate::score::SafetyGrids,
    lat: &[f64],
    lon: &[f64],
) -> Result<()> {
    let items = [
        ("nelayan", &grids.nelayan, "Nelayan"),
        ("tongkang", &grids.tongkang, "Tongkang"),
        ("ferry", &grids.ferry, "Ferry"),
        ("kapal_besar", &grids.kapal_besar, "Kapal Besar"),
    ];
    for (key, grid, label) in items {
        let path = out_dir.join(format!("sebaran_{key}.geojson"));
        crate::log!("[vessel_safety] writing {}", path.display());
        write_sebaran_geojson(&path, label, grid, lat, lon)?;
    }
    Ok(())
}
