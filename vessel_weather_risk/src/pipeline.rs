//! Watch / once orchestration + hourly EALD → daily max UTC → publish risk.zarr.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{bail, Context, Result};
use ndarray::Array2;
use serde_json::json;
use zarrs::filesystem::FilesystemStore;

use crate::baserun::{
    assert_output_not_ancestor_of_input, atmos_zarr_path, baseruns_to_process, flow_zarr_path,
    read_baserun_metadata, read_hs_fill_f32, wave_zarr_path, BaserunMetadata,
};
use crate::cli::Cli;
use crate::coefs::{self, CoefsConfig, CutpointsConfig};
use crate::daily_agg::{finalize_days, merge_hour_into_days};
use crate::io_lock::IoLock;
use crate::publish::{
    atomic_write_json_value, build_complete_manifest, cleanup_staging, latest_dir,
    publish_manifest, write_baserun_pointer, write_failed, write_in_progress, write_success_marker,
    RiskZarrWriter,
};
use crate::retention::{gc_old_outputs, list_output_baseruns};
use crate::score::{compute_slice_levels, SliceLevels};
use crate::zarr_store::{
    atmos_bracket, atmos_time_to_unix_hours, open_fs_store, read_atmos_slice_2d, read_coord_f64,
    read_coord_units, read_flow_slice_2d, read_wave_slice_2d, RegridMap,
};

/// One overlapping wave hour with EALD levels (in-memory; no Zarr publish).
#[derive(Debug, Clone)]
pub struct HourlyLevels {
    pub wave_time_index: usize,
    pub time_hours: f64,
    pub levels: SliceLevels,
}

/// Count encoding buckets for a 2D uint8 level field.
pub fn level_histogram(arr: &Array2<u8>) -> [u64; 5] {
    let mut h = [0u64; 5];
    for &v in arr.iter() {
        match v {
            0 => h[0] += 1,
            2 => h[1] += 1,
            3 => h[2] += 1,
            4 => h[3] += 1,
            _ => h[4] += 1,
        }
    }
    h
}

fn select_overlapping_hours(
    wave_time: &[f64],
    flow_time: &[f64],
    atmos_time: &[f64],
) -> Vec<(usize, f64)> {
    let mut selected = Vec::new();
    for (iw, &tw) in wave_time.iter().enumerate() {
        if !flow_time.iter().any(|tf| (*tf - tw).abs() < 1e-6) {
            continue;
        }
        if atmos_bracket(atmos_time, tw).is_some() {
            selected.push((iw, tw));
        }
    }
    selected
}

fn build_angin_knot(
    regrid: &RegridMap,
    atmos_store: &Arc<FilesystemStore>,
    atmos_time: &[f64],
    tw: f64,
    ms_to_knot: f32,
    cache: &mut AtmosWindCache,
) -> Result<Array2<f32>> {
    let (i0, i1, a) = atmos_bracket(atmos_time, tw)
        .with_context(|| format!("atmos bracket missing for t={tw}"))?;

    if cache.bracket != Some((i0, i1)) {
        let u0 = regrid.apply(&read_atmos_slice_2d(atmos_store, "u10", i0 as u64)?);
        let v0 = regrid.apply(&read_atmos_slice_2d(atmos_store, "v10", i0 as u64)?);
        let (u1, v1) = if i0 == i1 {
            (u0.clone(), v0.clone())
        } else {
            (
                regrid.apply(&read_atmos_slice_2d(atmos_store, "u10", i1 as u64)?),
                regrid.apply(&read_atmos_slice_2d(atmos_store, "v10", i1 as u64)?),
            )
        };
        cache.u0 = Some(u0);
        cache.v0 = Some(v0);
        cache.u1 = Some(u1);
        cache.v1 = Some(v1);
        cache.bracket = Some((i0, i1));
    }

    let u0 = cache.u0.as_ref().unwrap();
    let v0 = cache.v0.as_ref().unwrap();
    let u1 = cache.u1.as_ref().unwrap();
    let v1 = cache.v1.as_ref().unwrap();

    let (nlat, nlon) = u0.dim();
    let mut angin = Array2::<f32>::from_elem((nlat, nlon), f32::NAN);
    for iy in 0..nlat {
        for ix in 0..nlon {
            let uu = (1.0 - a as f32) * u0[[iy, ix]] + (a as f32) * u1[[iy, ix]];
            let vv = (1.0 - a as f32) * v0[[iy, ix]] + (a as f32) * v1[[iy, ix]];
            if uu.is_nan() || vv.is_nan() {
                continue;
            }
            angin[[iy, ix]] = (uu * uu + vv * vv).sqrt() * ms_to_knot;
        }
    }
    Ok(angin)
}

#[derive(Default)]
struct AtmosWindCache {
    bracket: Option<(usize, usize)>,
    u0: Option<Array2<f32>>,
    v0: Option<Array2<f32>>,
    u1: Option<Array2<f32>>,
    v1: Option<Array2<f32>>,
}

/// Compute EALD levels for the first overlapping wave/flow/atmos hour (dry slice).
///
/// Wind from `atmos.u10/v10` (bilinear → wave grid, linear 3h→1h), not wave.uwnd/vwnd.
pub fn compute_baserun_first_hour_levels(
    baserun_dir: &Path,
    coefs: &CoefsConfig,
    cut: &CutpointsConfig,
) -> Result<HourlyLevels> {
    let wave_root = wave_zarr_path(baserun_dir);
    let flow_root = flow_zarr_path(baserun_dir);
    let atmos_root = atmos_zarr_path(baserun_dir);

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
    let atmos_units = read_coord_units(&atmos_store, "time")
        .unwrap_or_else(|| "hours since 1970-01-01".to_string());
    let wave_t0 = wave_time.first().copied().unwrap_or(0.0);
    let atmos_time = atmos_time_to_unix_hours(&atmos_time_raw, &atmos_units, wave_t0)?;

    let selected = select_overlapping_hours(&wave_time, &flow_time, &atmos_time);
    if selected.is_empty() {
        bail!(
            "no overlapping wave/flow times within atmos bracket under {}",
            baserun_dir.display()
        );
    }

    let (iw, tw) = selected[0];
    let regrid = RegridMap::build(&atmos_lat, &atmos_lon, &lat, &lon)
        .context("build atmos→wave RegridMap")?;
    let ms_to_knot = coefs.ms_to_knot as f32;
    let hs_fill = read_hs_fill_f32(&wave_root);

    let mut cache = AtmosWindCache::default();
    let angin = build_angin_knot(
        &regrid,
        &atmos_store,
        &atmos_time,
        tw,
        ms_to_knot,
        &mut cache,
    )?;
    let hs = read_wave_slice_2d(&wave_store, "hs", iw as u64)?;
    let u = read_flow_slice_2d(&flow_store, "u", iw as u64, 0)?;
    let v = read_flow_slice_2d(&flow_store, "v", iw as u64, 0)?;

    let levels = compute_slice_levels(&angin, &hs, &u, &v, hs_fill, coefs, cut);
    Ok(HourlyLevels {
        wave_time_index: iw,
        time_hours: tw,
        levels,
    })
}

/// Apply `f` to each overlapping hour's levels (in-memory; no publish). For Step 4 reuse.
pub fn for_each_hourly_levels<F>(
    baserun_dir: &Path,
    coefs: &CoefsConfig,
    cut: &CutpointsConfig,
    mut f: F,
) -> Result<usize>
where
    F: FnMut(usize, &HourlyLevels) -> Result<()>,
{
    let wave_root = wave_zarr_path(baserun_dir);
    let flow_root = flow_zarr_path(baserun_dir);
    let atmos_root = atmos_zarr_path(baserun_dir);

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
    let atmos_units = read_coord_units(&atmos_store, "time")
        .unwrap_or_else(|| "hours since 1970-01-01".to_string());
    let wave_t0 = wave_time.first().copied().unwrap_or(0.0);
    let atmos_time = atmos_time_to_unix_hours(&atmos_time_raw, &atmos_units, wave_t0)?;

    let selected = select_overlapping_hours(&wave_time, &flow_time, &atmos_time);
    if selected.is_empty() {
        bail!(
            "no overlapping wave/flow times within atmos bracket under {}",
            baserun_dir.display()
        );
    }

    let regrid = RegridMap::build(&atmos_lat, &atmos_lon, &lat, &lon)
        .context("build atmos→wave RegridMap")?;
    let ms_to_knot = coefs.ms_to_knot as f32;
    let hs_fill = read_hs_fill_f32(&wave_root);
    let mut cache = AtmosWindCache::default();

    for (out_i, (iw, tw)) in selected.iter().enumerate() {
        let angin = build_angin_knot(
            &regrid,
            &atmos_store,
            &atmos_time,
            *tw,
            ms_to_knot,
            &mut cache,
        )?;
        let hs = read_wave_slice_2d(&wave_store, "hs", *iw as u64)?;
        let u = read_flow_slice_2d(&flow_store, "u", *iw as u64, 0)?;
        let v = read_flow_slice_2d(&flow_store, "v", *iw as u64, 0)?;
        let levels = compute_slice_levels(&angin, &hs, &u, &v, hs_fill, coefs, cut);
        let hour = HourlyLevels {
            wave_time_index: *iw,
            time_hours: *tw,
            levels,
        };
        f(out_i, &hour)?;
    }
    Ok(selected.len())
}

fn log_daily_preview(baserun: &str, day_hours: &[i32], levels: &[SliceLevels]) {
    eprintln!(
        "daily preview baserun={baserun} ndays={} time_hours_utc={day_hours:?}",
        day_hours.len()
    );
    if let Some(first) = levels.first() {
        let hn = level_histogram(&first.nelayan);
        eprintln!(
            "  day0 hist nelayan nodata={} low={} mod={} high={} other={} grid={}x{}",
            hn[0],
            hn[1],
            hn[2],
            hn[3],
            hn[4],
            first.nelayan.nrows(),
            first.nelayan.ncols()
        );
    }
}

/// Aggregate hourly EALD → daily max UTC and publish `risk.zarr` + manifest + latest + `_SUCCESS`.
pub fn process_baserun(
    output_root: &Path,
    baserun_dir: &Path,
    baserun: &str,
    coefs: &CoefsConfig,
    cut: &CutpointsConfig,
) -> Result<()> {
    let started = Instant::now();
    let out_dir = output_root.join(baserun);
    fs::create_dir_all(&out_dir).with_context(|| format!("create_dir {}", out_dir.display()))?;
    cleanup_staging(&out_dir)?;
    write_in_progress(&out_dir, baserun)?;

    let result = process_baserun_inner(
        &out_dir,
        output_root,
        baserun_dir,
        baserun,
        coefs,
        cut,
        started,
    );
    if let Err(ref e) = result {
        let _ = cleanup_staging(&out_dir);
        let _ = write_failed(&out_dir, baserun, &format!("{e:#}"));
    }
    result
}

fn process_baserun_inner(
    out_dir: &Path,
    output_root: &Path,
    baserun_dir: &Path,
    baserun: &str,
    coefs: &CoefsConfig,
    cut: &CutpointsConfig,
    started: Instant,
) -> Result<()> {
    let wave_root = wave_zarr_path(baserun_dir);
    let wave_store = open_fs_store(&wave_root)?;
    let lat = read_coord_f64(&wave_store, "lat")?;
    let lon = read_coord_f64(&wave_store, "lon")?;
    drop(wave_store);

    let nodata = cut.encoding.nodata;
    let mut days: BTreeMap<i32, SliceLevels> = BTreeMap::new();
    let nhours = for_each_hourly_levels(baserun_dir, coefs, cut, |_i, hour| {
        merge_hour_into_days(&mut days, hour.time_hours, &hour.levels, nodata);
        Ok(())
    })?;

    let daily = finalize_days(days)?;
    let ndays = daily.day_hours.len();
    eprintln!(
        "[vessel_weather_risk] AGG baserun={baserun} hours={nhours} days={ndays} grid={}x{}",
        lat.len(),
        lon.len()
    );
    log_daily_preview(baserun, &daily.day_hours, &daily.levels);

    let root_attrs = json!({
        "method": cut.method,
        "temporal_aggregation": cut.temporal_aggregation,
        "coefs_version": coefs.version,
        "baserun": baserun,
        "wind_source": "atmos.u10/v10",
        "wind_unit": "knot",
    })
    .as_object()
    .unwrap()
    .clone();

    let writer = RiskZarrWriter::create(out_dir, &daily.day_hours, &lat, &lon, root_attrs)?;
    for (t, levels) in daily.levels.iter().enumerate() {
        writer.write_day_slice(t as u64, levels)?;
    }
    let risk_path = writer.finish()?;

    let meta_in = read_baserun_metadata(baserun_dir).unwrap_or(BaserunMetadata {
        baserun: Some(baserun.to_string()),
        wave_model: None,
        flow_model: None,
        atmos_model: None,
        wave_size_bytes: None,
        flow_size_bytes: None,
        atmos_size_bytes: None,
    });

    let wave_grid_shape = vec![ndays as u64, lat.len() as u64, lon.len() as u64];
    let elapsed = started.elapsed().as_secs_f64();
    let manifest = build_complete_manifest(
        baserun,
        &meta_in.wave_model,
        &meta_in.flow_model,
        &meta_in.atmos_model,
        &wave_grid_shape,
        ndays,
        &daily.day_hours,
        cut,
        &coefs.version,
        &wave_root.display().to_string(),
        elapsed,
    );
    publish_manifest(out_dir, &manifest)?;

    let latest = latest_dir(output_root);
    write_baserun_pointer(&latest, baserun)?;
    let t0 = daily.day_hours.first().copied().unwrap_or(0);
    let t1 = daily.day_hours.last().copied().unwrap_or(0);
    let status = json!({
        "baserun": baserun,
        "status": "complete",
        "time_length": ndays,
        "time_day_hours_utc": {"start": t0, "end": t1},
        "risk_zarr": risk_path.display().to_string(),
        "method": cut.method,
        "temporal_aggregation": cut.temporal_aggregation,
        "coefs_version": coefs.version,
    });
    atomic_write_json_value(&latest.join("status.json"), &status)?;
    write_success_marker(out_dir)?;

    eprintln!(
        "[vessel_weather_risk] DONE baserun={baserun} days={ndays} elapsed={elapsed:.1}s path={}",
        risk_path.display()
    );
    Ok(())
}

/// Entry used by `main`. Dry-run discovery; otherwise process pending/forced baseruns once.
pub fn run(cli: &Cli) -> Result<()> {
    let (coefs_cfg, cut) = coefs::load_config(&cli.config_dir)?;
    eprintln!(
        "vessel_weather_risk_worker {} | coefs={} method={} aggregation={} cutpoints=[{}, {}) encoding=0/2/3/4",
        env!("CARGO_PKG_VERSION"),
        coefs_cfg.version,
        cut.method,
        cut.temporal_aggregation,
        cut.low,
        cut.high
    );

    assert_output_not_ancestor_of_input(&cli.output_root, &cli.input_root)?;

    let ids = baseruns_to_process(
        &cli.input_root,
        &cli.output_root,
        cli.retention,
        cli.baserun.as_deref(),
    )?;

    if cli.dry_run {
        if ids.is_empty() {
            eprintln!("dry-run: no pending baserun in retention window");
        } else {
            eprintln!("dry-run pending baseruns:");
            for id in &ids {
                println!("{id}");
            }
        }
        return Ok(());
    }

    let gc_work = !cli.no_gc
        && cli.retention > 0
        && list_output_baseruns(&cli.output_root)?.len() > cli.retention;
    if ids.is_empty() && !gc_work {
        eprintln!("no pending baserun in retention window");
        return Ok(());
    }

    let _lock = IoLock::acquire(cli.io_lock.as_deref())?;

    let mut processed = Vec::new();
    for id in &ids {
        let baserun_dir = cli.input_root.join(id);
        process_baserun(&cli.output_root, &baserun_dir, id, &coefs_cfg, &cut)
            .with_context(|| format!("process_baserun {id}"))?;
        processed.push(id.clone());
    }

    if !cli.no_gc {
        let removed = gc_old_outputs(&cli.output_root, cli.retention, &processed)?;
        if removed.is_empty() {
            eprintln!(
                "[vessel_weather_risk] GC retention={} — tidak ada output lama yang dihapus",
                cli.retention
            );
        }
    }

    // Satu siklus. Watch loop (`interval_secs > 0`, bukan `--once`/`--dry-run`) ada di `main`.
    Ok(())
}
