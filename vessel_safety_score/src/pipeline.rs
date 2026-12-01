//! Orchestrate OFS → safety_score.zarr (hourly, atmos wind).

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use chrono::Utc;
use ndarray::Array2;
use serde_json::json;

use crate::baserun::{
    atmos_zarr_path, baseruns_to_process, flow_zarr_path, is_baserun_id, is_output_complete,
    read_baserun_metadata, read_hs_fill_f32, wave_zarr_path, BaserunMetadata,
};
use crate::cli::Cli;
use crate::coefs::CoefsConfig;
use crate::grid_cache::SafetyScoreWriter;
use crate::publish::{
    atomic_write_json_value, latest_dir, write_baserun_pointer, write_success_marker,
};
use crate::score::compute_slice_scores;
use crate::zarr_store::{
    atmos_bracket, open_fs_store, read_atmos_slice_2d, read_coord_f64, read_flow_slice_2d,
    read_wave_slice_2d, RegridMap,
};

pub struct AppConfig {
    pub coefs: CoefsConfig,
}

pub fn load_app_config(config_dir: &Path) -> Result<AppConfig> {
    let coefs = CoefsConfig::load(&config_dir.join("coefs.json"))?;
    Ok(AppConfig { coefs })
}

pub fn process_baserun(cli: &Cli, cfg: &AppConfig, baserun: &str) -> Result<()> {
    let started = Instant::now();
    let baserun_dir = cli.input_root.join(baserun);
    let out_dir = cli.output_root.join(baserun);
    fs::create_dir_all(&out_dir)
        .with_context(|| format!("create_dir {}", out_dir.display()))?;

    if is_output_complete(&cli.output_root, baserun) && cli.baserun.is_none() {
        crate::log!("[vessel_safety] skip baserun={baserun} already has _SUCCESS");
        return Ok(());
    }
    if cli.baserun.as_deref() == Some(baserun) {
        let _ = fs::remove_file(out_dir.join("_SUCCESS"));
    }

    let wave_root = wave_zarr_path(&baserun_dir);
    let flow_root = flow_zarr_path(&baserun_dir);
    let atmos_root = atmos_zarr_path(&baserun_dir);

    let wave_store = open_fs_store(&wave_root)?;
    let flow_store = open_fs_store(&flow_root)?;
    let atmos_store = open_fs_store(&atmos_root)?;

    let lat = read_coord_f64(&wave_store, "lat")?;
    let lon = read_coord_f64(&wave_store, "lon")?;
    let wave_time = read_coord_f64(&wave_store, "time")?;
    let flow_time = read_coord_f64(&flow_store, "time")?;
    let atmos_lat = read_coord_f64(&atmos_store, "lat")?;
    let atmos_lon = read_coord_f64(&atmos_store, "lon")?;
    let atmos_time_raw = read_coord_f64(&atmos_store, "time")?;
    let atmos_units = crate::zarr_store::read_coord_units(&atmos_store, "time")
        .unwrap_or_else(|| "hours since 1970-01-01".to_string());
    let wave_t0 = wave_time.first().copied().unwrap_or(0.0);
    let atmos_time =
        crate::zarr_store::atmos_time_to_unix_hours(&atmos_time_raw, &atmos_units, wave_t0)?;
    crate::log!(
        "[vessel_safety] atmos time units=`{atmos_units}` abs=[{:.0}..{:.0}] n={}",
        atmos_time.first().copied().unwrap_or(0.0),
        atmos_time.last().copied().unwrap_or(0.0),
        atmos_time.len()
    );

    // Intersection wave ∩ flow times that can be atmos-bracketed
    let mut selected: Vec<(usize, f64)> = Vec::new();
    for (iw, &tw) in wave_time.iter().enumerate() {
        if !flow_time.iter().any(|tf| (*tf - tw).abs() < 1e-6) {
            continue;
        }
        if atmos_bracket(&atmos_time, tw).is_some() {
            selected.push((iw, tw));
        }
    }
    if selected.is_empty() {
        anyhow::bail!("no overlapping wave/flow times within atmos bracket for {baserun}");
    }

    let ntime = selected.len() as u64;
    let nlat = lat.len() as u64;
    let nlon = lon.len() as u64;
    let out_times: Vec<f64> = selected.iter().map(|(_, t)| *t).collect();

    crate::log!(
        "[vessel_safety] START baserun={baserun} ntime={ntime} grid={nlat}x{nlon} atmos_regrid={}x{}→{}x{}",
        atmos_lat.len(),
        atmos_lon.len(),
        nlat,
        nlon
    );

    let regrid = RegridMap::build(&atmos_lat, &atmos_lon, &lat, &lon)
        .context("build atmos→wave RegridMap")?;
    crate::log!(
        "[vessel_safety] regrid src_lat={} src_lon={} dst={}x{}",
        regrid.src_lat_orient.as_str(),
        regrid.src_lon_orient.as_str(),
        nlat,
        nlon
    );
    let ms_to_knot = cfg.coefs.ms_to_knot as f32;
    let hs_fill = read_hs_fill_f32(&wave_root);

    let root_attrs = json!({
        "coefs_version": cfg.coefs.version,
        "wind_source": "atmos.u10/v10",
        "wind_unit": "knot",
        "ms_to_knot": cfg.coefs.ms_to_knot,
        "temporal_align": "linear_interp_3h_to_1h",
        "spatial_regrid": "bilinear_atmos_to_wave",
        "wave_vars": "hs",
        "flow_vars": "u,v@depth=0",
        "score_formula": "S=(1-sigmoid(b0+b1*angin+b2*hs+b3*arus))*100",
        "baserun": baserun,
    })
    .as_object()
    .unwrap()
    .clone();

    let writer = SafetyScoreWriter::create(
        &out_dir,
        ntime,
        nlat,
        nlon,
        &out_times,
        &lat,
        &lon,
        root_attrs,
    )?;

    // Cache last atmos bracket regrids
    let mut cached_bracket: Option<(usize, usize)> = None;
    let mut cached_u0: Option<Array2<f32>> = None;
    let mut cached_v0: Option<Array2<f32>> = None;
    let mut cached_u1: Option<Array2<f32>> = None;
    let mut cached_v1: Option<Array2<f32>> = None;

    let mut skipped_nan_wind = 0u64;

    for (out_i, (iw, tw)) in selected.iter().enumerate() {
        let (i0, i1, a) = atmos_bracket(&atmos_time, *tw)
            .with_context(|| format!("atmos bracket missing for t={tw}"))?;

        if cached_bracket != Some((i0, i1)) {
            let u0 = regrid.apply(&read_atmos_slice_2d(&atmos_store, "u10", i0 as u64)?);
            let v0 = regrid.apply(&read_atmos_slice_2d(&atmos_store, "v10", i0 as u64)?);
            let (u1, v1) = if i0 == i1 {
                (u0.clone(), v0.clone())
            } else {
                (
                    regrid.apply(&read_atmos_slice_2d(&atmos_store, "u10", i1 as u64)?),
                    regrid.apply(&read_atmos_slice_2d(&atmos_store, "v10", i1 as u64)?),
                )
            };
            cached_u0 = Some(u0);
            cached_v0 = Some(v0);
            cached_u1 = Some(u1);
            cached_v1 = Some(v1);
            cached_bracket = Some((i0, i1));
        }

        let u0 = cached_u0.as_ref().unwrap();
        let v0 = cached_v0.as_ref().unwrap();
        let u1 = cached_u1.as_ref().unwrap();
        let v1 = cached_v1.as_ref().unwrap();

        let (nlat_i, nlon_i) = u0.dim();
        let mut angin = Array2::<f32>::from_elem((nlat_i, nlon_i), f32::NAN);
        for iy in 0..nlat_i {
            for ix in 0..nlon_i {
                let uu = (1.0 - a as f32) * u0[[iy, ix]] + (a as f32) * u1[[iy, ix]];
                let vv = (1.0 - a as f32) * v0[[iy, ix]] + (a as f32) * v1[[iy, ix]];
                if uu.is_nan() || vv.is_nan() {
                    skipped_nan_wind += 1;
                    continue;
                }
                angin[[iy, ix]] = (uu * uu + vv * vv).sqrt() * ms_to_knot;
            }
        }

        let hs = read_wave_slice_2d(&wave_store, "hs", *iw as u64)?;
        let u = read_flow_slice_2d(&flow_store, "u", *iw as u64, 0)?;
        let v = read_flow_slice_2d(&flow_store, "v", *iw as u64, 0)?;

        let scores = compute_slice_scores(&angin, &hs, &u, &v, hs_fill, &cfg.coefs);
        writer.write_time_slice(out_i as u64, &scores)?;

        if out_i == 0 || (out_i + 1) % 24 == 0 || out_i + 1 == selected.len() {
            let pct = (out_i + 1) * 100 / selected.len();
            crate::log!(
                "[vessel_safety] PROGRESS baserun={baserun} {pct}% ({}/{})",
                out_i + 1,
                selected.len()
            );
        }
    }

    let score_path = writer.publish()?;

    let meta_in = read_baserun_metadata(&baserun_dir).unwrap_or(BaserunMetadata {
        baserun: Some(baserun.to_string()),
        wave_model: None,
        flow_model: None,
        atmos_model: None,
        wave_size_bytes: None,
        flow_size_bytes: None,
        atmos_size_bytes: None,
    });

    let t0 = out_times.first().copied().unwrap_or(0.0);
    let t1 = out_times.last().copied().unwrap_or(0.0);
    let time_utc_start = hours_to_rfc3339(t0);
    let time_utc_end = hours_to_rfc3339(t1);

    let metadata = json!({
        "baserun": baserun,
        "ntime": ntime,
        "time_utc_start": time_utc_start,
        "time_utc_end": time_utc_end,
        "coefs_version": cfg.coefs.version,
        "wind_source": "atmos.u10/v10",
        "wind_unit_convert": cfg.coefs.wind_unit_convert,
        "cache": "safety_score.zarr",
        "wave_model": meta_in.wave_model,
        "flow_model": meta_in.flow_model,
        "atmos_model": meta_in.atmos_model,
        "grid": {"nlat": nlat, "nlon": nlon},
        "created_at": Utc::now().to_rfc3339(),
        "elapsed_secs": started.elapsed().as_secs_f64(),
        "worker": env!("CARGO_PKG_NAME"),
        "version": env!("CARGO_PKG_VERSION"),
    });
    atomic_write_json_value(&out_dir.join("metadata.json"), &metadata)?;

    let latest = latest_dir(&cli.output_root);
    write_baserun_pointer(&latest, baserun)?;
    let status = json!({
        "baserun": baserun,
        "time_range": {"start": time_utc_start, "end": time_utc_end, "ntime": ntime},
        "created_at": Utc::now().to_rfc3339(),
        "safety_score_zarr": score_path.display().to_string(),
    });
    atomic_write_json_value(&latest.join("status.json"), &status)?;
    write_success_marker(&out_dir)?;

    crate::log!(
        "[vessel_safety] DONE baserun={baserun} elapsed={:.1}s path={} wind_nan_cells≈{}",
        started.elapsed().as_secs_f64(),
        score_path.display(),
        skipped_nan_wind
    );
    Ok(())
}

fn hours_to_rfc3339(hours: f64) -> String {
    let secs = (hours * 3600.0) as i64;
    chrono::DateTime::from_timestamp(secs, 0)
        .map(|d| d.to_rfc3339())
        .unwrap_or_else(|| format!("hours:{hours}"))
}

pub fn gc_old_outputs(
    output_root: &Path,
    keep: usize,
    protect: &[String],
) -> Result<Vec<String>> {
    if keep == 0 {
        anyhow::bail!("retention must be at least 1");
    }
    let protect_set: HashSet<&str> = protect.iter().map(|s| s.as_str()).collect();
    let mut ids = Vec::new();
    if output_root.is_dir() {
        for entry in fs::read_dir(output_root)
            .with_context(|| format!("read_dir {}", output_root.display()))?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        {
            let id = match entry.file_name().into_string() {
                Ok(name) if is_baserun_id(&name) => name,
                _ => continue,
            };
            if is_output_complete(output_root, &id) {
                ids.push(id);
            }
        }
    }
    ids.sort();
    let mut removed = Vec::new();
    while ids.len() > keep {
        let Some(pos) = ids.iter().position(|id| !protect_set.contains(id.as_str())) else {
            break;
        };
        let id = ids.remove(pos);
        let dir = output_root.join(&id);
        fs::remove_dir_all(&dir)
            .with_context(|| format!("GC remove {}", dir.display()))?;
        crate::log!("[vessel_safety] GC removed {}", dir.display());
        removed.push(id);
    }
    Ok(removed)
}

pub fn run_once(cli: &Cli, cfg: &AppConfig) -> Result<()> {
    fs::create_dir_all(&cli.output_root)?;
    fs::create_dir_all(latest_dir(&cli.output_root))?;

    let pending = baseruns_to_process(
        &cli.input_root,
        &cli.output_root,
        cli.baserun.clone(),
        cli.retention,
    )?;

    let mut processed = Vec::new();
    if pending.is_empty() {
        crate::log!("[vessel_safety] IDLE — no pending OFS baserun");
    } else {
        for baserun in &pending {
            process_baserun(cli, cfg, baserun)?;
            processed.push(baserun.clone());
        }
    }

    if !cli.no_gc {
        let _ = gc_old_outputs(&cli.output_root, cli.retention, &processed)?;
    }
    Ok(())
}
