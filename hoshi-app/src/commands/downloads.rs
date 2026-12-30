use std::sync::Arc;
use hoshi_core::AppState;
use hoshi_core::downloads::DownloadService;
use hoshi_core::downloads::types::{
    DownloadItem, DownloadQueueState, EnqueueResult, EpisodeToSave, FinishedDownloads, SavedTitle, TorrentToSave,
};
use hoshi_core::error::CoreError;
use tauri::State;
use crate::{require_auth, TauriSession};

#[tauri::command(rename_all = "snake_case")]
pub async fn enqueue_downloads(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    cid: String,
    ext_name: String,
    item_ids: Vec<String>,
) -> Result<EnqueueResult, CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::enqueue(state.inner(), user_id, &cid, &ext_name, &item_ids).await
}

/// `episodes` come from `list_torrent_episodes`.
#[tauri::command]
pub async fn enqueue_episode_downloads(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    cid: String,
    torrent: TorrentToSave,
    episodes: Vec<EpisodeToSave>,
) -> Result<EnqueueResult, CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::enqueue_episodes(state.inner(), user_id, &cid, &torrent, episodes).await
}

/// The episode that torrent session is playing.
#[tauri::command(rename_all = "snake_case")]
pub async fn enqueue_watched_episode(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    cid: String,
    ext_name: String,
    session_id: String,
    number: u32,
    title: String,
) -> Result<EnqueueResult, CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::enqueue_watched(state.inner(), user_id, &cid, &ext_name, &session_id, number, title).await
}

#[tauri::command]
pub async fn get_download_queue(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
) -> Result<DownloadQueueState, CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::queue(state.inner(), user_id).await
}

#[tauri::command]
pub async fn get_saved_titles(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
) -> Result<Vec<SavedTitle>, CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::saved(state.inner(), user_id).await
}

#[tauri::command]
pub async fn get_finished_downloads(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
) -> Result<FinishedDownloads, CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::finished(state.inner(), user_id).await
}

#[tauri::command]
pub async fn get_title_downloads(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    cid: String,
) -> Result<Vec<DownloadItem>, CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::items(state.inner(), user_id, &cid).await
}

/// `ids: None` = everything of this profile. Same for resume and retry.
#[tauri::command]
pub async fn pause_downloads(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    ids: Option<Vec<i64>>,
) -> Result<(), CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::pause(state.inner(), user_id, ids.as_deref()).await
}

#[tauri::command]
pub async fn resume_downloads(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    ids: Option<Vec<i64>>,
) -> Result<(), CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::resume(state.inner(), user_id, ids.as_deref()).await
}

#[tauri::command]
pub async fn retry_downloads(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    ids: Option<Vec<i64>>,
) -> Result<(), CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::retry(state.inner(), user_id, ids.as_deref()).await
}

/// Cancels what is queued and deletes what is saved.
#[tauri::command]
pub async fn remove_downloads(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    ids: Vec<i64>,
) -> Result<(), CoreError> {
    let user_id = require_auth(&session).await?;
    DownloadService::remove(state.inner(), user_id, &ids).await
}
