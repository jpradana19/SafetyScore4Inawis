//! Logistic regression coefficients for 4 vessel classes.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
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
    pub wind_unit_convert: String,
    pub ms_to_knot: f64,
    pub classes: Classes,
}

impl CoefsConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("read coefs {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("parse coefs {}", path.display()))
    }

    pub fn iter_classes(&self) -> [(&str, &ClassCoefs); 4] {
        [
            ("nelayan", &self.classes.nelayan),
            ("tongkang", &self.classes.tongkang),
            ("ferry", &self.classes.ferry),
            ("kapal_besar", &self.classes.kapal_besar),
        ]
    }
}
