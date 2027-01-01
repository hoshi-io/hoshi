use std::sync::{Arc, LazyLock, OnceLock};
use std::time::{Duration, Instant};

use dashmap::DashMap;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::{broadcast, Mutex};
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

use crate::config::repository::ConfigRepository;
use crate::content::models::{ContentType, FullContent, Status};
use crate::content::repositories::content::ContentRepository;
use crate::content::services::chinese_title::ChineseTitleService;
use crate::content::services::content_units::SimklUnitsService;
use crate::content::services::enrichment::EnrichmentService;
use crate::content::services::import::ImportService;
use crate::content::services::lookups::Lookups;
use crate::content::services::resolver::ContentResolverService;
use crate::error::{CoreError, CoreResult};
use crate::state::AppState;
use crate::tracker::provider::TrackerMedia;

/// Opening the same title again this soon doesn't check it again.
const RECHECK_AFTER: Duration = Duration::from_secs(60);

/// When each opened entry was last checked. Locked while it's being checked.
static CHECKED: LazyLock<DashMap<String, Arc<Mutex<Option<Instant>>>>> = LazyLock::new(DashMap::new);

fn updates() -> &'static broadcast::Sender<ContentUpdate> {
    static C: OnceLock<broadcast::Sender<ContentUpdate>> = OnceLock::new();
    C.get_or_init(|| broadcast::channel(32).0)
}

/// An opened entry got new data: whoever shows it should load it again.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentUpdate {
    pub cid: String,
    /// It turned out to be another entry, which has everything now.
    pub merged_into: Option<String>,
}

/// Fills in what an entry is missing after it's opened: ids on other trackers, the preferred
/// provider's metadata and the episode list. Never keeps the page waiting; it tells when done.
pub struct BackfillService;

impl BackfillService {
    pub fn subscribe() -> broadcast::Receiver<ContentUpdate> {
        updates().subscribe()
    }

    pub fn spawn(state: &Arc<AppState>, cid: &str) -> JoinHandle<()> {
        let (state, cid) = (state.clone(), cid.to_string());
        tokio::spawn(async move {
            let checked = CHECKED.entry(cid.clone()).or_default().clone();
            let mut checked = checked.lock().await;
            if checked.is_some_and(|at| at.elapsed() < RECHECK_AFTER) {
                return;
            }
            if let Err(e) = Self::run(&state, &cid).await {
                warn!(cid = %cid, error = ?e, "Backfill failed");
            }
            *checked = Some(Instant::now());
        })
    }

    /// The entry's links were changed by hand: check everything again next time.
    pub async fn recheck(state: &AppState, cid: &str) {
        CHECKED.remove(cid);
        Lookups::forget(&state.pool, cid).await;
    }

    async fn run(state: &Arc<AppState>, cid: &str) -> CoreResult<()> {
        let mut full = ContentResolverService::load_full_content(state, cid).await?;
        let before = Self::visible(&full);

        let merged = match Self::merge_duplicate(state, &full).await {
            Ok(merged) => merged,
            Err(e) => {
                warn!(cid = %cid, error = ?e, "Cross-ID backfill failed");
                None
            }
        };
        // Also for the ids just saved.
        full = ContentResolverService::load_full_content(state, merged.as_deref().unwrap_or(cid)).await?;

        let (units, details, chinese_titles) = tokio::join!(
            SimklUnitsService::sync_units_if_needed(state, &full),
            Self::refresh_details(state, &full),
            Self::load_chinese_titles(state, &full),
        );
        for error in [units.err(), details.err()].into_iter().flatten() {
            warn!(cid = %full.content.cid, error = ?error, "Couldn't refresh part of an entry");
        }

        let full = ContentResolverService::load_full_content(state, &full.content.cid).await?;
        if merged.is_some() || chinese_titles || Self::visible(&full) != before {
            let _ = updates().send(ContentUpdate { cid: cid.to_string(), merged_into: merged });
        }
        Ok(())
    }

    /// The entry without what changes on every save.
    fn visible(full: &FullContent) -> Value {
        fn strip(v: &mut Value) {
            match v {
                Value::Object(map) => {
                    map.retain(|k, _| !matches!(k.as_str(), "createdAt" | "updatedAt" | "id"));
                    map.values_mut().for_each(strip);
                }
                Value::Array(items) => items.iter_mut().for_each(strip),
                _ => {}
            }
        }
        let mut v = serde_json::to_value(full).unwrap_or_default();
        strip(&mut v);
        v
    }

    /// Older configs saved MAL as "myanimelist".
    pub async fn preferred_provider(state: &AppState) -> CoreResult<String> {
        let config = ConfigRepository::get_active_user_config(&state.pool).await?;
        Ok(match config.content.preferred_metadata_provider.as_str() {
            "myanimelist" => "mal".to_string(),
            other => other.to_string(),
        })
    }

    /// Airing/upcoming entries change often (status, episode count, new sequels); finished ones rarely.
    fn refresh_every(status: Option<&Status>) -> i64 {
        match status {
            Some(Status::Completed | Status::Cancelled) => Lookups::FINISHED,
            _ => Lookups::ACTIVE,
        }
    }

    /// The preferred tracker's full record of the entry. What lists and the home page save is only
    /// part of it, so its age says nothing: what counts is when it was last asked for.
    async fn refresh_details(state: &Arc<AppState>, full: &FullContent) -> CoreResult<()> {
        let preferred = Self::preferred_provider(state).await?;
        // Without it, the one the page shows instead.
        let mapping = full.tracker_mappings.iter().find(|m| m.tracker_name == preferred).or_else(|| {
            let shown = full.metadata.first()?;
            full.tracker_mappings.iter().find(|m| m.tracker_name == shown.source_name)
        });
        let Some(mapping) = mapping else { return Ok(()) };
        let (tracker, tracker_id) = (mapping.tracker_name.as_str(), mapping.tracker_id.as_str());
        if state.tracker_registry.get(tracker).is_none() {
            return Ok(());
        }
        let cid = full.content.cid.as_str();
        let what = Self::details_key(tracker, tracker_id);
        let saved = full.metadata.iter()
            .any(|m| m.source_name == tracker && m.source_id.as_deref() == Some(tracker_id));
        if saved && !Lookups::is_due(&state.pool, &what, cid).await {
            return Ok(());
        }

        debug!(cid = %cid, tracker = %tracker, saved, "Refreshing metadata");
        let media = match ContentResolverService::fetch_tracker_media(state, tracker, tracker_id).await {
            Ok(m) => m,
            Err(e) => {
                Lookups::done(&state.pool, &what, cid, Lookups::AFTER_ERROR).await;
                return Err(e);
            }
        };
        Self::store_details(state, cid, tracker, tracker_id, &media).await
    }

    /// Saves a tracker's full record of an entry.
    pub(crate) async fn store_details(
        state: &AppState,
        cid: &str,
        tracker: &str,
        tracker_id: &str,
        media: &TrackerMedia,
    ) -> CoreResult<()> {
        let provider = state.tracker_registry.get(tracker)
            .ok_or_else(|| CoreError::NotFound(format!("error.tracker.not_registered: {tracker}")))?;
        let meta = provider.to_core_metadata(cid, media);
        ContentRepository::upsert_metadata(&state.pool, &meta).await?;
        if Self::preferred_provider(state).await? == tracker {
            ImportService::sync_relations(&state.pool, cid, tracker, media, true).await;
        }
        Lookups::done(&state.pool, &Self::details_key(tracker, tracker_id), cid, Self::refresh_every(meta.status.as_ref())).await;
        Ok(())
    }

    fn details_key(tracker: &str, tracker_id: &str) -> String {
        format!("details:{tracker}:{tracker_id}")
    }

    /// Whether they arrived just now, so the titles shown have to change.
    async fn load_chinese_titles(state: &AppState, full: &FullContent) -> bool {
        let on_anilist = full.tracker_mappings.iter().any(|m| m.tracker_name == "anilist");
        if !on_anilist || ChineseTitleService::is_loaded() || !ChineseTitleService::enabled(&state.pool).await {
            return false;
        }
        ChineseTitleService::ensure_loaded().await;
        ChineseTitleService::is_loaded()
    }

    /// Adds the ids the entry is missing. If they show it's a copy of another entry, it's merged
    /// into that one, whose cid is returned.
    async fn merge_duplicate(state: &Arc<AppState>, full: &FullContent) -> CoreResult<Option<String>> {
        let pool = &state.pool;
        let content = &full.content;
        if full.tracker_mappings.is_empty() {
            return ContentResolverService::retry_match(state, full).await;
        }

        let expected = match content.content_type {
            ContentType::Anime => &["anilist", "mal", "kitsu", "simkl"][..],
            ContentType::Manga | ContentType::Novel => &["anilist", "mal"][..],
        };
        let known = |tracker: &str| full.tracker_mappings.iter().any(|m| m.tracker_name == tracker);
        if expected.iter().all(|t| known(t)) || !Lookups::is_due(pool, "ids", &content.cid).await {
            return Ok(None);
        }

        let found = match EnrichmentService::find_ids(state, &content.content_type, &full.tracker_mappings).await {
            Ok(ids) => ids,
            Err(e) => {
                Lookups::done(pool, "ids", &content.cid, Lookups::AFTER_ERROR).await;
                return Err(e);
            }
        };
        // A new title can take a while to get into the ID databases.
        let status = full.metadata.iter().find_map(|m| m.status.as_ref());
        Lookups::done(pool, "ids", &content.cid, Self::refresh_every(status)).await;

        // ID databases sometimes file an ID under the wrong season: if this row contradicts
        // what the entry already has, it describes another entry.
        let contradicts = full.tracker_mappings.iter().any(|m| {
            matches!(m.tracker_name.as_str(), "anilist" | "mal")
                && found.get(&m.tracker_name).is_some_and(|id| id != &m.tracker_id)
        });
        if found.is_empty() || contradicts {
            debug!(cid = %content.cid, ?found, contradicts, "No cross IDs for this entry");
            return Ok(None);
        }

        let mut ids = found;
        ids.extend(full.tracker_mappings.iter().map(|m| (m.tracker_name.clone(), m.tracker_id.clone())));
        let other = EnrichmentService::find_owners(pool, &ids, &content.content_type).await?
            .into_iter()
            .find(|owner| owner != &content.cid);
        if let Some(other) = other {
            let same_type = ContentRepository::get_content_by_cid(pool, &other).await?
                .is_some_and(|o| o.content_type == content.content_type);
            if same_type {
                info!(cid = %content.cid, into = %other, "Duplicate content found by cross-ID, merging");
                ContentRepository::merge(pool, &other, &content.cid).await?;
                EnrichmentService::save_ids(pool, &other, &ids).await;
                return Ok(Some(other));
            }
        }

        EnrichmentService::save_ids(pool, &content.cid, &ids).await;
        Ok(None)
    }
}
