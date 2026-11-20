//! Map AIS `ship_type` → 4 IBF vessel classes.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VesselClassKey {
    Nelayan,
    Tongkang,
    Ferry,
    KapalBesar,
}

impl VesselClassKey {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Nelayan => "nelayan",
            Self::Tongkang => "tongkang",
            Self::Ferry => "ferry",
            Self::KapalBesar => "kapal_besar",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Nelayan => "Nelayan",
            Self::Tongkang => "Tongkang",
            Self::Ferry => "Ferry",
            Self::KapalBesar => "Kapal Besar",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s {
            "nelayan" => Some(Self::Nelayan),
            "tongkang" => Some(Self::Tongkang),
            "ferry" => Some(Self::Ferry),
            "kapal_besar" => Some(Self::KapalBesar),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VesselClass {
    pub key: VesselClassKey,
    pub label: String,
}

#[derive(Debug, Deserialize)]
struct MapEntry {
    vessel_class: String,
    vessel_class_key: String,
}

#[derive(Debug, Deserialize)]
struct MapFile {
    version: String,
    map: HashMap<String, MapEntry>,
    exclude: Vec<i32>,
}

#[derive(Debug, Clone)]
pub struct VesselClassMap {
    pub version: String,
    map: HashMap<i32, VesselClass>,
    exclude: HashSet<i32>,
}

impl VesselClassMap {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("read vessel class map {}", path.display()))?;
        let parsed: MapFile = serde_json::from_str(&text)
            .with_context(|| format!("parse vessel class map {}", path.display()))?;

        let mut map = HashMap::new();
        for (k, v) in parsed.map {
            let code: i32 = k
                .parse()
                .with_context(|| format!("invalid ship_type key `{k}`"))?;
            let key = VesselClassKey::from_key(&v.vessel_class_key).with_context(|| {
                format!("unknown vessel_class_key `{}`", v.vessel_class_key)
            })?;
            map.insert(
                code,
                VesselClass {
                    key,
                    label: v.vessel_class,
                },
            );
        }

        Ok(Self {
            version: parsed.version,
            map,
            exclude: parsed.exclude.into_iter().collect(),
        })
    }

    /// `None` = exclude (e.g. Navigation Aids).
    pub fn map_ship_type(&self, code: i32) -> Option<&VesselClass> {
        if self.exclude.contains(&code) {
            return None;
        }
        self.map.get(&code)
    }
}
