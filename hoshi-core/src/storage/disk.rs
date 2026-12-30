use std::path::Path;
use std::time::SystemTime;

use crate::core_err;
use crate::error::CoreResult;

pub fn free_space(path: &Path) -> CoreResult<u64> {
    fs2::available_space(path).map_err(|e| core_err!(Internal, "error.storage.disk_check_failed", e))
}

pub fn total_space(path: &Path) -> CoreResult<u64> {
    fs2::total_space(path).map_err(|e| core_err!(Internal, "error.storage.disk_check_failed", e))
}

/// (total bytes, newest mtime) for a directory tree. Symlinks aren't followed.
pub fn dir_stats(path: &Path) -> (u64, SystemTime) {
    let mut size = 0u64;
    let mut newest = SystemTime::UNIX_EPOCH;
    let mut stack = vec![path.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if let Ok(m) = meta.modified() {
                newest = newest.max(m);
            }
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                size += meta.len();
            }
        }
    }

    // Count the folder's own mtime so empty folders still age out.
    if let Ok(m) = std::fs::metadata(path).and_then(|m| m.modified()) {
        newest = newest.max(m);
    }
    (size, newest)
}

/// Already gone counts as removed.
pub fn remove_dir(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
