//! Atomic writes for GeoJSON, status.json, baserun pointer, and _SUCCESS.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;

use crate::baserun::SUCCESS_MARKER;

pub fn atomic_write_bytes(final_path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = final_path
        .parent()
        .with_context(|| format!("parent missing for {}", final_path.display()))?;
    fs::create_dir_all(parent).with_context(|| format!("create_dir {}", parent.display()))?;
    let tmp = parent.join(format!(
        "{}.tmp",
        final_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("out")
    ));
    {
        let mut f = fs::File::create(&tmp).with_context(|| format!("create {}", tmp.display()))?;
        f.write_all(bytes)
            .with_context(|| format!("write {}", tmp.display()))?;
        f.sync_all().ok();
    }
    fs::rename(&tmp, final_path)
        .with_context(|| format!("rename {} -> {}", tmp.display(), final_path.display()))?;
    Ok(())
}

pub fn atomic_write_string(final_path: &Path, body: &str) -> Result<()> {
    atomic_write_bytes(final_path, body.as_bytes())
}

pub fn atomic_write_json<T: Serialize>(final_path: &Path, value: &T) -> Result<()> {
    let body = serde_json::to_string_pretty(value)?;
    atomic_write_string(final_path, &body)
}

pub fn atomic_write_json_value(final_path: &Path, value: &Value) -> Result<()> {
    let body = serde_json::to_string_pretty(value)?;
    atomic_write_string(final_path, &body)
}

pub fn write_baserun_pointer(latest_dir: &Path, baserun: &str) -> Result<()> {
    fs::create_dir_all(latest_dir)
        .with_context(|| format!("create_dir {}", latest_dir.display()))?;
    atomic_write_string(&latest_dir.join("baserun.txt"), &format!("{baserun}\n"))
}

pub fn read_baserun_pointer(latest_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(latest_dir.join("baserun.txt")).ok()?;
    let id = text.trim();
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

pub fn write_success_marker(out_dir: &Path) -> Result<()> {
    atomic_write_string(&out_dir.join(SUCCESS_MARKER), "ok\n")
}

pub fn publish_dir_rename(staging: &Path, final_path: &Path) -> Result<PathBuf> {
    if !staging.is_dir() {
        anyhow::bail!("missing staging dir {}", staging.display());
    }
    let backup = final_path.with_extension("replaced");
    if backup.exists() {
        if backup.is_dir() {
            fs::remove_dir_all(&backup)?;
        } else {
            fs::remove_file(&backup)?;
        }
    }
    if final_path.exists() {
        fs::rename(final_path, &backup)
            .with_context(|| format!("backup {}", final_path.display()))?;
    }
    match fs::rename(staging, final_path) {
        Ok(()) => {
            let _ = if backup.is_dir() {
                fs::remove_dir_all(&backup)
            } else {
                Ok(())
            };
            Ok(final_path.to_path_buf())
        }
        Err(e) => {
            if backup.exists() && !final_path.exists() {
                let _ = fs::rename(&backup, final_path);
            }
            Err(e).with_context(|| format!("publish {}", final_path.display()))
        }
    }
}

pub fn latest_dir(output_root: &Path) -> PathBuf {
    output_root.join("latest")
}
