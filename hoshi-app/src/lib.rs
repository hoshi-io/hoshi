use tauri::{Manager, Emitter, async_runtime};
#[cfg(any(windows, target_os = "linux"))]
use tauri_plugin_deep_link::DeepLinkExt;
use tokio::sync::RwLock;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use hoshi_core::error::CoreError;
use tracing::{error};
use hoshi_core::logs::{new_log_store, MemoryLogLayer};

pub mod commands;
pub mod headless;
pub mod orientation;
pub mod immersive;
pub mod auth_webview;
pub mod player_surface;
pub mod anime4k;
pub mod proxy_protocol;

#[cfg(mobile)]
use crate::{
    headless::headless_plugin::{init as headless_plugin_init},
    orientation::orientation_plugin::{init as orientation_plugin_init},
    immersive::immersive_plugin::{init as immersive_plugin_init},
};

#[cfg(target_os = "android")]
use crate::auth_webview::auth_webview::init as auth_webview_init;

#[cfg(target_os = "android")]
mod android_tls;
#[cfg(target_os = "android")]
mod background_downloads;

#[derive(Default)]
pub struct TauriSession {
    pub user_id: RwLock<Option<String>>,
}

pub async fn require_auth(session_state: &TauriSession) -> Result<i32, CoreError> {
    let user = session_state.user_id.read().await;

    let uid_str = match &*user {
        Some(uid) => uid.clone(),
        None => return Err(CoreError::AuthError("error.auth.unauthorized".into())),
    };

    uid_str.parse::<i32>().map_err(|_| {
        CoreError::AuthError("error.auth.invalid_user_id".into())
    })
}

fn spawn_player_event_listener(app_handle: tauri::AppHandle, state: std::sync::Arc<hoshi_core::AppState>) {
    let mut rx = state.playback.subscribe_events();
    async_runtime::spawn(async move {
        loop {
            let event = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            };

            let emit_result = match event {
                hoshi_core::player::playback::PlaybackEvent::Position(pos) => app_handle.emit("player://position", pos),
                hoshi_core::player::playback::PlaybackEvent::Eof => app_handle.emit("player://eof", ()),
                hoshi_core::player::playback::PlaybackEvent::PauseChanged(paused) => app_handle.emit("player://pause-changed", paused),
                hoshi_core::player::playback::PlaybackEvent::Error(msg) => app_handle.emit("player://error", msg),
                hoshi_core::player::playback::PlaybackEvent::Buffered(t) => app_handle.emit("player://buffered", t),
                hoshi_core::player::playback::PlaybackEvent::Buffering(on) => app_handle.emit("player://buffering", on),
                hoshi_core::player::playback::PlaybackEvent::Interrupted => app_handle.emit("player://interrupted", ()),
            };

            if let Err(e) = emit_result {
                error!(error = ?e, "failed to emit player:// event to frontend");
            }
        }
    });
}

pub fn run_inner() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let log_store = new_log_store();

    let memory_layer = MemoryLogLayer {
        store: log_store.clone(),
        limit: 1000,
    };
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "hoshii_lib=info,hoshi_core=info,sandbox_js=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .with(memory_layer)
        .init();
    hoshi_core::logs::install_panic_hook();

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_opener::init());

    #[cfg(not(mobile))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
        }));

        // Size, position and maximized only: restoring visibility would show the hidden
        // headless windows (hl-*), decorations would undo the custom titlebar, and fullscreen
        // would reopen the app in the player's fullscreen.
        use tauri_plugin_window_state::StateFlags;
        builder = builder.plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .with_filter(|label| !label.starts_with("hl-"))
                .build(),
        );
        builder = builder.plugin(tauri_plugin_clipboard_manager::init());
    }

    #[cfg(mobile)]
    {
        builder = builder
            .plugin(headless_plugin_init())
            .plugin(orientation_plugin_init())
            .plugin(immersive_plugin_init())
            .plugin(player_surface::plugin::init())
            .plugin(tauri_plugin_sharekit::init());
    }

    #[cfg(target_os = "android")]
    {
        // Login page for Android TV, where the system browser flow doesn't work.
        builder = builder
            .plugin(tauri_plugin_android_tv_check::init())
            .plugin(auth_webview_init())
            .plugin(background_downloads::init());
    }

    let app = builder
        .register_asynchronous_uri_scheme_protocol("proxy", proxy_protocol::handle_async)
        .setup(move |app| {
            let base_dir = app.path().app_data_dir()
                .map_err(|e| format!("Failed to obtain app_data_dir: {e}"))?;

            let paths = hoshi_core::paths::AppPaths::from_base(base_dir);
            let headless = std::sync::Arc::new(headless::headless::TauriHeadless::new(app.handle().clone()));
            hoshi_core::logs::init_log_file(&paths.logs_path);
            #[cfg(target_os = "android")]
            android_tls::log_status();

            #[cfg(any(windows, target_os = "linux"))]
            {
                app.deep_link().register_all()?;
            }

            async_runtime::block_on(async {
                let shell = [
                    ("app", format!(
                        "Hoshi {} ({}, {}, {})",
                        app.package_info().version,
                        env!("HOSHI_APP_COMMIT"),
                        if cfg!(debug_assertions) { "debug" } else { "release" },
                        env!("HOSHI_APP_TARGET"),
                    )),
                    ("webview", tauri::webview_version().unwrap_or_else(|_| "unknown".into())),
                ];
                let state = hoshi_core::build(paths, headless, log_store, &shell).await
                    .map_err(|e| {
                        error!(error = ?e, "FATAL: Failed to build AppState during startup");
                        e
                    })?;

                app.manage(state);
                app.manage(TauriSession::default());

                #[cfg(mobile)]
                {
                    player_surface::flush_pending_surface();
                }

                #[cfg(not(windows))]
                player_surface::keep_awake::spawn(
                    app.handle().clone(),
                    app.state::<std::sync::Arc<hoshi_core::AppState>>().inner().clone(),
                );

                #[cfg(target_os = "android")]
                background_downloads::spawn(
                    app.handle().clone(),
                    app.state::<std::sync::Arc<hoshi_core::AppState>>().inner().clone(),
                );

                Ok::<(), CoreError>(())
            })?;

            // Forwards core's mpv event stream (position/pause/eof) to the
            // frontend as player:// Tauri events. Safe to spawn immediately
            {
                spawn_player_event_listener(app.handle().clone(), app.state::<std::sync::Arc<hoshi_core::AppState>>().inner().clone())
            }

            // A background tracker pull changed the list: the UI reloads it.
            {
                use tokio::sync::broadcast::error::RecvError;

                let app_handle = app.handle().clone();
                let mut rx = hoshi_core::tracker::sync::StartupSyncService::subscribe();
                async_runtime::spawn(async move {
                    while !matches!(rx.recv().await, Err(RecvError::Closed)) {
                        if let Err(e) = app_handle.emit("list-changed", ()) {
                            error!(error = ?e, "failed to emit list change");
                        }
                    }
                });
            }

            // An opened title got the data it was missing: its page loads it again.
            {
                use tokio::sync::broadcast::error::RecvError;

                let app_handle = app.handle().clone();
                let mut rx = hoshi_core::content::services::backfill::BackfillService::subscribe();
                async_runtime::spawn(async move {
                    loop {
                        let update = match rx.recv().await {
                            Ok(update) => update,
                            Err(RecvError::Lagged(_)) => continue,
                            Err(RecvError::Closed) => break,
                        };
                        if let Err(e) = app_handle.emit("content-updated", update) {
                            error!(error = ?e, "failed to emit content update");
                        }
                    }
                });
            }

            {
                use hoshi_core::downloads::{types::DownloadEvent, DownloadQueue};
                use tokio::sync::broadcast::error::RecvError;

                let app_handle = app.handle().clone();
                let mut rx = DownloadQueue::subscribe();
                async_runtime::spawn(async move {
                    loop {
                        let event = match rx.recv().await {
                            Ok(event) => event,
                            // Missed some: have the UI read everything again.
                            Err(RecvError::Lagged(_)) => DownloadEvent::Changed,
                            Err(RecvError::Closed) => break,
                        };
                        if let Err(e) = app_handle.emit("downloads", event) {
                            error!(error = ?e, "failed to emit download event");
                        }
                    }
                });
            }

            // Discord RPC is driven entirely off the same core event stream
            #[cfg(feature = "discord-rpc")]
            {
                let state = app.state::<std::sync::Arc<hoshi_core::AppState>>().inner().clone();
                async_runtime::spawn(hoshi_core::discord::run_activity_bridge(state));
            }

            // OS media controls (MPRIS / Windows flyout / Now Playing). Next/previous
            // episode go to the frontend, which owns the episode list.
            #[cfg(not(target_os = "android"))]
            {
                use hoshi_core::player::media_controls::{run_media_controls, MediaRequest};

                let state = app.state::<std::sync::Arc<hoshi_core::AppState>>().inner().clone();
                #[cfg(target_os = "windows")]
                let hwnd = app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as usize);
                #[cfg(not(target_os = "windows"))]
                let hwnd = None;

                let (tx, mut rx) = tokio::sync::broadcast::channel(8);
                async_runtime::spawn(run_media_controls(state.playback.clone(), hwnd, tx));

                let app_handle = app.handle().clone();
                async_runtime::spawn(async move {
                    while let Ok(request) = rx.recv().await {
                        let event = match request {
                            MediaRequest::Next => "player://next",
                            MediaRequest::Previous => "player://previous",
                        };
                        if let Err(e) = app_handle.emit(event, ()) {
                            error!(error = ?e, "failed to emit media control request");
                        }
                    }
                });
            }

            // Needed for libmpv integration on linux webview
            #[cfg(target_os = "linux")]
            {
                let state = app.state::<std::sync::Arc<hoshi_core::AppState>>().inner().clone();
                let window = app
                    .get_webview_window("main")
                    .ok_or("main window not found during setup")?;
                player_surface::attach(&window, state)?;
            }

            // Needed for libmpv integration on windows webview
            #[cfg(target_os = "windows")]
            {
                let window = app
                    .get_webview_window("main")
                    .ok_or("main window not found during setup")?;
                player_surface::attach(&window)?;
            }

            // Needed for libmpv integration on macos webview
            #[cfg(target_os = "macos")]
            {
                let state = app.state::<std::sync::Arc<hoshi_core::AppState>>().inner().clone();
                let window = app.get_webview_window("main").ok_or("main window not found during setup")?;
                player_surface::attach(&window, state)?;
            }

            Ok(())
        })
        .invoke_handler(commands::generate_handlers())
        .build(tauri::generate_context!())
        .map_err(|e| format!("Tauri runtime error: {e}"))?;


    app.run(|app_handle, event| {
        if let tauri::RunEvent::ExitRequested { .. } = event {
            let state = app_handle.state::<std::sync::Arc<hoshi_core::AppState>>().inner().clone();
            async_runtime::block_on(async {
                state.thumbnails.shutdown();
                if let Err(e) = state.playback.shutdown().await {
                    error!(error = ?e, "failed to shut down playback core on exit");
                }
                if let Err(e) = state.torrent.shutdown().await {
                    error!(error = ?e, "failed to shut down torrent engine on exit");
                }
            });
        }
    });

    Ok(())
}

#[cfg(not(mobile))]
pub fn run() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_inner()
}

#[cfg(mobile)]
#[tauri::mobile_entry_point]
pub fn run() {
    run_inner().expect("failed to run mobile app");
}