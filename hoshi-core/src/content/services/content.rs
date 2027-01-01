use std::sync::Arc;
use tracing::{instrument, warn};
use crate::content::models::{FullContent, Metadata};
use crate::content::repositories::content::ContentRepository;
use crate::content::services::chinese_title::ChineseTitleService;
use crate::content::services::backfill::BackfillService;
use crate::content::services::resolver::ContentResolverService;
use crate::error::{CoreError, CoreResult};
use crate::state::AppState;

pub struct ContentService;

impl ContentService {
    #[instrument(skip(state))]
    pub async fn get_content(
        state: &Arc<AppState>,
        source: &str,
        source_id: &str,
    ) -> CoreResult<FullContent> {
        let full = ContentResolverService::resolve_source(state, source, source_id).await?;
        Ok(Self::opened(state, full).await)
    }

    /// Returns what's saved right away. Anything missing or old is looked up afterwards, and
    /// `BackfillService::subscribe` tells when to load it again.
    pub async fn get_content_by_cid(state: &Arc<AppState>, cid: &str) -> CoreResult<FullContent> {
        let full = ContentResolverService::load_full_content(state, cid).await?;
        Ok(Self::opened(state, full).await)
    }

    async fn opened(state: &Arc<AppState>, mut full: FullContent) -> FullContent {
        BackfillService::spawn(state, &full.content.cid);
        if let Some(mapping) = full.tracker_mappings.iter().find(|m| m.tracker_name == "anilist") {
            if ChineseTitleService::enabled(&state.pool).await {
                for meta in &mut full.metadata {
                    ChineseTitleService::inject(&mapping.tracker_id, &mut meta.title_i18n);
                }
            }
        }
        full
    }

    #[instrument(skip(state, meta))]
    pub async fn update_content(
        state: &Arc<AppState>,
        cid: &str,
        meta: Metadata,
    ) -> CoreResult<FullContent> {
        ContentRepository::upsert_metadata(&state.pool, &meta).await?;

        ContentRepository::get_full_content(&state.pool, cid).await?
            .ok_or_else(|| {
                warn!(cid = %cid, "Content not found after metadata update");
                CoreError::NotFound("error.content.not_found".into())
            })
    }

    pub async fn merge_content(
        state: &AppState,
        survivor_cid: &str,
        loser_cid: &str,
    ) -> CoreResult<FullContent> {
        ContentRepository::merge(&state.pool, survivor_cid, loser_cid).await?;
        BackfillService::recheck(state, survivor_cid).await;

        ContentRepository::get_full_content(&state.pool, survivor_cid)
            .await?
            .ok_or_else(|| CoreError::NotFound("error.content.not_found".into()))
    }
}