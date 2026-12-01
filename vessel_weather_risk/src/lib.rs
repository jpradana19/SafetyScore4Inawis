//! Vessel weather risk worker library (groundwork stubs).
//!
//! Relay agents fill modules per
//! `rnd/vessel_weather_risk_agent_registry.md`.

pub mod baserun;
pub mod cli;
pub mod coefs;
pub mod daily_agg;
pub mod io_lock;
pub mod pipeline;
pub mod publish;
pub mod retention;
pub mod risk_level;
pub mod score;
pub mod zarr_store;
