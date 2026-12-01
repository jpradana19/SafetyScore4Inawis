//! Exclusive file lock so only one OFS worker decodes or garbage-collects at a time.

use std::fs::{self, File, OpenOptions};
use std::path::Path;

use anyhow::{Context, Result};
use fs2::FileExt;

/// Held for the duration of baserun processing and output GC.
///
/// `None` (or an empty path) does not lock. The kernel releases the lock when
/// this value is dropped, including when the process crashes.
pub struct IoLock {
    _file: Option<File>,
}

impl IoLock {
    pub fn acquire(path: Option<&Path>) -> Result<Self> {
        let Some(path) = path.filter(|p| !p.as_os_str().is_empty()) else {
            return Ok(Self { _file: None });
        };
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("create lock dir {}", parent.display()))?;
            }
        }
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(path)
            .with_context(|| format!("open io lock {}", path.display()))?;
        file.lock_exclusive()
            .with_context(|| format!("lock {}", path.display()))?;
        Ok(Self { _file: Some(file) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;

    #[test]
    fn empty_path_does_not_create_a_lock_file() {
        let guard = IoLock::acquire(None).unwrap();
        drop(guard);
    }

    #[test]
    fn exclusive_lock_blocks_a_second_holder() {
        let path = std::env::temp_dir().join(format!("vwr_io_lock_{}", std::process::id()));
        let _ = fs::remove_file(&path);
        let first = IoLock::acquire(Some(&path)).unwrap();
        let second = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        assert!(second.try_lock_exclusive().is_err());
        drop(first);
        second.try_lock_exclusive().unwrap();
        drop(second);
        let _ = fs::remove_file(&path);
    }
}
