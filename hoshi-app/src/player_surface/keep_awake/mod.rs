//! Stops the screen from dimming and locking while a video is actually playing.
//! Not needed on Windows: mpv owns a window there and does it itself.

use std::sync::Arc;

use hoshi_core::AppState;
use tauri::AppHandle;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::Blocker;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos::Blocker;

#[cfg(mobile)]
mod mobile;
#[cfg(mobile)]
use mobile::Blocker;

pub fn spawn(app: AppHandle, state: Arc<AppState>) {
    let mut visible = state.playback.subscribe_surface();
    let mut paused = state.playback.subscribe_paused();
    tauri::async_runtime::spawn(async move {
        let mut blocker = Blocker::new(app);
        let mut current = false;
        loop {
            let on = *visible.borrow_and_update() && !*paused.borrow_and_update();
            if on != current {
                current = on;
                if let Err(e) = blocker.set(on).await {
                    tracing::warn!(error = %e, on, "failed to change the screen keep-awake state");
                }
            }
            let changed = tokio::select! {
                r = visible.changed() => r,
                r = paused.changed() => r,
            };
            if changed.is_err() { break; }
        }
    });
}
