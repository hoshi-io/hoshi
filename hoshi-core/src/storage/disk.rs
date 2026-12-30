use std::fs::Metadata;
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

/// What a file really takes. Torrent files have their full length from the start, mostly empty.
#[cfg(unix)]
pub fn allocated(_path: &Path, meta: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    (meta.blocks() * 512).min(meta.len())
}

#[cfg(windows)]
pub fn allocated(path: &Path, meta: &Metadata) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut high = 0u32;
    // SAFETY: `wide` is NUL-terminated, and both pointers outlive the call.
    let low = unsafe { GetCompressedFileSizeW(PCWSTR(wide.as_ptr()), Some(&mut high)) };
    if low == INVALID_FILE_SIZE {
        return meta.len(); // failed, or an exact multiple of 4 GB: the length is close enough
    }
    ((u64::from(high) << 32) | u64::from(low)).min(meta.len())
}

/// Renames when it can; across disks it copies, under another name until it's complete.
pub fn move_file(source: &Path, dest: &Path) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::rename(source, dest).is_ok() {
        return Ok(());
    }
    let part = dest.with_extension("part");
    if let Err(e) = std::fs::copy(source, &part) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, dest)?;
    let _ = std::fs::remove_file(source);
    Ok(())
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
                size += allocated(&entry.path(), &meta);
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
