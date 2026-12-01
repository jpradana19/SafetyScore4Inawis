//! Garbage-collect old output baseruns; keep newest N complete folders.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::baserun::{is_baserun_id, is_output_complete};

/// List complete output baserun dirs under `output_root`, oldest → newest.
///
/// Complete = `_SUCCESS` file + `risk.zarr` dir. Non-12-digit names (`latest/`)
/// and incomplete folders are ignored. Only scans `output_root` (never OFS input
/// or `/data/raid0/zarr/risk_score`).
pub fn list_output_baseruns(output_root: &Path) -> Result<Vec<String>> {
    let mut ids = Vec::new();

    if !output_root.is_dir() {
        return Ok(ids);
    }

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

    ids.sort();
    Ok(ids)
}

/// Delete complete output baserun dirs beyond the newest `keep` entries.
///
/// `protect` — baserun ids never deleted (e.g. just processed this cycle).
pub fn gc_old_outputs(output_root: &Path, keep: usize, protect: &[String]) -> Result<Vec<String>> {
    if keep == 0 {
        anyhow::bail!("retention must be at least 1");
    }

    let protect_set: HashSet<&str> = protect.iter().map(|s| s.as_str()).collect();
    let mut ids = list_output_baseruns(output_root)?;
    let mut removed = Vec::new();

    while ids.len() > keep {
        let Some(pos) = ids.iter().position(|id| !protect_set.contains(id.as_str())) else {
            eprintln!(
                "[vessel_weather_risk] GC retention={keep} — semua output dilindungi, tidak ada yang dihapus"
            );
            break;
        };
        let id = ids.remove(pos);
        let dir = output_root.join(&id);
        fs::remove_dir_all(&dir).with_context(|| format!("GC remove {}", dir.display()))?;
        eprintln!(
            "[vessel_weather_risk] GC removed output baserun {id} ({})",
            dir.display()
        );
        removed.push(id);
    }

    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baserun::{RISK_ZARR, SUCCESS_MARKER};
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_root() -> std::path::PathBuf {
        let n = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("vwr_gc_{}_{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_complete(root: &Path, id: &str) {
        let dir = root.join(id);
        fs::create_dir_all(dir.join(RISK_ZARR)).unwrap();
        fs::write(dir.join(SUCCESS_MARKER), b"").unwrap();
    }

    fn write_incomplete(root: &Path, id: &str) {
        let dir = root.join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(SUCCESS_MARKER), b"").unwrap();
    }

    #[test]
    fn keep_newest_three_deletes_oldest() {
        let root = temp_root();
        write_complete(&root, "202611011200");
        write_complete(&root, "202611021200");
        write_complete(&root, "202611031200");
        write_complete(&root, "202611041200");

        let removed = gc_old_outputs(&root, 3, &[]).unwrap();
        assert_eq!(removed, vec!["202611011200".to_string()]);
        assert_eq!(
            list_output_baseruns(&root).unwrap(),
            vec![
                "202611021200".to_string(),
                "202611031200".to_string(),
                "202611041200".to_string(),
            ]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn protect_blocks_delete_even_if_oldest() {
        let root = temp_root();
        write_complete(&root, "202611011200");
        write_complete(&root, "202611021200");
        write_complete(&root, "202611031200");
        write_complete(&root, "202611041200");

        let protect = vec!["202611011200".to_string()];
        let removed = gc_old_outputs(&root, 3, &protect).unwrap();
        assert_eq!(removed, vec!["202611021200".to_string()]);
        let left = list_output_baseruns(&root).unwrap();
        assert!(left.contains(&"202611011200".to_string()));
        assert!(!left.contains(&"202611021200".to_string()));
        assert_eq!(left.len(), 3);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn all_protected_leaves_more_than_keep() {
        let root = temp_root();
        write_complete(&root, "202611011200");
        write_complete(&root, "202611021200");
        write_complete(&root, "202611031200");
        write_complete(&root, "202611041200");

        let protect = vec![
            "202611011200".to_string(),
            "202611021200".to_string(),
            "202611031200".to_string(),
            "202611041200".to_string(),
        ];
        let removed = gc_old_outputs(&root, 3, &protect).unwrap();
        assert!(removed.is_empty());
        assert_eq!(list_output_baseruns(&root).unwrap().len(), 4);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn incomplete_and_latest_are_not_deleted() {
        let root = temp_root();
        write_complete(&root, "202611011200");
        write_complete(&root, "202611021200");
        write_complete(&root, "202611031200");
        write_complete(&root, "202611041200");
        write_incomplete(&root, "202611051200");
        fs::create_dir_all(root.join("latest")).unwrap();
        fs::write(root.join("latest").join("baserun.txt"), b"202611041200").unwrap();

        let removed = gc_old_outputs(&root, 3, &[]).unwrap();
        assert_eq!(removed, vec!["202611011200".to_string()]);
        assert!(root.join("202611051200").is_dir());
        assert!(root.join("latest").join("baserun.txt").is_file());
        assert_eq!(list_output_baseruns(&root).unwrap().len(), 3);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn keep_zero_errors() {
        let root = temp_root();
        let err = gc_old_outputs(&root, 0, &[]).unwrap_err();
        assert!(err.to_string().contains("retention must be at least 1"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_output_root_is_ok() {
        let root = std::env::temp_dir().join(format!("vwr_gc_missing_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let removed = gc_old_outputs(&root, 3, &[]).unwrap();
        assert!(removed.is_empty());
    }
}
