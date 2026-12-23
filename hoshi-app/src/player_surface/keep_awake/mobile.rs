use tauri::{AppHandle, Manager};

use crate::player_surface::plugin::PlayerSurfacePlugin;

#[derive(serde::Serialize)]
struct KeepAwakeArgs {
    on: bool,
}

pub struct Blocker(AppHandle);

impl Blocker {
    pub fn new(app: AppHandle) -> Self {
        Self(app)
    }

    pub async fn set(&mut self, on: bool) -> Result<(), String> {
        self.0
            .state::<PlayerSurfacePlugin>()
            .0
            .run_mobile_plugin_async::<serde_json::Value>("setKeepAwake", KeepAwakeArgs { on })
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
