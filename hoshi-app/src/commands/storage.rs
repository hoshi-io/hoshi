use std::sync::Arc;
use hoshi_core::AppState;
use hoshi_core::error::CoreError;
use hoshi_core::storage::StorageService;
use hoshi_core::storage::types::{CacheClearResult, CacheDeleteResult, CacheEntry, StorageStats};
use serde_json::{json, Value};
use tauri::State;
use crate::{require_auth, TauriSession};

#[tauri::command]
pub async fn get_storage_stats(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
) -> Result<StorageStats, CoreError> {
    let user_id = require_auth(&session).await.ok();
    StorageService::stats(state.inner(), user_id).await
}

#[tauri::command]
pub async fn list_storage_cache(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
) -> Result<Vec<CacheEntry>, CoreError> {
    let user_id = require_auth(&session).await.ok();
    StorageService::list_cache(state.inner(), user_id).await
}

#[tauri::command]
pub async fn delete_storage_cache_entry(
    state: State<'_, Arc<AppState>>,
    key: String,
) -> Result<CacheDeleteResult, CoreError> {
    StorageService::delete_cache_entry(state.inner(), &key).await
}

#[tauri::command]
pub async fn clear_storage_cache(state: State<'_, Arc<AppState>>) -> Result<CacheClearResult, CoreError> {
    StorageService::clear_cache(state.inner()).await
}

#[tauri::command]
pub async fn get_storage_cache_dir(state: State<'_, Arc<AppState>>) -> Result<Value, CoreError> {
    let path = StorageService::cache_dir(state.inner()).to_string_lossy().into_owned();
    Ok(json!({ "path": path }))
}
