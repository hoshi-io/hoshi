use std::sync::Arc;
use tracing::{info, instrument, warn};
use crate::content::models::{ContentType, ExtensionSource, FullContent};
use crate::content::repositories::content::ContentRepository;
use crate::content::repositories::extension::ExtensionRepository;
use crate::content::services::backfill::BackfillService;
use crate::content::services::enrichment::EnrichmentService;
use crate::content::services::extensions::ExtensionService;
use crate::content::services::resolver::ContentResolverService;
use crate::core_err;
use crate::error::{CoreError, CoreResult};
use crate::state::AppState;
use crate::tracker::repository::TrackerRepository;

/// Links of an entry to trackers and extensions, changed by the user.
pub struct MappingService;

impl MappingService {
    /// Sets the entry's id on a tracker, in place of the one it had. If a title nobody uses has
    /// that id already (the home page saves every title it shows), it's merged into this one.
    #[instrument(skip(state))]
    pub async fn set_tracker_mapping(
        state: &Arc<AppState>,
        cid: &str,
        tracker: &str,
        tracker_id: &str,
    ) -> CoreResult<()> {
        let pool = &state.pool;
        let full = Self::load(state, cid).await?;
        let cid = full.content.cid.as_str();
        let c_type = &full.content.content_type;
        let id = Self::clean_id(tracker, tracker_id, c_type)?;
        let id_on = |full: &FullContent, t: &str| {
            full.tracker_mappings.iter().find(|m| m.tracker_name == t).map(|m| m.tracker_id.clone())
        };
        if id_on(&full, tracker).as_deref() == Some(id.as_str()) {
            return Ok(());
        }

        // Catches typos before they replace a good id. Saved anyway if the tracker can't be reached.
        let media = match state.tracker_registry.get(tracker) {
            Some(provider) => match provider.get_by_id(&id).await {
                Ok(Some(media)) if (media.content_type == ContentType::Anime) == (*c_type == ContentType::Anime) => Some(media),
                Ok(_) | Err(CoreError::NotFound(_)) => {
                    return Err(CoreError::NotFound("error.content.tracker_media_not_found".into()));
                }
                Err(e) => {
                    warn!(tracker = %tracker, id = %id, error = ?e, "Couldn't check the id, saving it as is");
                    None
                }
            },
            None => None,
        };

        let owner = match TrackerRepository::find_cid_by_tracker(pool, tracker, &id).await? {
            Some(owner) if owner != cid => Some(Self::load(state, &owner).await?),
            _ => None,
        };
        match owner.filter(|owner| id_on(owner, tracker).as_deref() == Some(id.as_str())) {
            Some(owner) => {
                let other_title = ["anilist", "mal", "kitsu"].into_iter().filter(|t| *t != tracker)
                    .any(|t| matches!((id_on(&full, t), id_on(&owner, t)), (Some(a), Some(b)) if a != b));
                if other_title
                    || owner.content.content_type != *c_type
                    || ContentRepository::has_user_data(pool, &owner.content.cid).await?
                {
                    return Err(CoreError::BadRequest("error.content.mapping_taken".into()));
                }
                info!(cid = %cid, from = %owner.content.cid, tracker = %tracker, "Merging the entry that has this id");
                Self::drop_tracker(state, cid, tracker).await?;
                ContentRepository::merge(pool, cid, &owner.content.cid).await?;
            }
            None => {
                Self::drop_tracker(state, cid, tracker).await?;
                TrackerRepository::choose_mapping(pool, cid, tracker, &id).await?;
            }
        }

        BackfillService::recheck(state, cid).await;
        if let Some(media) = media {
            if let Err(e) = BackfillService::store_details(state, cid, tracker, &id, &media).await {
                warn!(cid = %cid, tracker = %tracker, error = ?e, "Failed to save the new id's metadata");
            }
        }
        info!(cid = %cid, tracker = %tracker, "Tracker mapping set");
        Ok(())
    }

    #[instrument(skip(state))]
    pub async fn delete_tracker_mapping(state: &Arc<AppState>, cid: &str, tracker_name: &str) -> CoreResult<()> {
        let cid = ContentRepository::current_cid(&state.pool, cid).await?;
        if !Self::drop_tracker(state, &cid, tracker_name).await? {
            warn!(cid = %cid, tracker = %tracker_name, "Delete failed: Mapping not found");
            return Err(CoreError::NotFound("error.content.mapping_not_found".into()));
        }
        BackfillService::recheck(state, &cid).await;
        info!(cid = %cid, tracker = %tracker_name, "Tracker mapping deleted");
        Ok(())
    }

    /// Removes a wrong id along with what it brought.
    async fn drop_tracker(state: &AppState, cid: &str, tracker: &str) -> CoreResult<bool> {
        let removed = TrackerRepository::remove_mapping(&state.pool, cid, tracker).await?;
        if removed {
            ContentRepository::delete_source_data(&state.pool, cid, tracker).await?;
        }
        Ok(removed)
    }

    fn clean_id(tracker: &str, raw: &str, c_type: &ContentType) -> CoreResult<String> {
        let id = raw.trim();
        let invalid = || core_err!(BadRequest, "error.tracker.invalid_id", raw);
        if id.is_empty() {
            return Err(invalid());
        }
        if !EnrichmentService::PREFIXED_TRACKERS.contains(&tracker) {
            return Ok(id.to_string());
        }
        let number = id.split_once(':').map_or(id, |(_, n)| n);
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        Ok(format!("{}:{number}", EnrichmentService::id_prefix(c_type)))
    }

    async fn load(state: &AppState, cid: &str) -> CoreResult<FullContent> {
        ContentRepository::get_full_content(&state.pool, cid).await?
            .ok_or_else(|| CoreError::NotFound("error.content.not_found".into()))
    }

    #[instrument(skip(state, source))]
    pub async fn add_extension_mapping(state: &Arc<AppState>, mut source: ExtensionSource) -> CoreResult<i64> {
        source.cid = ContentRepository::current_cid(&state.pool, &source.cid).await?;
        let (cid, ext_name, ext_id) = (source.cid.as_str(), source.extension_name.as_str(), source.extension_id.as_str());

        // Made only because this page couldn't be matched to anything: now it is.
        if let Some(owner) = ExtensionRepository::find_cid_by_extension(&state.pool, ext_name, ext_id).await? {
            if owner != cid && ContentResolverService::is_leftover(state, &owner, ext_name, ext_id).await? {
                if let Err(e) = ContentRepository::merge(&state.pool, cid, &owner).await {
                    warn!(cid = %cid, page_entry = %owner, error = ?e, "Couldn't merge the entry made for this page");
                }
            }
        }

        let id = ExtensionRepository::set_source(&state.pool, &source).await?;
        ExtensionService::invalidate_items(&state.pool, cid, ext_name).await;
        ExtensionService::save_extension_metadata(state, cid, ext_name, ext_id).await;
        info!(cid = %cid, ext = %ext_name, "Extension source set");
        Ok(id)
    }

    /// A derived entry (no tracker) must keep at least one extension source,
    /// or nothing could load it again.
    #[instrument(skip(state))]
    pub async fn delete_extension_mapping(state: &Arc<AppState>, cid: &str, ext_name: &str) -> CoreResult<FullContent> {
        let full = Self::load(state, cid).await?;
        let cid = full.content.cid.as_str();
        let others = full.extension_sources.iter().filter(|s| s.extension_name != ext_name).count();
        if full.tracker_mappings.is_empty() && others == 0 {
            return Err(CoreError::BadRequest("error.content.last_source".into()));
        }

        if ExtensionRepository::delete_source(&state.pool, cid, ext_name).await? == 0 {
            return Err(CoreError::NotFound("error.content.mapping_not_found".into()));
        }
        ExtensionService::invalidate_items(&state.pool, cid, ext_name).await;
        info!(cid = %cid, ext = %ext_name, "Extension mapping deleted");
        Self::load(state, cid).await
    }

    #[instrument(skip(state))]
    pub async fn update_extension_mapping(
        state: &Arc<AppState>,
        cid: &str,
        ext_name: &str,
        ext_id: &str,
    ) -> CoreResult<FullContent> {
        let now = chrono::Utc::now().timestamp();
        Self::add_extension_mapping(state, ExtensionSource {
            id: None,
            cid: cid.to_string(),
            extension_name: ext_name.to_string(),
            extension_id: ext_id.to_string(),
            nsfw: state.extension_manager.is_nsfw(ext_name),
            language: None,
            url: None,
            created_at: now,
            updated_at: now,
        }).await?;
        Self::load(state, cid).await
    }
}
