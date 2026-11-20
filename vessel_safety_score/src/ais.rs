//! AIS parquet discovery, vessel classification, and grid sampling.

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use arrow::array::{Array, Float64Array, Int64Array, StringArray};
use arrow::record_batch::RecordBatch;
use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone, Utc};
use geojson::{Feature, FeatureCollection, Geometry, Value as GValue};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::baserun::is_baserun_id;
use crate::grid_cache::{load_safety_grids, sample_bilinear, CachedGrids};
use crate::publish::{
    atomic_write_json, atomic_write_string, latest_dir, read_baserun_pointer,
};
use crate::vessel_class::{VesselClassKey, VesselClassMap};

#[derive(Debug, Clone)]
pub struct AisSource {
    pub path: PathBuf,
    pub stamp: String,
    pub relative: String,
}

#[derive(Debug, Clone)]
struct AisRow {
    lon: f64,
    lat: f64,
    name: Option<String>,
    mmsi: Option<String>,
    call_sign: Option<String>,
    imo: Option<String>,
    speed: Option<f64>,
    course: Option<f64>,
    heading: Option<f64>,
    destination: Option<String>,
    flag: Option<String>,
    ship_type: i32,
    ship_type_registered: Option<String>,
    utc_time: Option<String>,
    source: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct StatusCounts {
    pub nelayan: u64,
    pub tongkang: u64,
    pub ferry: u64,
    pub kapal_besar: u64,
    pub excluded: u64,
    pub out_of_domain_or_land: u64,
}

#[derive(Debug, Serialize)]
pub struct StatusJson {
    pub baserun: String,
    pub ais_stamp: String,
    pub ais_source: String,
    pub updated_at: String,
    pub counts: StatusCounts,
    pub feature_count: u64,
}

fn extract_stamp(name: &str) -> Option<String> {
    let stem = name.strip_suffix(".parquet").unwrap_or(name);
    if is_baserun_id(stem) {
        Some(stem.to_string())
    } else {
        None
    }
}

/// Discover newest AIS parquet under `ais_root` (recursive). Prefer stamp in filename.
pub fn discover_latest_ais(ais_root: &Path) -> Result<AisSource> {
    let mut best: Option<AisSource> = None;
    fn walk(dir: &Path, root: &Path, best: &mut Option<AisSource>) -> Result<()> {
        for entry in std::fs::read_dir(dir)
            .with_context(|| format!("read_dir {}", dir.display()))?
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, best)?;
                continue;
            }
            let name = match path.file_name().and_then(|n| n.to_str()) {
                Some(n) if n.ends_with(".parquet") => n,
                _ => continue,
            };
            let Some(stamp) = extract_stamp(name) else {
                continue;
            };
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            let cand = AisSource {
                path: path.clone(),
                stamp: stamp.clone(),
                relative,
            };
            match best {
                None => *best = Some(cand),
                Some(cur) if stamp > cur.stamp => *best = Some(cand),
                _ => {}
            }
        }
        Ok(())
    }
    walk(ais_root, ais_root, &mut best)?;
    best.with_context(|| format!("no AIS parquet under {}", ais_root.display()))
}

pub fn ais_from_file(path: &Path, ais_root: Option<&Path>) -> Result<AisSource> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .with_context(|| format!("bad ais file {}", path.display()))?;
    let stamp = extract_stamp(name).unwrap_or_else(|| {
        // fallback: mtime-based fake stamp still unique-ish
        format!(
            "file-{}",
            path.metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0)
        )
    });
    let relative = if let Some(root) = ais_root {
        path.strip_prefix(root)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| path.display().to_string())
    } else {
        path.display().to_string()
    };
    Ok(AisSource {
        path: path.to_path_buf(),
        stamp,
        relative,
    })
}

pub fn read_latest_status_stamp(output_root: &Path) -> Option<String> {
    let path = latest_dir(output_root).join("status.json");
    let text = std::fs::read_to_string(path).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    v.get("ais_stamp")?.as_str().map(|s| s.to_string())
}

fn col_str(batch: &RecordBatch, name: &str, row: usize) -> Option<String> {
    let idx = batch.schema().index_of(name).ok()?;
    let arr = batch.column(idx);
    if arr.is_null(row) {
        return None;
    }
    if let Some(a) = arr.as_any().downcast_ref::<StringArray>() {
        return Some(a.value(row).to_string());
    }
    None
}

fn col_f64(batch: &RecordBatch, name: &str, row: usize) -> Option<f64> {
    let idx = batch.schema().index_of(name).ok()?;
    let arr = batch.column(idx);
    if arr.is_null(row) {
        return None;
    }
    if let Some(a) = arr.as_any().downcast_ref::<Float64Array>() {
        return Some(a.value(row));
    }
    None
}

fn col_i64(batch: &RecordBatch, name: &str, row: usize) -> Option<i64> {
    let idx = batch.schema().index_of(name).ok()?;
    let arr = batch.column(idx);
    if arr.is_null(row) {
        return None;
    }
    if let Some(a) = arr.as_any().downcast_ref::<Int64Array>() {
        return Some(a.value(row));
    }
    None
}

fn read_ais_rows(path: &Path) -> Result<Vec<AisRow>> {
    let file = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)
        .with_context(|| format!("parquet builder {}", path.display()))?;
    let reader = builder
        .build()
        .with_context(|| format!("parquet reader {}", path.display()))?;
    let mut rows = Vec::new();
    for batch in reader {
        let batch = batch.context("read parquet batch")?;
        for row in 0..batch.num_rows() {
            let Some(lon) = col_f64(&batch, "lon", row) else {
                continue;
            };
            let Some(lat) = col_f64(&batch, "lat", row) else {
                continue;
            };
            let ship_type = col_i64(&batch, "ship_type", row).unwrap_or(0) as i32;
            rows.push(AisRow {
                lon,
                lat,
                name: col_str(&batch, "name", row),
                mmsi: col_str(&batch, "mmsi", row),
                call_sign: col_str(&batch, "callSign", row),
                imo: col_str(&batch, "imo", row),
                speed: col_f64(&batch, "speed", row),
                course: col_f64(&batch, "course", row),
                heading: col_f64(&batch, "heading", row),
                destination: col_str(&batch, "destination", row),
                flag: col_str(&batch, "flag", row),
                ship_type,
                ship_type_registered: col_str(&batch, "shipTypeRegistered", row),
                utc_time: col_str(&batch, "utc_time", row),
                source: col_str(&batch, "source", row),
            });
        }
    }
    Ok(rows)
}

/// Parse AIS stamp `YYYYMMDDHHMM` as Asia/Jakarta (UTC+7) hours since 1970-01-01.
/// api-vessel stamps align with local wall time in `utc_time` (+07:00).
pub fn ais_stamp_to_hours_since_1970(stamp: &str) -> Option<f64> {
    if stamp.len() != 12 {
        return None;
    }
    let naive = NaiveDateTime::parse_from_str(stamp, "%Y%m%d%H%M").ok()?;
    let wib = FixedOffset::east_opt(7 * 3600)?;
    let dt = wib.from_local_datetime(&naive).single()?;
    Some(dt.timestamp() as f64 / 3600.0)
}

fn insert_opt_str(props: &mut Map<String, Value>, key: &str, val: &Option<String>) {
    if let Some(v) = val {
        props.insert(key.to_string(), json!(v));
    } else {
        props.insert(key.to_string(), Value::Null);
    }
}

fn insert_opt_f64(props: &mut Map<String, Value>, key: &str, val: &Option<f64>) {
    if let Some(v) = val {
        props.insert(key.to_string(), json!(v));
    } else {
        props.insert(key.to_string(), Value::Null);
    }
}

fn sample_class(
    cache: &CachedGrids,
    key: VesselClassKey,
    lat: f64,
    lon: f64,
) -> Option<(f32, f32, f32, f32)> {
    let grid = cache.scores.get(key.as_str())?;
    let score = sample_bilinear(grid, &cache.lat, &cache.lon, lat, lon)?;
    let angin = sample_bilinear(&cache.angin_knot, &cache.lat, &cache.lon, lat, lon)?;
    let gelombang = sample_bilinear(&cache.gelombang_m, &cache.lat, &cache.lon, lat, lon)?;
    let arus = sample_bilinear(&cache.arus_cms, &cache.lat, &cache.lon, lat, lon)?;
    Some((score, angin, gelombang, arus))
}

pub fn process_ais_to_latest(
    output_root: &Path,
    ais: &AisSource,
    class_map: &VesselClassMap,
    force: bool,
) -> Result<bool> {
    if !force {
        if let Some(prev) = read_latest_status_stamp(output_root) {
            if prev == ais.stamp {
                crate::log!(
                    "[vessel_safety] AIS stamp {} unchanged — skip loop B",
                    ais.stamp
                );
                return Ok(false);
            }
        }
    }

    let latest = latest_dir(output_root);
    let baserun = read_baserun_pointer(&latest)
        .with_context(|| "latest/baserun.txt missing — run loop A first")?;
    let cache_dir = output_root.join(&baserun).join("safety_grids.zarr");
    if !cache_dir.is_dir() {
        bail!("missing cache {}", cache_dir.display());
    }

    crate::log!(
        "[vessel_safety] LOOP_B baserun={baserun} ais={} rows from {}",
        ais.stamp,
        ais.path.display()
    );

    let rows = read_ais_rows(&ais.path)?;
    let cache = load_safety_grids(&cache_dir)?;

    let mut counts = StatusCounts {
        nelayan: 0,
        tongkang: 0,
        ferry: 0,
        kapal_besar: 0,
        excluded: 0,
        out_of_domain_or_land: 0,
    };

    let mut features = Vec::with_capacity(rows.len());

    for row in &rows {
        let Some(cls) = class_map.map_ship_type(row.ship_type) else {
            counts.excluded += 1;
            continue;
        };
        match cls.key {
            VesselClassKey::Nelayan => counts.nelayan += 1,
            VesselClassKey::Tongkang => counts.tongkang += 1,
            VesselClassKey::Ferry => counts.ferry += 1,
            VesselClassKey::KapalBesar => counts.kapal_besar += 1,
        }

        let mut props = Map::new();
        insert_opt_str(&mut props, "name", &row.name);
        insert_opt_str(&mut props, "mmsi", &row.mmsi);
        insert_opt_str(&mut props, "imo", &row.imo);
        insert_opt_str(&mut props, "callSign", &row.call_sign);
        props.insert("ship_type".into(), json!(row.ship_type));
        insert_opt_str(&mut props, "shipTypeRegistered", &row.ship_type_registered);
        props.insert("vessel_class".into(), json!(cls.label));
        props.insert("vessel_class_key".into(), json!(cls.key.as_str()));
        insert_opt_f64(&mut props, "speed", &row.speed);
        insert_opt_f64(&mut props, "course", &row.course);
        insert_opt_f64(&mut props, "heading", &row.heading);
        insert_opt_str(&mut props, "destination", &row.destination);
        insert_opt_str(&mut props, "flag", &row.flag);
        insert_opt_str(&mut props, "utc_time", &row.utc_time);
        insert_opt_str(&mut props, "source", &row.source);
        props.insert("baserun".into(), json!(baserun));

        match sample_class(&cache, cls.key, row.lat, row.lon) {
            Some((score, angin, gelombang, arus)) => {
                props.insert("safety_score".into(), json!(score));
                props.insert("score".into(), json!(score.round() as i64));
                props.insert("angin_knot".into(), json!(angin));
                props.insert("gelombang_m".into(), json!(gelombang));
                props.insert("arus_cms".into(), json!(arus));
                props.insert("status".into(), json!("ok"));
            }
            None => {
                counts.out_of_domain_or_land += 1;
                props.insert("safety_score".into(), Value::Null);
                props.insert("score".into(), Value::Null);
                props.insert("angin_knot".into(), Value::Null);
                props.insert("gelombang_m".into(), Value::Null);
                props.insert("arus_cms".into(), Value::Null);
                props.insert("status".into(), json!("out_of_domain_or_land"));
            }
        }

        features.push(Feature {
            bbox: None,
            geometry: Some(Geometry::new(GValue::Point(vec![row.lon, row.lat]))),
            id: None,
            properties: Some(props),
            foreign_members: None,
        });
    }

    // Drop cache before writing (end of cycle).
    drop(cache);

    let feature_count = features.len() as u64;
    let fc = FeatureCollection {
        bbox: None,
        features,
        foreign_members: None,
    };

    let vessels_path = latest.join("vessels_safety.geojson");
    atomic_write_string(&vessels_path, &fc.to_string())?;

    // Optional audit snapshot under baserun dir
    let snap = output_root
        .join(&baserun)
        .join(format!("vessels_safety_{}.geojson", ais.stamp));
    let _ = std::fs::copy(&vessels_path, &snap);

    let updated_at = FixedOffset::east_opt(7 * 3600)
        .unwrap()
        .from_utc_datetime(&Utc::now().naive_utc())
        .to_rfc3339();

    let status = StatusJson {
        baserun,
        ais_stamp: ais.stamp.clone(),
        ais_source: ais.relative.clone(),
        updated_at,
        counts,
        feature_count,
    };
    atomic_write_json(&latest.join("status.json"), &status)?;

    crate::log!(
        "[vessel_safety] LOOP_B done features={feature_count} -> {}",
        vessels_path.display()
    );
    Ok(true)
}

/// Helper kept for potential diagnostics.
#[allow(dead_code)]
pub fn count_by_class(rows: &[(i32, Option<VesselClassKey>)]) -> HashMap<&'static str, u64> {
    let mut m = HashMap::new();
    for (_, k) in rows {
        if let Some(k) = k {
            *m.entry(k.as_str()).or_insert(0) += 1;
        }
    }
    m
}

#[allow(dead_code)]
fn _dt_parse_example(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}
