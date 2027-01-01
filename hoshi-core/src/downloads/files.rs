//! Layout: `<downloads>/<folder>/cover.jpg`, `<downloads>/<folder>/<id>/001.webp` for manga,
//! `<downloads>/<folder>/<id>/chapter.html` + `1.jpg`… for novels, `<downloads>/<folder>/<id>/video.mkv`
//! for episodes. Files keep their original format.

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use tracing::{info, warn};

use crate::downloads::repository::ItemDir;
use crate::storage::disk;

pub const NOVEL_FILE: &str = "chapter.html";
const VIDEO_STEM: &str = "video";
const PART_SUFFIX: &str = ".part";
/// Saved files are requested through the image proxy as `saved://<id>/<file>`.
const URL_SCHEME: &str = "saved://";

const IMAGE_TYPES: &[(&str, &str)] = &[
    ("jpg", "image/jpeg"),
    ("png", "image/png"),
    ("webp", "image/webp"),
    ("gif", "image/gif"),
    ("avif", "image/avif"),
    ("bmp", "image/bmp"),
    ("jxl", "image/jxl"),
    ("svg", "image/svg+xml"),
];

pub struct SavedFile {
    pub name: String,
    pub size: u64,
}

pub fn item_dir(root: &Path, item: &ItemDir) -> PathBuf {
    root.join(&item.folder).join(item.id.to_string())
}

pub fn saved_url(id: i64, name: &str) -> String {
    format!("{URL_SCHEME}{id}/{name}")
}

/// `saved://<id>/<file>` → (id, file). None if it isn't one, or if it points outside the folder.
pub fn parse_saved_url(url: &str) -> Option<(i64, &str)> {
    let (id, name) = url.strip_prefix(URL_SCHEME)?.split_once('/')?;
    let plain = !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.');
    Some((id.parse().ok()?, name)).filter(|_| plain && !name.is_empty())
}

pub fn is_saved_url(url: &str) -> bool {
    url.starts_with(URL_SCHEME)
}

pub fn content_type(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or_default();
    IMAGE_TYPES.iter().find(|(e, _)| *e == ext).map_or("application/octet-stream", |(_, mime)| mime)
}

/// Sites mislabel images and answer 200 with an error page, so the bytes decide.
pub fn image_ext(bytes: &[u8], content_type: &str) -> Option<&'static str> {
    let ext = match bytes {
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        [0x89, b'P', b'N', b'G', ..] => "png",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', b'f' | b's', ..] => "avif",
        [0xFF, 0x0A, ..] | [0, 0, 0, 0x0C, b'J', b'X', b'L', b' ', ..] => "jxl",
        [b'B', b'M', ..] => "bmp",
        _ if content_type.starts_with("image/svg") && !bytes.is_empty() => "svg",
        _ => return None,
    };
    Some(ext)
}

/// Where an episode goes, with the extension it has in the torrent.
pub fn video_dest(dir: &Path, original: &str) -> PathBuf {
    let ext = Path::new(original).extension().and_then(|e| e.to_str())
        .filter(|e| e.len() <= 5 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or("mkv");
    dir.join(format!("{VIDEO_STEM}.{}", ext.to_ascii_lowercase()))
}

pub fn video(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.file_stem().is_some_and(|s| s == VIDEO_STEM) && p.extension().is_some_and(|e| e != "part")
    })
}

/// Images by number. Empty if the folder doesn't exist. Leaves out files without anything in them,
/// which is what a power cut can turn a just saved one into.
pub fn numbered(dir: &Path) -> BTreeMap<usize, SavedFile> {
    let Ok(rd) = std::fs::read_dir(dir) else { return BTreeMap::new() };
    rd.flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let number = name.split_once('.').filter(|(_, ext)| !ext.contains('.'))?.0.parse().ok()?;
            let size = e.metadata().ok()?.len();
            (size > 0).then_some((number, SavedFile { name, size }))
        })
        .collect()
}

/// Written under another name first, so a file cut short by a crash never counts as saved.
pub async fn write(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let part = dir.join(format!("{name}{PART_SUFFIX}"));
    tokio::fs::write(&part, bytes).await?;
    tokio::fs::rename(&part, dir.join(name)).await
}

/// Creates the folder and drops what a previous run left half-written.
pub fn prepare(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for entry in std::fs::read_dir(dir)?.flatten() {
        if entry.file_name().to_string_lossy().ends_with(PART_SUFFIX) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    Ok(())
}

pub fn cover(root: &Path, folder: &str) -> Option<PathBuf> {
    std::fs::read_dir(root.join(folder)).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.file_stem().is_some_and(|s| s == "cover") && p.extension().is_some_and(|e| e != "part")
    })
}

pub fn remove_item(root: &Path, item: &ItemDir) {
    if let Err(e) = disk::remove_dir(&item_dir(root, item)) {
        warn!(id = item.id, error = ?e, "Failed to delete a saved chapter's files");
    }
}

/// Only the cover and the folder itself: anything else in there stays.
pub fn remove_folder(root: &Path, folder: &str) {
    while let Some(cover) = cover(root, folder) {
        if std::fs::remove_file(cover).is_err() {
            return;
        }
    }
    let _ = std::fs::remove_dir(root.join(folder));
}

/// Deletes chapters the database doesn't know (their title was deleted, or the app closed
/// halfway through removing them).
pub fn sweep(root: &Path, known: &HashSet<ItemDir>) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    for entry in rd.flatten().filter(|e| e.path().is_dir()) {
        let Ok(folder) = entry.file_name().into_string() else { continue };
        for child in std::fs::read_dir(entry.path()).into_iter().flatten().flatten() {
            let Some(id) = child.file_name().to_str().and_then(|n| n.parse().ok()) else { continue };
            let item = ItemDir { id, folder: folder.clone() };
            if !known.contains(&item) {
                info!(id, folder = %folder, "Deleting leftover files of a removed chapter");
                remove_item(root, &item);
            }
        }
        if !known.iter().any(|k| k.folder == folder) {
            remove_folder(root, &folder);
        }
    }
}

fn img_src() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?is)<img\b[^>]*?\ssrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>"']+))"#).unwrap()
    })
}

/// Links of a chapter's images, without repeats. The file of each one is named after its position here.
pub fn novel_images(html: &str) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    for caps in img_src().captures_iter(html) {
        let url = src_url(&caps);
        if is_remote(&url) && !urls.contains(&url) {
            urls.push(url);
        }
    }
    urls
}

/// Points the chapter's images to their saved copies. Ones without a copy keep their link.
pub fn localize_novel(html: &str, id: i64, images: &BTreeMap<usize, SavedFile>) -> String {
    let urls = novel_images(html);
    let mut out = String::with_capacity(html.len());
    let mut last = 0;
    for caps in img_src().captures_iter(html) {
        let url = src_url(&caps);
        let saved = urls.iter().position(|u| *u == url).and_then(|i| images.get(&(i + 1)));
        let (Some(saved), Some(src)) = (saved, src_match(&caps)) else { continue };
        out.push_str(&html[last..src.start()]);
        out.push_str(&saved_url(id, &saved.name));
        last = src.end();
    }
    out.push_str(&html[last..]);
    out
}

fn src_match<'h>(caps: &regex::Captures<'h>) -> Option<regex::Match<'h>> {
    (1..=3).find_map(|i| caps.get(i))
}

fn src_url(caps: &regex::Captures<'_>) -> String {
    src_match(caps).map(|m| m.as_str().trim().replace("&amp;", "&")).unwrap_or_default()
}

fn is_remote(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://") || url.starts_with("//")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_pages_are_missing() {
        let dir = std::env::temp_dir().join(format!("hoshi-empty-page-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("001.jpg"), b"image").unwrap();
        std::fs::write(dir.join("002.jpg"), b"").unwrap();
        let found: Vec<usize> = numbered(&dir).into_keys().collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found, [1]);
    }
}
