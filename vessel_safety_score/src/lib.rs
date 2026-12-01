//! Vessel safety score worker library (v2: hourly safety_score.zarr).
//!
//! Legacy v1 modules kept on disk but not compiled: `ais.rs`, `sebaran_geojson.rs`.

pub mod baserun;
pub mod cli;
pub mod coefs;
pub mod grid_cache;
pub mod io_lock;
pub mod log;
pub mod pipeline;
pub mod publish;
pub mod score;
pub mod vessel_class;
pub mod zarr_store;

pub use pipeline::{load_app_config, run_once, AppConfig};
