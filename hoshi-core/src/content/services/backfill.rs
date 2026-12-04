use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use chrono::Utc;
use tracing::{debug, info, warn};

use crate::config::repository::ConfigRepository;
use crate::content::models::{ContentType, FullContent, Metadata, Status};
use crate::content::repositories::content::ContentRepository;
use crate::content::services::enrichment::EnrichmentService;
use crate::content::services::import::ImportService;
use crate::content::services::mapping::MappingService;
use crate::content::services::resolver::ContentResolverService;
use crate::error::{CoreError, CoreResult};
use crate::state::AppState;
use crate::tracker::repository::TrackerRepository;
use crate::tracker::types::TrackerMapping;

const ACTIVE_REFRESH_SECS: i64 = 24 * 60 * 60;
const FINISHED_REFRESH_SECS: i64 = 30 * 24 * 60 * 60;

/// Fills in what an entry is missing after it's opened: the preferred provider's metadata and cross-tracker ids.
pub struct BackfillService;

impl BackfillService {
    /// Older configs saved MAL as "myanimelist".
    fn preferred_provider(configured: &str) -> String {
        match configured {
            "myanimelist" => "mal".to_string(),
            other => other.to_string(),
        }
    }

    pub async fn from_preferred_mapping(state: Arc<AppState>, cid: String) {
        let Ok(config) = ConfigRepository::get_active_user_config(&state.pool).await else { return };
        let preferred = Self::preferred_provider(&config.content.preferred_metadata_provider);

        let Ok(mappings) = TrackerRepository::get_mappings_by_cid(&state.pool, &cid).await else { return };

        if let Some(mapping) = mappings.iter().find(|m| m.tracker_name == preferred) {
            let _ = Self::preferred_metadata_by_cid(
                &state, &cid, &preferred, &preferred, &mapping.tracker_id,
            ).await;
        }
    }

    pub(crate) async fn after_tracker_link(state: Arc<AppState>, cid: String, tracker: String, tracker_id: String) {
        let Ok(full) = ContentResolverService::load_full_content(&state, &cid).await else { return };
        let _ = Self::preferred_metadata(&state, &cid, &full, &tracker, &tracker_id).await;
    }

    async fn resolve_preferred_tracker_id(
        state: &Arc<AppState>,
        cid: &str,
        preferred: &str,
        current_tracker: &str,
        current_tracker_id: &str,
    ) -> CoreResult<Option<String>> {
        if preferred == current_tracker {
            return Ok(Some(current_tracker_id.to_string()));
        }
        TrackerRepository::find_tracker_id_by_cid(&state.pool, cid, preferred).await
    }

    async fn fetch_and_store_preferred_metadata(
        state: &Arc<AppState>,
        cid: &str,
        preferred: &str,
        tracker_id: &str,
    ) -> CoreResult<()> {
        let media = match ContentResolverService::fetch_tracker_media(state, preferred, tracker_id).await {
            Ok(m) => m,
            Err(e) => {
                warn!(error = ?e, "Failed to fetch preferred provider metadata, skipping backfill");
                return Ok(());
            }
        };

        let provider = state.tracker_registry.get(preferred)
            .ok_or_else(|| CoreError::NotFound(format!("error.tracker.not_registered: {preferred}")))?;

        let meta = provider.to_core_metadata(cid, &media);
        ContentRepository::upsert_metadata(&state.pool, &meta).await?;
        ImportService::sync_relations(&state.pool, cid, preferred, &media, true).await;
        Ok(())
    }

    /// Airing/upcoming entries change often (status, episode count, new sequels); finished ones rarely.
    fn is_metadata_stale(meta: &Metadata, now: i64) -> bool {
        let age = now - meta.updated_at;
        match meta.status {
            Some(Status::Ongoing | Status::Planned | Status::Hiatus) | None => age > ACTIVE_REFRESH_SECS,
            Some(Status::Completed | Status::Cancelled) => age > FINISHED_REFRESH_SECS,
        }
    }

    async fn ensure_preferred_metadata(
        state: &Arc<AppState>,
        cid: &str,
        metadata: &[Metadata],
        preferred: &str,
        current_tracker: &str,
        current_tracker_id: &str,
    ) -> CoreResult<()> {
        match metadata.iter().find(|m| m.source_name == preferred) {
            Some(m) if !m.characters.is_empty() && !Self::is_metadata_stale(m, Utc::now().timestamp()) => return Ok(()),
            Some(m) if !m.characters.is_empty() => debug!(cid = %cid, status = ?m.status, "Preferred metadata stale, refreshing"),
            Some(_) => {} // present but missing characters: refresh
            None => info!(cid = %cid, preferred = %preferred, "Missing preferred provider metadata, backfilling"),
        }

        let Some(tid) = Self::resolve_preferred_tracker_id(
            state, cid, preferred, current_tracker, current_tracker_id,
        ).await? else {
            warn!(cid = %cid, preferred = %preferred, "No tracker mapping for preferred provider, skipping backfill");
            return Ok(());
        };

        Self::fetch_and_store_preferred_metadata(state, cid, preferred, &tid).await
    }

    pub(crate) async fn preferred_metadata(
        state: &Arc<AppState>,
        cid: &str,
        full: &FullContent,
        current_tracker: &str,
        current_tracker_id: &str,
    ) -> CoreResult<()> {
        let config = ConfigRepository::get_active_user_config(&state.pool).await?;
        let preferred = Self::preferred_provider(&config.content.preferred_metadata_provider);
        Self::ensure_preferred_metadata(state, cid, &full.metadata, &preferred, current_tracker, current_tracker_id).await
    }

    async fn preferred_metadata_by_cid(
        state: &Arc<AppState>,
        cid: &str,
        preferred: &str,
        current_tracker: &str,
        current_tracker_id: &str,
    ) -> CoreResult<()> {
        let metadata = ContentRepository::get_all_metadata(&state.pool, cid).await?;
        Self::ensure_preferred_metadata(state, cid, &metadata, preferred, current_tracker, current_tracker_id).await
    }

    pub(crate) async fn cross_ids(
        state: &Arc<AppState>,
        cid: &str,
        full: &FullContent,
        tracker: &str,
        tracker_id: &str,
    ) -> CoreResult<CrossIdBackfill> {
        let known_trackers: HashSet<&str> = full.tracker_mappings
            .iter()
            .map(|m| m.tracker_name.as_str())
            .collect();

        let expected = match full.content.content_type {
            ContentType::Anime => &["anilist", "mal", "kitsu", "simkl"][..],
            ContentType::Manga | ContentType::Novel => &["anilist", "mal"][..],
        };

        let missing: Vec<&str> = expected.iter()
            .copied()
            .filter(|t| !known_trackers.contains(t))
            .collect();

        if missing.is_empty() {
            return Ok(CrossIdBackfill::Unchanged);
        }

        info!(cid = %cid, missing = ?missing, "Backfilling missing cross-ID mappings");

        let cross_ids: HashMap<String, String> = match full.content.content_type {
            ContentType::Anime => {
                let raw = EnrichmentService::resolve_anime_cross_ids(state, tracker, tracker_id, None).await?;
                EnrichmentService::normalize_prefixed_ids(raw, "anime")
            }
            ContentType::Manga | ContentType::Novel => {
                let raw = EnrichmentService::resolve_manga_cross_ids(state, tracker, tracker_id, None).await?;
                EnrichmentService::normalize_prefixed_ids(raw, "manga")
            }
        };

        if cross_ids.is_empty() {
            warn!(cid = %cid, "No cross IDs returned during lazy backfill");
            return Ok(CrossIdBackfill::Unchanged);
        }

        // ID databases sometimes file an ID under the wrong season: if this row contradicts
        // what the entry already has, it describes another entry.
        let contradicts = full.tracker_mappings.iter().any(|m| {
            matches!(m.tracker_name.as_str(), "anilist" | "mal")
                && cross_ids.get(&m.tracker_name).is_some_and(|id| id != &m.tracker_id)
        });
        if contradicts {
            warn!(cid = %cid, tracker = %tracker, id = %tracker_id, ?cross_ids, "Cross IDs contradict known mappings, skipping backfill");
            return Ok(CrossIdBackfill::Unchanged);
        }

        // Another entry already owns one of these IDs: this one is a duplicate of it
        // (e.g. opened from a tracker the ID databases didn't know yet), so fold it in.
        // Not simkl: it sometimes files several seasons under one ID.
        for t_name in missing.iter().copied().filter(|t| matches!(*t, "anilist" | "mal" | "kitsu")) {
            let Some(t_id) = cross_ids.get(t_name) else { continue };
            let Some(other) = TrackerRepository::find_cid_by_tracker_of_kind(
                &state.pool, t_name, t_id, &full.content.content_type,
            ).await? else { continue };
            if other == cid { continue; }

            info!(cid = %cid, into = %other, via = %t_name, "Duplicate content found by cross-ID, merging");
            ContentRepository::merge(&state.pool, &other, cid).await?;
            // merge skips trackers the survivor already has, but this ID must keep resolving.
            let opened = (tracker.to_string(), tracker_id.to_string());
            for (t_name, t_id) in cross_ids.iter().chain(std::iter::once((&opened.0, &opened.1))) {
                let _ = MappingService::add_tracker_mapping(&state.pool, TrackerMapping {
                    cid: other.clone(),
                    tracker_name: t_name.clone(),
                    tracker_id: t_id.clone(),
                    tracker_url: None,
                    created_at: 0,
                    updated_at: 0,
                }).await;
            }
            return Ok(CrossIdBackfill::MergedInto(other));
        }

        let now = Utc::now().timestamp();
        let mut saved_any = false;

        for (t_name, t_id) in &cross_ids {
            if known_trackers.contains(t_name.as_str()) {
                continue;
            }
            let mapping = TrackerMapping {
                cid: cid.to_string(),
                tracker_name: t_name.clone(),
                tracker_id: t_id.clone(),
                tracker_url: None,
                created_at: now,
                updated_at: now,
            };
            match MappingService::add_tracker_mapping(&state.pool, mapping).await {
                Ok(_) => {
                    saved_any = true;
                    debug!(cid = %cid, tracker = %t_name, id = %t_id, "Lazy cross-ID mapping saved");
                }
                Err(e) => warn!(cid = %cid, tracker = %t_name, error = ?e, "Failed to save cross-ID mapping during backfill"),
            }
        }

        Ok(if saved_any { CrossIdBackfill::Added } else { CrossIdBackfill::Unchanged })
    }
}

pub(crate) enum CrossIdBackfill {
    Unchanged,
    Added,
    MergedInto(String),
}