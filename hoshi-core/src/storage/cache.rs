//! A cache folder holds one sub-folder per entry, and any of them can be deleted unless in use.
//! Everything here blocks, except `mark_used`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use tracing::{info, warn};

use crate::storage::disk::{allocated, dir_stats, remove_dir};
use crate::storage::types::{CacheClearResult, CacheFile};

const LAST_USED_MARKER: &str = ".last_played";

pub struct CachedDir {
    pub key: String,
    pub path: PathBuf,
    pub size: u64,
    pub last_used: SystemTime,
    pub files: Vec<CacheFile>,
}

/// Touches the entry's marker, so its age counts from now.
pub async fn mark_used(dir: &Path) {
    let _ = tokio::fs::write(dir.join(LAST_USED_MARKER), b"").await;
}

/// Whether something was played from it.
pub fn was_used(dir: &Path) -> bool {
    dir.join(LAST_USED_MARKER).exists()
}

/// `is_key` tells the entries apart from anything else in `root`.
pub fn scan(root: &Path, with_files: bool, is_key: fn(&str) -> bool) -> Vec<CachedDir> {
    let Ok(read_dir) = std::fs::read_dir(root) else { return Vec::new() };
    read_dir
        .flatten()
        .filter_map(|e| {
            let key = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if !is_key(&key) || !path.is_dir() {
                return None;
            }
            let (size, last_used) = dir_stats(&path);
            let files = if with_files { dir_files(&path) } else { Vec::new() };
            Some(CachedDir { key, path, size, last_used, files })
        })
        .collect()
}

/// Deletes expired entries and, oldest first, enough others to get under `cap`.
/// Protected entries are never touched but count toward the total.
pub fn evict(mut entries: Vec<CachedDir>, protected: &HashSet<String>, ttl: Duration, cap: u64) {
    let mut total: u64 = entries.iter().map(|e| e.size).sum();
    entries.sort_by_key(|e| e.last_used);
    let now = SystemTime::now();

    for e in entries {
        if protected.contains(&e.key) {
            continue;
        }
        let expired = now.duration_since(e.last_used).is_ok_and(|age| age >= ttl);
        if !expired && total <= cap {
            continue;
        }
        match remove_dir(&e.path) {
            Ok(()) => {
                total = total.saturating_sub(e.size);
                info!(dir = %e.key, bytes = e.size, "evicted cache entry");
            }
            Err(err) => warn!(dir = %e.key, error = ?err, "failed to evict cache entry"),
        }
    }
}

/// Deletes every entry that isn't in `in_use`.
pub fn clear(entries: Vec<CachedDir>, in_use: &HashSet<String>) -> CacheClearResult {
    let mut result = CacheClearResult::default();
    for e in entries {
        if in_use.contains(&e.key) {
            result.skipped += 1;
            continue;
        }
        match remove_dir(&e.path) {
            Ok(()) => {
                result.removed += 1;
                result.freed_bytes += e.size;
            }
            Err(err) => {
                warn!(dir = %e.key, error = ?err, "failed to clear cache entry");
                result.skipped += 1;
            }
        }
    }
    result
}

fn dir_files(root: &Path) -> Vec<CacheFile> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let path = entry.path();
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let Ok(rel) = path.strip_prefix(root) else { continue };
            if rel == Path::new(LAST_USED_MARKER) {
                continue;
            }
            out.push(CacheFile {
                path: rel.to_string_lossy().replace('\\', "/"),
                size: allocated(&path, &meta),
            });
        }
    }

    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}
