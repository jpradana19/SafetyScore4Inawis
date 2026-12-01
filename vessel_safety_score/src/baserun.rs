//! Discover and validate OFS baserun directories (wave.zarr + flow.zarr + atmos.zarr).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::Value;

pub const WAVE_INPUT_VARS: &[&str] = &["hs"];
pub const FLOW_INPUT_VARS: &[&str] = &["u", "v"];
pub const ATMOS_INPUT_VARS: &[&str] = &["u10", "v10"];
pub const SUPPORTED_WAVE_MODELS: &[&str] = &["INACAWO_WAVES", "INAWAVES"];
const CONVERSION_DONE_MARKER: &str = "--DONE-- : Zarr update process completed successfully";
pub const SUCCESS_MARKER: &str = "_SUCCESS";
pub const SAFETY_SCORE_ZARR: &str = "safety_score.zarr";
/// Legacy v1 name — kept only for GC recognition of old dirs.
pub const SAFETY_GRIDS_ZARR: &str = "safety_grids.zarr";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaserunScan {
    pub id: String,
    pub path: PathBuf,
    pub wave_model: String,
    pub grid: WaveGridShape,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct BaserunMetadata {
    pub baserun: Option<String>,
    pub wave_model: Option<String>,
    pub flow_model: Option<String>,
    pub atmos_model: Option<String>,
    pub wave_size_bytes: Option<u64>,
    pub flow_size_bytes: Option<u64>,
    pub atmos_size_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaveGridShape {
    pub shape: Vec<u64>,
}

pub fn is_supported_wave_model(model: &str) -> bool {
    SUPPORTED_WAVE_MODELS.contains(&model)
}

pub fn read_baserun_metadata(baserun_dir: &Path) -> Result<BaserunMetadata> {
    let meta_path = baserun_dir.join("metadata.json");
    let text =
        fs::read_to_string(&meta_path).with_context(|| format!("read {}", meta_path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parse {}", meta_path.display()))
}

pub fn wave_zarr_path(baserun_dir: &Path) -> PathBuf {
    baserun_dir.join("wave.zarr")
}

pub fn flow_zarr_path(baserun_dir: &Path) -> PathBuf {
    baserun_dir.join("flow.zarr")
}

pub fn atmos_zarr_path(baserun_dir: &Path) -> PathBuf {
    baserun_dir.join("atmos.zarr")
}

pub fn is_baserun_id(name: &str) -> bool {
    name.len() == 12 && name.chars().all(|c| c.is_ascii_digit())
}

fn read_zarray_meta(var_dir: &Path) -> Result<(Vec<u64>, Vec<u64>)> {
    let zarray = var_dir.join(".zarray");
    let txt = fs::read_to_string(&zarray).with_context(|| format!("read {}", zarray.display()))?;
    let v: Value =
        serde_json::from_str(&txt).with_context(|| format!("parse {}", zarray.display()))?;
    let shape = json_u64_array(v.get("shape"), "shape")?;
    let chunks = json_u64_array(v.get("chunks"), "chunks")?;
    Ok((shape, chunks))
}

fn json_u64_array(value: Option<&Value>, field: &str) -> Result<Vec<u64>> {
    let arr = value
        .and_then(|v| v.as_array())
        .with_context(|| format!("missing array field `{field}` in .zarray"))?;
    arr.iter()
        .map(|x| {
            x.as_u64()
                .with_context(|| format!("invalid u64 in `{field}`"))
        })
        .collect()
}

fn expected_chunk_count(shape: &[u64], chunks: &[u64]) -> Result<u64> {
    if shape.len() != chunks.len() {
        bail!("shape/chunks rank mismatch");
    }
    Ok(shape
        .iter()
        .zip(chunks.iter())
        .map(|(s, c)| (*s + *c - 1) / *c)
        .product())
}

fn count_data_chunk_files(var_dir: &Path) -> Result<u64> {
    let mut n = 0u64;
    for entry in fs::read_dir(var_dir)
        .with_context(|| format!("read_dir {}", var_dir.display()))?
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name != ".zarray" && name != ".zattrs" {
            n += 1;
        }
    }
    Ok(n)
}

fn variable_has_all_chunks(var_dir: &Path) -> Result<bool> {
    if !var_dir.join(".zarray").is_file() {
        return Ok(false);
    }
    let (shape, chunks) = read_zarray_meta(var_dir)?;
    let expected = expected_chunk_count(&shape, &chunks)?;
    let actual = count_data_chunk_files(var_dir)?;
    Ok(actual == expected)
}

fn wave_var_dir(wave_root: &Path, name: &str) -> PathBuf {
    wave_root.join(name)
}

fn coord_lengths_match_grid(wave_root: &Path, grid_shape: &[u64]) -> bool {
    if grid_shape.len() < 3 {
        return false;
    }
    let expected = [("time", 0usize), ("lat", 1), ("lon", 2)];
    for (coord, dim_idx) in expected {
        let dir = wave_var_dir(wave_root, coord);
        let Ok((coord_shape, _)) = read_zarray_meta(&dir) else {
            return false;
        };
        if coord_shape.len() != 1 || coord_shape[0] != grid_shape[dim_idx] {
            return false;
        }
    }
    true
}

pub fn discover_wave_grid_shape(wave_root: &Path) -> Result<WaveGridShape> {
    let hs_dir = wave_var_dir(wave_root, "hs");
    let (shape, _) = read_zarray_meta(&hs_dir).context("read hs .zarray")?;
    for var in &WAVE_INPUT_VARS[1..] {
        let dir = wave_var_dir(wave_root, var);
        let (other, _) = read_zarray_meta(&dir).with_context(|| format!("read {var} .zarray"))?;
        if other != shape {
            bail!(
                "shape mismatch: hs {shape:?} vs {var} {other:?} under {}",
                wave_root.display()
            );
        }
    }
    Ok(WaveGridShape { shape })
}

pub fn has_complete_wave(wave_root: &Path) -> bool {
    if !wave_root.is_dir() || !wave_root.join(".zgroup").is_file() {
        return false;
    }
    let Ok(grid) = discover_wave_grid_shape(wave_root) else {
        return false;
    };
    for var in WAVE_INPUT_VARS {
        let dir = wave_var_dir(wave_root, var);
        match variable_has_all_chunks(&dir) {
            Ok(true) => {}
            _ => return false,
        }
    }
    if !coord_lengths_match_grid(wave_root, &grid.shape) {
        return false;
    }
    true
}

/// Flow readiness: group + u/v arrays with matching lat/lon to wave, depth includes 0.
/// Full chunk completeness for flow can be expensive; require .zarray + matching spatial dims.
pub fn has_usable_flow(flow_root: &Path, wave_nlat: u64, wave_nlon: u64) -> bool {
    if !flow_root.is_dir() || !flow_root.join(".zgroup").is_file() {
        return false;
    }
    let depth_dir = flow_root.join("depth");
    let Ok((depth_shape, _)) = read_zarray_meta(&depth_dir) else {
        return false;
    };
    if depth_shape.len() != 1 || depth_shape[0] == 0 {
        return false;
    }
    for var in FLOW_INPUT_VARS {
        let dir = flow_root.join(var);
        let Ok((shape, _)) = read_zarray_meta(&dir) else {
            return false;
        };
        // Expected [time, depth, lat, lon]
        if shape.len() != 4 {
            return false;
        }
        if shape[2] != wave_nlat || shape[3] != wave_nlon {
            return false;
        }
        if !dir.join(".zarray").is_file() {
            return false;
        }
    }
    let lat_ok = read_zarray_meta(&flow_root.join("lat"))
        .ok()
        .map(|(s, _)| s == vec![wave_nlat])
        .unwrap_or(false);
    let lon_ok = read_zarray_meta(&flow_root.join("lon"))
        .ok()
        .map(|(s, _)| s == vec![wave_nlon])
        .unwrap_or(false);
    lat_ok && lon_ok
}

fn conversion_log_complete(baserun_dir: &Path) -> bool {
    let log_path = baserun_dir.join("conversion.log");
    let Ok(text) = fs::read_to_string(&log_path) else {
        return false;
    };
    text.contains(CONVERSION_DONE_MARKER)
}

fn metadata_ready(baserun_dir: &Path, id: &str) -> bool {
    let Ok(parsed) = read_baserun_metadata(baserun_dir) else {
        return false;
    };
    match parsed.baserun.as_deref() {
        Some(b) if b != id => return false,
        None => {}
        Some(_) => {}
    }
    let Some(ref wave_model) = parsed.wave_model else {
        return false;
    };
    if !is_supported_wave_model(wave_model) {
        return false;
    }
    if matches!(parsed.wave_size_bytes, Some(0)) {
        return false;
    }
    true
}

fn build_baserun_scan(path: PathBuf, id: String) -> Result<BaserunScan> {
    let meta = read_baserun_metadata(&path)?;
    let wave_model = meta
        .wave_model
        .filter(|m| is_supported_wave_model(m))
        .with_context(|| format!("unsupported or missing wave_model in {}", path.display()))?;
    let grid = discover_wave_grid_shape(&wave_zarr_path(&path))?;
    Ok(BaserunScan {
        id,
        path,
        wave_model,
        grid,
    })
}

pub fn is_complete_input_baserun(baserun_dir: &Path, id: &str) -> bool {
    if !is_baserun_id(id) || !baserun_dir.is_dir() {
        return false;
    }
    if !conversion_log_complete(baserun_dir) {
        return false;
    }
    if !metadata_ready(baserun_dir, id) {
        return false;
    }
    let wave_root = wave_zarr_path(baserun_dir);
    if !has_complete_wave(&wave_root) {
        return false;
    }
    let Ok(grid) = discover_wave_grid_shape(&wave_root) else {
        return false;
    };
    if grid.shape.len() < 3 {
        return false;
    }
    if !has_usable_flow(&flow_zarr_path(baserun_dir), grid.shape[1], grid.shape[2]) {
        return false;
    }
    has_usable_atmos(&atmos_zarr_path(baserun_dir))
}

/// Atmos readiness: group + u10/v10 with time/lat/lon (grid may differ from wave).
pub fn has_usable_atmos(atmos_root: &Path) -> bool {
    if !atmos_root.is_dir() || !atmos_root.join(".zgroup").is_file() {
        return false;
    }
    for var in ATMOS_INPUT_VARS {
        let dir = atmos_root.join(var);
        let Ok((shape, _)) = read_zarray_meta(&dir) else {
            return false;
        };
        // Expected [time, lat, lon]
        if shape.len() != 3 || shape[0] == 0 {
            return false;
        }
    }
    read_zarray_meta(&atmos_root.join("lat")).is_ok()
        && read_zarray_meta(&atmos_root.join("lon")).is_ok()
        && read_zarray_meta(&atmos_root.join("time")).is_ok()
}

pub fn is_output_complete(output_root: &Path, baserun: &str) -> bool {
    let dir = output_root.join(baserun);
    dir.join(SUCCESS_MARKER).is_file() && dir.join(SAFETY_SCORE_ZARR).is_dir()
}

/// Refuse an output root that is the OFS input or a parent of it.
///
/// GC deletes direct children of `output_root`. An ancestor would let that
/// delete reach input baseruns, for example `/data/raid0/zarr` over `ofs-latest`.
pub fn assert_output_not_ancestor_of_input(output_root: &Path, input_root: &Path) -> Result<()> {
    let output = canonicalize_root(output_root)
        .with_context(|| format!("output_root {}", output_root.display()))?;
    let input = input_root
        .canonicalize()
        .with_context(|| format!("input_root {}", input_root.display()))?;
    if input.starts_with(&output) {
        bail!(
            "output_root {} must not be the input_root or its parent ({})",
            output.display(),
            input.display()
        );
    }
    Ok(())
}

fn canonicalize_root(path: &Path) -> Result<PathBuf> {
    if path.exists() {
        return path
            .canonicalize()
            .with_context(|| format!("canonicalize {}", path.display()));
    }
    let name = path
        .file_name()
        .with_context(|| format!("output_root {} has no file name", path.display()))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.exists() {
        bail!("output_root parent does not exist: {}", parent.display());
    }
    let parent_c = parent
        .canonicalize()
        .with_context(|| format!("canonicalize {}", parent.display()))?;
    Ok(parent_c.join(name))
}

pub fn scan_complete_input_baseruns(input_root: &Path) -> Result<Vec<BaserunScan>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(input_root)
        .with_context(|| format!("read_dir {}", input_root.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
    {
        let id = match entry.file_name().into_string() {
            Ok(name) if is_baserun_id(&name) => name,
            _ => continue,
        };
        let path = entry.path();
        if is_complete_input_baserun(&path, &id) {
            match build_baserun_scan(path, id.clone()) {
                Ok(scan) => found.push(scan),
                Err(e) => crate::log!("[vessel_safety] skip baserun {id}: {e:#}"),
            }
        }
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(found)
}

pub fn scan_pending_input_baseruns(
    input_root: &Path,
    output_root: &Path,
) -> Result<Vec<BaserunScan>> {
    Ok(scan_complete_input_baseruns(input_root)?
        .into_iter()
        .filter(|s| !is_output_complete(output_root, &s.id))
        .collect())
}

pub fn baseruns_to_process(
    input_root: &Path,
    output_root: &Path,
    forced: Option<String>,
    retention: usize,
) -> Result<Vec<String>> {
    if retention == 0 {
        bail!("retention must be at least 1");
    }

    if let Some(b) = forced {
        let p = input_root.join(&b);
        if !p.is_dir() {
            bail!("baserun directory not found: {}", p.display());
        }
        if !is_complete_input_baserun(&p, &b) {
            bail!(
                "baserun {} is incomplete or still being written under {}",
                b,
                p.display()
            );
        }
        return Ok(vec![b]);
    }

    let complete_inputs = scan_complete_input_baseruns(input_root)?;
    let in_window: std::collections::HashSet<&str> = complete_inputs
        .iter()
        .rev()
        .take(retention)
        .map(|s| s.id.as_str())
        .collect();

    let pending = scan_pending_input_baseruns(input_root, output_root)?
        .into_iter()
        .filter(|s| in_window.contains(s.id.as_str()))
        .collect::<Vec<_>>();

    Ok(pending
        .into_iter()
        .last()
        .map(|s| vec![s.id])
        .unwrap_or_default())
}

pub fn read_hs_fill_f32(wave_root: &Path) -> f32 {
    let p = wave_root.join("hs/.zarray");
    let Ok(txt) = fs::read_to_string(&p) else {
        return f32::NAN;
    };
    let Ok(v) = serde_json::from_str::<Value>(&txt) else {
        return f32::NAN;
    };
    if let Some(fv) = v.get("fill_value") {
        if let Some(n) = fv.as_f64() {
            return n as f32;
        }
        if let Some(s) = fv.as_str() {
            if s.eq_ignore_ascii_case("nan") || s == "NaN" {
                return f32::NAN;
            }
        }
    }
    f32::NAN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baserun_id_format() {
        assert!(is_baserun_id("202611181200"));
        assert!(!is_baserun_id("2026111812"));
    }

    fn temp_root(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vss_guard_{label}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn output_parent_of_input_is_rejected() {
        let root = temp_root("parent");
        let input = root.join("ofs-latest");
        fs::create_dir_all(&input).unwrap();
        let err = assert_output_not_ancestor_of_input(&root, &input).unwrap_err();
        assert!(err.to_string().contains("must not be the input_root"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn same_output_and_input_is_rejected() {
        let root = temp_root("same");
        let err = assert_output_not_ancestor_of_input(&root, &root).unwrap_err();
        assert!(err.to_string().contains("must not be the input_root"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sibling_output_is_allowed() {
        let root = temp_root("sibling");
        let input = root.join("ofs-latest");
        let output = root.join("inawisshipscore");
        fs::create_dir_all(&input).unwrap();
        fs::create_dir_all(&output).unwrap();
        assert_output_not_ancestor_of_input(&output, &input).unwrap();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_output_dir_is_allowed_when_parent_exists() {
        let root = temp_root("missing");
        let input = root.join("ofs-latest");
        fs::create_dir_all(&input).unwrap();
        let output = root.join("inawisshipscore");
        assert_output_not_ancestor_of_input(&output, &input).unwrap();
        let _ = fs::remove_dir_all(&root);
    }
}
