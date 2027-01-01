use hoshi_core::{
    error::CoreError,
    state::AppState,
};
use crate::{require_auth, TauriSession};
use std::sync::Arc;
use tauri::State;
use hoshi_core::content::models::{ContentType, ExtensionSource, FullContent, Metadata};
use hoshi_core::content::relations::RelationTreeService;
use hoshi_core::content::services::content::ContentService;
use hoshi_core::content::services::extensions::ExtensionService;
use hoshi_core::content::services::discover::DiscoverService;
use hoshi_core::content::services::mapping::MappingService;
use hoshi_core::content::services::search::SearchService;
use hoshi_core::content::types::{ContentListResponse, RelationGraph, SearchParams, SearchResult, UpdateExtensionMappingRequest, UpdateTrackerMappingRequest};
use hoshi_core::extensions::types::{ContentItems, ExtensionSearchResult, PlayContentResult};
use hoshi_core::tracker::provider::TagInfo;
use hoshi_core::tracker::types::TrackerMapping;

#[tauri::command(rename_all = "snake_case")]
pub async fn get_content(
    state: State<'_, Arc<AppState>>,
    source: String,
    source_id: String,
) -> Result<FullContent, CoreError> {
    ContentService::get_content(state.inner(), &source, &source_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn merge_content(
    state: State<'_, Arc<AppState>>,
    survivor_cid: String,
    loser_cid: String,
) -> Result<FullContent, CoreError> {
    ContentService::merge_content(state.inner(), &survivor_cid, &loser_cid).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn search_local_content(
    state: State<'_, Arc<AppState>>,
    query: String,
    content_type: String,
) -> Result<Vec<SearchResult>, CoreError> {
    let content_type = match content_type.as_str() {
        "anime" => ContentType::Anime,
        "manga" => ContentType::Manga,
        "novel" => ContentType::Novel,
        _ => return Err(CoreError::BadRequest("error.content.invalid_content_type".into())),
    };
    SearchService::search_local(state.inner(), &query, &content_type).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_content_by_cid(
    state: State<'_, Arc<AppState>>,
    cid: String,
) -> Result<FullContent, CoreError> {
    ContentService::get_content_by_cid(state.inner(), &cid).await
}


#[tauri::command(rename_all = "snake_case")]
pub async fn update_content(
    state: State<'_, Arc<AppState>>,
    cid: String,
    meta: Metadata,
) -> Result<FullContent, CoreError> {
    ContentService::update_content(state.inner(), &cid, meta).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn search(
    state: State<'_, Arc<AppState>>,
    session_state: State<'_, TauriSession>,
    query: SearchParams,
) -> Result<ContentListResponse, CoreError> {
    let user_id = require_auth(&session_state).await?;
    let limit  = query.limit.unwrap_or(20);
    let offset = query.offset.unwrap_or(0);
    let results = SearchService::search(state.inner(), query, user_id).await?;
    let total = results.len();
    Ok(ContentListResponse {
        data: results,
        total,
        limit,
        offset,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_tracker_tags(
    state: State<'_, Arc<AppState>>,
    tracker: String,
) -> Result<Vec<TagInfo>, CoreError> {
    SearchService::list_tags(state.inner(), &tracker).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_content_items(
    state: State<'_, Arc<AppState>>,
    cid: String,
    ext_name: String,
    saved_fallback: Option<bool>,
) -> Result<ContentItems, CoreError> {
    if saved_fallback.unwrap_or(false) {
        ExtensionService::get_content_items(state.inner(), &cid, &ext_name).await
    } else {
        ExtensionService::fetch_content_items(state.inner(), &cid, &ext_name).await
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn play_content_by_number(
    state: State<'_, Arc<AppState>>,
    cid: String,
    ext_name: String,
    number: f64,
    item_id: Option<String>,
    server: Option<String>,
    category: Option<String>,
    refresh: Option<bool>,
) -> Result<PlayContentResult, CoreError> {
    if refresh.unwrap_or(false) {
        ExtensionService::invalidate_streams(&state.pool, &ext_name).await;
        ExtensionService::invalidate_chapter(state.inner(), &cid, &ext_name, number, item_id.as_deref()).await;
    }
    let res = ExtensionService::play_content(state.inner(), &cid, &ext_name, number, item_id, server, category).await?;

    Ok(res)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn add_tracker_mapping(
    state: State<'_, Arc<AppState>>,
    cid: String,
    mapping: TrackerMapping,
) -> Result<(), CoreError> {
    MappingService::set_tracker_mapping(state.inner(), &cid, &mapping.tracker_name, &mapping.tracker_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn add_extension_source(
    state: State<'_, Arc<AppState>>,
    cid: String,
    mut source: ExtensionSource,
) -> Result<i64, CoreError> {
    source.cid = cid;
    MappingService::add_extension_mapping(state.inner(), source).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn update_extension_mapping(
    state: State<'_, Arc<AppState>>,
    cid: String,
    req: UpdateExtensionMappingRequest,
) -> Result<FullContent, CoreError> {
    MappingService::update_extension_mapping(state.inner(), &cid, &req.extension_name, &req.extension_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_extension_mapping(
    state: State<'_, Arc<AppState>>,
    cid: String,
    extension_name: String,
) -> Result<FullContent, CoreError> {
    MappingService::delete_extension_mapping(state.inner(), &cid, &extension_name).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn update_tracker_mapping(
    state: State<'_, Arc<AppState>>,
    cid: String,
    req: UpdateTrackerMappingRequest,
) -> Result<(), CoreError> {
    MappingService::set_tracker_mapping(state.inner(), &cid, &req.tracker_name, &req.tracker_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_tracker_mapping(
    state: State<'_, Arc<AppState>>,
    cid: String,
    tracker_name: String,
) -> Result<(), CoreError> {
    MappingService::delete_tracker_mapping(state.inner(), &cid, &tracker_name).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn search_extension(
    state: State<'_, Arc<AppState>>,
    ext_name: String,
    params: SearchParams,
) -> Result<Vec<ExtensionSearchResult>, CoreError> {
    SearchService::search_extension(state.inner(), &ext_name, params.query, params.extension_filters, params.page).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_trending(
    state: State<'_, Arc<AppState>>,
    session_state: State<'_, TauriSession>,
    media_type: String,
    tracker: Option<String>,
) -> Result<Vec<FullContent>, CoreError> {
    let content_type = match media_type.as_str() {
        "anime" => ContentType::Anime,
        "manga" => ContentType::Manga,
        "novel" => ContentType::Novel,
        _ => return Err(CoreError::BadRequest("error.content.invalid_media_type".into())),
    };
    let user_id = require_auth(&session_state).await?;
    DiscoverService::trending(state.inner(), user_id, content_type, tracker.as_deref().unwrap_or("anilist")).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_relation_tree(
    state: State<'_, Arc<AppState>>,
    cid: String,
) -> Result<RelationGraph, CoreError> {
    RelationTreeService::get_relation_tree(state.inner(), &cid).await
}
