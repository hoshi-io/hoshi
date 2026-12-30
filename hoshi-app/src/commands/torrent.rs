use std::sync::Arc;
use serde_json::{json, Value};
use tauri::State;
use hoshi_core::AppState;
use hoshi_core::error::CoreError;
use hoshi_core::extensions::types::TorrentSearchResult;
use hoshi_core::torrent::TorrentService;
use hoshi_core::torrent::repository::TorrentRepository;
use hoshi_core::torrent::types::{TorrentChoice, TorrentEpisodes, TorrentLiveStats, TorrentStreamInfo};
use tracing::warn;
use crate::{require_auth, TauriSession};

#[tauri::command]
pub async fn search_torrents(
    state: State<'_, Arc<AppState>>,
    id: String,
    query: String,
    filters: Value,
    page: u32,
    cid: Option<String>,
    episode: Option<u32>,
) -> Result<Value, CoreError> {
    let manager = &state.extension_manager;
    let filters = match (cid, episode) {
        (Some(cid), Some(ep)) => TorrentService::with_content_ids(state.inner(), &cid, ep, filters).await,
        _ => filters,
    };
    let results: Vec<TorrentSearchResult> = manager.search_torrents(&id, &query, filters, page).await?;
    Ok(json!({ "results": results }))
}

#[tauri::command]
pub async fn get_magnet(
    state: State<'_, Arc<AppState>>,
    id: String,
    content_id: String,
) -> Result<Value, CoreError> {
    let manager = &state.extension_manager;
    let magnet = manager.get_magnet(&id, &content_id).await?;
    Ok(json!({ "magnet": magnet }))
}

#[tauri::command]
pub async fn auto_select_torrent(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    id: String,
    cid: String,
    episode: u32,
    filters: Value,
    page: u32,
) -> Result<Value, CoreError> {
    let user_id = require_auth(&session).await?;
    let manager = &state.extension_manager;
    let picked = TorrentService::auto_select_torrent(
        state.inner(), manager, user_id, &id, &cid, episode, filters, page,
    ).await?;
    Ok(json!({ "torrent": picked }))
}

#[tauri::command]
pub async fn start_torrent_stream(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    id: String,
    content_id: String,
    magnet: Option<String>,
    cid: Option<String>,
    episode: Option<u32>,
    pack_only: Option<bool>,
    title: Option<String>,
) -> Result<TorrentStreamInfo, CoreError> {
    let user_id = require_auth(&session).await?;
    TorrentService::sync_config(state.inner(), user_id).await?;

    let magnet = TorrentService::magnet(state.inner(), &id, &content_id, magnet).await?;

    let target = match (&cid, episode) {
        (Some(cid), Some(ep)) => TorrentService::build_target(state.inner(), cid, ep).await?,
        _ => None,
    };

    let added = state
        .inner()
        .torrent
        .add_magnet(&magnet, target.as_ref(), pack_only.unwrap_or(false))
        .await?;

    // Remember what played this episode, so coming back doesn't search again.
    if let (Some(cid), Some(ep)) = (&cid, episode) {
        let title = title.as_deref().unwrap_or(&content_id);
        if let Err(e) = TorrentRepository::save(
            &state.pool, user_id, cid, &id, ep, &content_id, title, &magnet, added.is_pack,
        ).await {
            warn!(error = ?e, "failed to save torrent choice");
        }
    }

    Ok(TorrentStreamInfo {
        url: format!("torrent://{}", added.session_id),
        session_id: added.session_id,
        total_size: added.total_size,
    })
}

/// What can be saved from a torrent. Nothing is downloaded.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_torrent_episodes(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    ext_name: String,
    content_id: String,
    magnet: Option<String>,
    cid: String,
    episode: Option<u32>,
) -> Result<TorrentEpisodes, CoreError> {
    let user_id = require_auth(&session).await?;
    TorrentService::sync_config(state.inner(), user_id).await?;
    TorrentService::list_episodes(state.inner(), &ext_name, &content_id, magnet, &cid, episode).await
}

/// The torrent saved for this episode, or the latest pack used for the show on this source.
#[tauri::command]
pub async fn get_torrent_choice(
    state: State<'_, Arc<AppState>>,
    session: State<'_, TauriSession>,
    id: String,
    cid: String,
    episode: u32,
) -> Result<Option<TorrentChoice>, CoreError> {
    let user_id = require_auth(&session).await?;
    TorrentRepository::find(&state.pool, user_id, &cid, &id, episode).await
}

#[tauri::command]
pub async fn prefetch_torrent_episode(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    cid: String,
    episode: u32,
) -> Result<Value, CoreError> {
    let Some(target) = TorrentService::build_target(state.inner(), &cid, episode).await? else {
        return Ok(json!({ "inTorrent": false }));
    };
    let in_torrent = state.inner().torrent.prefetch_episode(&session_id, &target)?;
    Ok(json!({ "inTorrent": in_torrent }))
}

#[tauri::command]
pub async fn stop_torrent_stream(
    state: State<'_, Arc<AppState>>,
    session_id: String,
) -> Result<Value, CoreError> {
    state.inner().torrent.remove_session(&session_id).await?;
    Ok(json!({ "ok": true, "sessionId": session_id }))
}

#[tauri::command]
pub async fn get_torrent_stats(
    state: State<'_, Arc<AppState>>,
    session_id: String,
) -> Result<Option<TorrentLiveStats>, CoreError> {
    Ok(state.inner().torrent.stats(&session_id))
}
