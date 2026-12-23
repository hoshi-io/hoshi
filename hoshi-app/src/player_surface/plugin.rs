use tauri::{
    plugin::{Builder, PluginApi, PluginHandle, TauriPlugin},
    Manager, Wry,
};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "com.ninelfx.hoshi";

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_player_surface);

pub struct PlayerSurfacePlugin(#[allow(dead_code)] pub PluginHandle<Wry>);

#[derive(serde::Serialize)]
struct KeepAwakeArgs {
    on: bool,
}

/// Stops the screen from dimming and locking while a video is actually playing.
pub fn spawn_keep_awake(app: tauri::AppHandle, state: std::sync::Arc<hoshi_core::AppState>) {
    let mut visible = state.playback.subscribe_surface();
    let mut paused = state.playback.subscribe_paused();
    tauri::async_runtime::spawn(async move {
        let mut current = false;
        loop {
            let on = *visible.borrow_and_update() && !*paused.borrow_and_update();
            if on != current {
                current = on;
                let result = app
                    .state::<PlayerSurfacePlugin>()
                    .0
                    .run_mobile_plugin_async::<serde_json::Value>("setKeepAwake", KeepAwakeArgs { on })
                    .await;
                if let Err(e) = result {
                    tracing::warn!(?e, on, "failed to change the screen keep-awake state");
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

pub fn init() -> TauriPlugin<Wry> {
    Builder::new("player-surface")
        .setup(|app, api: PluginApi<Wry, ()>| {
            crate::player_surface::attach(app);

            #[cfg(target_os = "android")]
            let handle = api
                .register_android_plugin(PLUGIN_IDENTIFIER, "PlayerSurfacePlugin")
                .expect("Failed to register PlayerSurfacePlugin on Android");
            #[cfg(target_os = "ios")]
            let handle = api
                .register_ios_plugin(init_plugin_player_surface)
                .expect("Failed to register PlayerSurfacePlugin on iOS");

            app.manage(PlayerSurfacePlugin(handle));
            Ok(())
        })
        .build()
}
