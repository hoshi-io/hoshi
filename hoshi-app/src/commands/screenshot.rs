use std::path::{Path, PathBuf};
use std::sync::Arc;

use hoshi_core::error::CoreError;
use hoshi_core::player::frame::encode_jpeg;
use hoshi_core::AppState;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

const JPEG_QUALITY: u8 = 92;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotResult {
    pub path: String,
    /// Desktop only: the image is also on the clipboard.
    pub copied: bool,
}

fn failed(e: impl std::fmt::Debug) -> CoreError {
    tracing::error!(error = ?e, "screenshot failed");
    CoreError::Internal("error.playback.screenshot_failed".into())
}

/// `name` is a display name like "Title - E05 - 12m34s"; it gets sanitized per platform.
#[tauri::command]
pub async fn take_screenshot(
    app: AppHandle,
    #[allow(unused_variables)] window: tauri::WebviewWindow,
    state: State<'_, Arc<AppState>>,
    subtitles: bool,
    name: String,
) -> Result<ScreenshotResult, CoreError> {
    // Render-API platforms read the frame back from GL; elsewhere mpv's screenshot works.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let img = crate::player_surface::gl_capture::capture(state.inner(), subtitles).await?;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let img = state.playback.screenshot(subtitles).await?;

    #[cfg(not(mobile))]
    {
        use tauri_plugin_clipboard_manager::ClipboardExt;

        let dir = app.path().picture_dir()
            .or_else(|_| app.path().download_dir())
            .map_err(failed)?
            .join("Hoshi");
        let file_name = desktop_file_name(&name);

        let (path, rgba, w, h) = tauri::async_runtime::spawn_blocking(move || -> Result<_, CoreError> {
            let jpeg = encode_jpeg(&img, JPEG_QUALITY).ok_or("jpeg encode").map_err(failed)?;
            std::fs::create_dir_all(&dir).map_err(failed)?;
            let path = unique_path(&dir, &file_name);
            std::fs::write(&path, jpeg).map_err(failed)?;
            let (w, h) = img.dimensions();
            let rgba: Vec<u8> = img.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            Ok((path, rgba, w, h))
        }).await.map_err(failed)??;

        let copied = app.clipboard()
            .write_image(&tauri::image::Image::new_owned(rgba, w, h))
            .inspect_err(|e| tracing::warn!(error = ?e, "screenshot: clipboard write failed"))
            .is_ok();

        Ok(ScreenshotResult { path: path.to_string_lossy().into_owned(), copied })
    }

    #[cfg(mobile)]
    {
        use tauri_plugin_sharekit::{ShareExt, ShareFileOptions};

        let cache = app.path().app_cache_dir().map_err(failed)?;
        let file_name = mobile_file_name(&name);

        let path = tauri::async_runtime::spawn_blocking(move || -> Result<PathBuf, CoreError> {
            let jpeg = encode_jpeg(&img, JPEG_QUALITY).ok_or("jpeg encode").map_err(failed)?;
            // sharekit copies the file into the cache root before sharing, so ours lives in a
            // subfolder (same-path copy would truncate it) and old copies get cleaned up here.
            clear_old_shots(&cache);
            let dir = cache.join("screenshots");
            std::fs::create_dir_all(&dir).map_err(failed)?;
            let path = dir.join(&file_name);
            std::fs::write(&path, jpeg).map_err(failed)?;
            Ok(path)
        }).await.map_err(failed)??;

        let url = format!("file://{}", path.to_string_lossy());
        let share_app = app.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            share_app.share().share_file(window, url, ShareFileOptions {
                mime_type: Some("image/jpeg".into()),
                title: None,
                position: None,
            })
        }).await.map_err(failed)?;

        if let Err(e) = result {
            // Closing the share sheet comes back as an error; that's not a failure.
            if !format!("{e:?}").to_lowercase().contains("cancel") {
                return Err(failed(e));
            }
        }

        Ok(ScreenshotResult { path: path.to_string_lossy().into_owned(), copied: false })
    }
}

#[cfg(not(mobile))]
fn desktop_file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    let clean: String = clean.chars().take(120).collect();
    format!("{}.jpg", if clean.is_empty() { "Hoshi screenshot" } else { &clean })
}

#[cfg(not(mobile))]
fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let path = dir.join(file_name);
    if !path.exists() { return path; }
    let stem = file_name.trim_end_matches(".jpg");
    (2..).map(|n| dir.join(format!("{stem} ({n}).jpg"))).find(|p| !p.exists()).unwrap()
}

/// ASCII only: iOS's share code parses the path with `URL(string:)`.
#[cfg(mobile)]
fn mobile_file_name(name: &str) -> String {
    let mut out = String::from("Hoshi_");
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '-' {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let out: String = out.trim_end_matches('_').chars().take(100).collect();
    format!("{out}.jpg")
}

#[cfg(mobile)]
fn clear_old_shots(cache: &Path) {
    let _ = std::fs::remove_dir_all(cache.join("screenshots"));
    if let Ok(entries) = std::fs::read_dir(cache) {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("Hoshi_") && n.ends_with(".jpg") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}
