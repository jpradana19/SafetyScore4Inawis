//! Load `coefs.json` and `cutpoints.json`.

use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct ClassCoefs {
    pub label: String,
    #[serde(rename = "const")]
    pub intercept: f64,
    pub angin: f64,
    pub gelombang: f64,
    pub arus: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Classes {
    pub nelayan: ClassCoefs,
    pub tongkang: ClassCoefs,
    pub ferry: ClassCoefs,
    pub kapal_besar: ClassCoefs,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CoefsConfig {
    pub version: String,
    pub ms_to_knot: f64,
    pub classes: Classes,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Encoding {
    pub nodata: u8,
    pub low: u8,
    pub moderate: u8,
    pub high: u8,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CutpointsConfig {
    pub method: String,
    pub temporal_aggregation: String,
    pub low: f64,
    pub high: f64,
    pub encoding: Encoding,
}

pub fn load_coefs(config_dir: &Path) -> Result<CoefsConfig> {
    let path = config_dir.join("coefs.json");
    let raw = std::fs::read_to_string(&path)
        .with_context(|| format!("read coefs from {}", path.display()))?;
    let cfg: CoefsConfig = serde_json::from_str(&raw)
        .with_context(|| format!("parse coefs JSON from {}", path.display()))?;
    Ok(cfg)
}

pub fn load_cutpoints(config_dir: &Path) -> Result<CutpointsConfig> {
    let path = config_dir.join("cutpoints.json");
    let raw = std::fs::read_to_string(&path)
        .with_context(|| format!("read cutpoints from {}", path.display()))?;
    let cfg: CutpointsConfig = serde_json::from_str(&raw)
        .with_context(|| format!("parse cutpoints JSON from {}", path.display()))?;
    validate_cutpoints(&cfg)?;
    Ok(cfg)
}

fn validate_cutpoints(cfg: &CutpointsConfig) -> Result<()> {
    if cfg.temporal_aggregation != "daily_max_utc" {
        bail!(
            "unsupported temporal_aggregation: {} (expected daily_max_utc)",
            cfg.temporal_aggregation
        );
    }
    if !(cfg.low < cfg.high) {
        bail!(
            "invalid cutpoints: low ({}) must be < high ({})",
            cfg.low,
            cfg.high
        );
    }
    let enc = &cfg.encoding;
    if enc.nodata != 0 || enc.low != 2 || enc.moderate != 3 || enc.high != 4 {
        bail!(
            "invalid encoding: expected nodata=0 low=2 moderate=3 high=4, got nodata={} low={} moderate={} high={}",
            enc.nodata,
            enc.low,
            enc.moderate,
            enc.high
        );
    }
    Ok(())
}

/// Load both config files from `config_dir`.
pub fn load_config(config_dir: &Path) -> Result<(CoefsConfig, CutpointsConfig)> {
    let coefs = load_coefs(config_dir)
        .with_context(|| format!("load coefs from {}", config_dir.display()))?;
    let cutpoints = load_cutpoints(config_dir)
        .with_context(|| format!("load cutpoints from {}", config_dir.display()))?;
    Ok((coefs, cutpoints))
}
