use std::collections::HashMap;
use std::sync::Arc;
use tracing::{debug, error, warn};
use sqlx::SqlitePool;
use crate::content::models::{ContentType, FullContent};
use crate::content::repositories::content::ContentRepository;
use crate::content::services::anime_ids::AnimeIdIndex;
use crate::content::services::import::ImportService;
use crate::content::services::mapping::MappingService;
use crate::core_err;
use crate::error::{CoreError, CoreResult};
use crate::state::AppState;
use crate::tracker::provider::TrackerMedia;
use crate::tracker::repository::TrackerRepository;
use crate::tracker::types::TrackerMapping;

/// Cross-ids that identify a whole *show*, not one season/entry. In the animeApi dump every season
/// of a show carries the same `trakt` value (e.g. Boku no Hero Academia S1..S8 are all 104311, only
/// `trakt_season` differs), so using it to decide "this is the same content as an existing CID"
/// merges S3..S8 into whichever season was opened first.
/// It may still be stored as a mapping; it must never be used to match an existing CID.
/// (`simkl`, `kitsu`, `mal`, `anidb`, ... are per-season and stay valid identity keys.)
/// Shared by every season of a show, so they never identify one entry.
const SHOW_LEVEL_KEYS: &[&str] = &["trakt", "tmdb", "imdb", "tvdb"];

/// Per-entry ids worth taking from a tracker's own response.
const ENTRY_LEVEL_KEYS: &[&str] = &["anilist", "mal", "kitsu", "simkl", "anidb", "shikimori"];

pub struct EnrichmentService;

impl EnrichmentService {
    pub async fn create_enriched_content(
        state: &Arc<AppState>,
        c_type: &ContentType,
        media: &TrackerMedia,
        id: &str,
        tracker: &str,
        provided_cross_ids: Option<&HashMap<String, String>>,
    ) -> CoreResult<FullContent> {
        if let Some(full) = Self::find_existing_cid_via_cross_ids(state, media, tracker, id).await? {
            return Ok(full);
        }

        let (resolved, prefix) = match c_type {
            ContentType::Anime => (
                Self::resolve_anime_cross_ids(state, tracker, id, provided_cross_ids).await,
                "anime",
            ),
            ContentType::Manga | ContentType::Novel => (
                Self::resolve_manga_cross_ids(state, tracker, id, provided_cross_ids).await,
                "manga",
            ),
        };

        // Enrichment failure must not fail the import; backfill-on-open can retry later.
        let cross_ids = match resolved {
            Ok(ids) => Self::prefer_own_ids(Self::normalize_prefixed_ids(ids, prefix), media, tracker, id),
            Err(e) => {
                warn!(error = ?e, tracker = %tracker, id = %id, "Cross-ID resolution failed, importing without mappings");
                HashMap::new()
            }
        };
        let now = chrono::Utc::now().timestamp();

        for (cross_tracker, cross_id) in &cross_ids {
            if SHOW_LEVEL_KEYS.contains(&cross_tracker.as_str()) {
                continue;
            }
            if let Ok(Some(cid)) = TrackerRepository::find_cid_by_tracker_of_kind(&state.pool, cross_tracker, cross_id, c_type).await {
                debug!(cid = %cid, via = %cross_tracker, "Resolved cross-ID matches existing CID, linking instead of importing");
                Self::persist_mappings(&state.pool, &cid, &cross_ids, now).await;
                return Self::link_tracker_and_load(state, &cid, tracker, id).await?
                    .ok_or_else(|| CoreError::NotFound("error.content.not_found".into()));
            }
        }

        let cid = ImportService::import_media(&state.pool, tracker, media).await?;

        if cross_ids.is_empty() {
            warn!(cid = %cid, tracker = %tracker, id = %id, "No cross IDs found, skipping mapping persistence");
        } else {
            debug!(cid = %cid, count = cross_ids.len(), mappings = ?cross_ids, "Persisting mappings");
            Self::persist_mappings(&state.pool, &cid, &cross_ids, now).await;
        }

        ContentRepository::get_full_content(&state.pool, &cid).await?
            .ok_or_else(|| CoreError::NotFound("error.content.not_found".into()))
    }

    async fn link_tracker_and_load(
        state: &Arc<AppState>,
        cid: &str,
        tracker: &str,
        id: &str,
    ) -> CoreResult<Option<FullContent>> {
        let now = chrono::Utc::now().timestamp();
        let mapping = TrackerMapping {
            cid: cid.to_string(),
            tracker_name: tracker.into(),
            tracker_id: id.into(),
            tracker_url: None,
            created_at: now,
            updated_at: now,
        };

        if let Err(e) = MappingService::add_tracker_mapping(&state.pool, mapping).await {
            warn!(error = ?e, cid = %cid, tracker = %tracker, "Failed to persist tracker mapping");
        }

        ContentRepository::get_full_content(&state.pool, cid).await
    }

    async fn find_existing_cid_via_cross_ids(
        state: &Arc<AppState>,
        media: &TrackerMedia,
        tracker: &str,
        id: &str,
    ) -> CoreResult<Option<FullContent>> {
        if let Ok(Some(cid)) = TrackerRepository::find_cid_by_tracker_of_kind(&state.pool, tracker, id, &media.content_type).await {
            debug!(cid = %cid, tracker = %tracker, id = %id, "Found existing CID via direct mapping");
            return Self::link_tracker_and_load(state, &cid, tracker, id).await;
        }

        let media_cross_ids = Self::normalize_prefixed_ids(
            media.cross_ids.clone(), Self::id_prefix(&media.content_type),
        );
        let lookups = media_cross_ids
            .iter()
            .filter(|(cross_tracker, _)| !SHOW_LEVEL_KEYS.contains(&cross_tracker.as_str()))
            .map(|(cross_tracker, cross_id)| {
                let pool = &state.pool;
                async move {
                    let result = TrackerRepository::find_cid_by_tracker_of_kind(pool, cross_tracker, cross_id, &media.content_type).await;
                    (cross_tracker.clone(), result)
                }
            });

        for (cross_tracker, result) in futures::future::join_all(lookups).await {
            if let Ok(Some(cid)) = result {
                debug!(cid = %cid, via = %cross_tracker, "Found existing CID via cross-ID, linking");
                // The tracker's own record names this entry, so its ID beats one an ID database gave it.
                if let Err(e) = TrackerRepository::set_mapping(&state.pool, &cid, tracker, id).await {
                    warn!(error = ?e, cid = %cid, tracker = %tracker, "Failed to persist tracker mapping");
                }
                return ContentRepository::get_full_content(&state.pool, &cid).await;
            }
        }

        Ok(None)
    }

    fn anime_cross_id_endpoint(tracker: &str, id: &str) -> CoreResult<String> {
        let path = match tracker.to_lowercase().as_str() {
            "anilist" => format!("anilist/{id}"),
            "mal" | "myanimelist" => {
                let raw_id = id.split_once(':').map_or(id, |(_, id)| id);
                format!("myanimelist/{raw_id}")
            }
            "kitsu" => {
                let raw_id = id.split_once(':').map_or(id, |(_, id)| id);
                format!("kitsu/{raw_id}")
            }
            "simkl" => format!("simkl/{id}"),
            "trakt" => format!("trakt/show/{id}"),
            "annict" => format!("annict/{id}"),
            "hikka" => format!("hikka/{id}"),
            "notify" => format!("notify/{id}"),
            "shikimori" => format!("shikimori/{id}"),
            _ => return Err(CoreError::Internal("error.enrichment.unsupported_tracker".into())),
        };
        Ok(format!("https://animeapi.my.id/{path}"))
    }

    fn manga_cross_id_endpoint(tracker: &str, id: &str) -> CoreResult<String> {
        let id = id.strip_prefix("manga:").unwrap_or(id);
        let path = match tracker.to_lowercase().as_str() {
            "anilist" => format!("anilist/{id}"),
            "kitsu" => format!("kitsu/{id}"),
            "animeplanet" | "anime-planet" => format!("anime-planet/{id}"),
            "mangaupdates" | "manga-updates" => format!("manga-updates/{id}"),
            "mal" | "myanimelist" | "my-anime-list" | "shikimori" => format!("my-anime-list/{id}"),
            _ => return Err(CoreError::Internal("error.enrichment.unsupported_tracker".into())),
        };
        Ok(format!("https://api.mangabaka.org/v1/source/{path}"))
    }

    async fn fetch_cross_ids_json(state: &Arc<AppState>, url: &str) -> CoreResult<serde_json::Value> {
        let resp = state.http_client.get(url).send().await
            .map_err(|e| core_err!(Network, "error.system.network", e))?
            .error_for_status()
            .map_err(|e| core_err!(Network, "error.system.network", e))?;
        resp.json().await
            .map_err(|e| core_err!(Parse, "error.system.parse", e))
    }

    pub async fn resolve_anime_cross_ids(
        state: &Arc<AppState>,
        tracker: &str,
        id: &str,
        provided: Option<&HashMap<String, String>>,
    ) -> CoreResult<HashMap<String, String>> {
        if let Some(ids) = provided {
            return Ok(ids.clone());
        }

        match AnimeIdIndex::get(state).await {
            Ok(index) => {
                if let Some(ids) = index.lookup(tracker, id) {
                    return Ok(ids);
                }
            }
            Err(e) => warn!(error = ?e, "Anime ID index unavailable, falling back to API"),
        }

        let from_api = match Self::anime_cross_id_endpoint(tracker, id) {
            Ok(url) => Self::fetch_cross_ids_json(state, &url).await
                .map(|data| Self::extract_anime_cross_ids(&data)),
            Err(e) => Err(e),
        };
        match from_api {
            Ok(ids) if !ids.is_empty() => return Ok(ids),
            Ok(_) => {}
            Err(e) => debug!(tracker = %tracker, id = %id, error = ?e, "Cross-ID API has no entry, asking the tracker"),
        }

        // New entries reach the tracker before the ID databases.
        let ids = Self::cross_ids_from_tracker(state, tracker, id).await?;
        if ids.is_empty() {
            return Err(CoreError::NotFound("error.enrichment.no_cross_ids".into()));
        }
        Ok(ids)
    }

    /// ID databases sometimes file an ID under the wrong season. If the tracker's own record
    /// disagrees with them on AniList or MAL, trust the tracker.
    fn prefer_own_ids(
        resolved: HashMap<String, String>,
        media: &TrackerMedia,
        tracker: &str,
        id: &str,
    ) -> HashMap<String, String> {
        let mut own: HashMap<String, String> = Self::normalize_prefixed_ids(
            media.cross_ids.clone(), Self::id_prefix(&media.content_type),
        )
            .into_iter()
            .filter(|(k, v)| ENTRY_LEVEL_KEYS.contains(&k.as_str()) && !v.is_empty())
            .collect();
        let conflict = ["anilist", "mal"].iter().any(|k| {
            matches!((own.get(*k), resolved.get(*k)), (Some(a), Some(b)) if a != b)
        });
        if !conflict {
            return resolved;
        }
        warn!(tracker = %tracker, id = %id, ?resolved, ?own, "ID database disagrees with the tracker, using the tracker's IDs");
        own.insert(tracker.to_string(), id.to_string());
        own
    }

    async fn cross_ids_from_tracker(
        state: &Arc<AppState>,
        tracker: &str,
        id: &str,
    ) -> CoreResult<HashMap<String, String>> {
        let provider = state.tracker_registry.get(tracker)
            .ok_or_else(|| CoreError::NotFound(format!("error.tracker.not_registered: {tracker}")))?;
        let Some(media) = provider.get_by_id(id).await? else { return Ok(HashMap::new()) };

        let mut ids: HashMap<String, String> = media.cross_ids.into_iter()
            .filter(|(k, v)| ENTRY_LEVEL_KEYS.contains(&k.as_str()) && !v.is_empty())
            .collect();
        ids.insert(tracker.to_string(), id.to_string());
        Ok(ids)
    }

    pub async fn resolve_manga_cross_ids(
        state: &Arc<AppState>,
        tracker: &str,
        id: &str,
        provided: Option<&HashMap<String, String>>,
    ) -> CoreResult<HashMap<String, String>> {
        if let Some(ids) = provided {
            return Ok(ids.clone());
        }
        let url = Self::manga_cross_id_endpoint(tracker, id)?;
        let data = Self::fetch_manga_cross_ids_json(state, &url).await?;
        Ok(Self::extract_manga_cross_ids(&data))
    }
    
    async fn manga_throttle() {
        static NEXT: tokio::sync::Mutex<Option<tokio::time::Instant>> =
            tokio::sync::Mutex::const_new(None);
        let mut next = NEXT.lock().await;
        if let Some(t) = *next {
            tokio::time::sleep_until(t).await;
        }
        *next = Some(tokio::time::Instant::now() + std::time::Duration::from_millis(500));
    }

    async fn fetch_manga_cross_ids_json(state: &Arc<AppState>, url: &str) -> CoreResult<serde_json::Value> {
        for attempt in 0..3u64 {
            Self::manga_throttle().await;
            let resp = state.http_client.get(url).send().await
                .map_err(|e| core_err!(Network, "error.system.network", e))?;

            if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                warn!(attempt = attempt, "MangaBaka rate limited, backing off");
                tokio::time::sleep(std::time::Duration::from_secs(10 * (attempt + 1))).await;
                continue;
            }

            return resp
                .error_for_status()
                .map_err(|e| core_err!(Network, "error.system.network", e))?
                .json().await
                .map_err(|e| core_err!(Parse, "error.system.parse", e));
        }
        Err(CoreError::Internal("error.enrichment.rate_limited".into()))
    }

    pub const PREFIXED_TRACKERS: &'static [&'static str] = &["mal", "kitsu"];
    
    pub fn normalize_prefixed_ids(cross_ids: HashMap<String, String>, prefix: &str) -> HashMap<String, String> {
        cross_ids.into_iter()
            .map(|(k, v)| {
                if Self::PREFIXED_TRACKERS.contains(&k.as_str()) && !v.contains(':') {
                    let prefixed = format!("{prefix}:{v}");
                    (k, prefixed)
                } else {
                    (k, v)
                }
            })
            .collect()
    }

    pub fn id_prefix(c_type: &ContentType) -> &'static str {
        match c_type {
            ContentType::Anime => "anime",
            ContentType::Manga | ContentType::Novel => "manga",
        }
    }

    pub fn extract_anime_cross_ids(data: &serde_json::Value) -> HashMap<String, String> {
        let allowed = [
            "anidb",
            "anilist",
            "animeplanet",
            "hikka",
            "kitsu",
            "myanimelist",
            "notify",
            "shikimori",
            "simkl",
            "trakt",
            "annict",
        ];
        let mut out = HashMap::new();

        if let Some(obj) = data.as_object() {
            for (key, value) in obj {
                if !allowed.contains(&key.as_str()) || value.is_null() { continue; }
                let id_str = if let Some(s) = value.as_str() {
                    s.to_string()
                } else if let Some(n) = value.as_i64() {
                    n.to_string()
                } else {
                    continue;
                };
                let normalized = match key.as_str() {
                    "myanimelist" => "mal",
                    other => other,
                };
                out.insert(normalized.to_string(), id_str);
            }
        }
        out
    }

    pub fn extract_manga_cross_ids(data: &serde_json::Value) -> HashMap<String, String> {
        let allowed = [
            "anilist", "anime_planet", "anime_news_network",
            "kitsu", "manga_updates", "my_anime_list", "shikimori",
        ];
        let mut out = HashMap::new();

        if let Some(arr) = data.pointer("/data/series").and_then(|v| v.as_array()) {
            if let Some(source_obj) = arr.first()
                .and_then(|s| s.get("source"))
                .and_then(|s| s.as_object())
            {
                for (key, val) in source_obj {
                    if !allowed.contains(&key.as_str()) { continue; }
                    let id_str = match val.get("id") {
                        Some(serde_json::Value::Number(n)) => n.to_string(),
                        Some(serde_json::Value::String(s)) => s.clone(),
                        _ => continue,
                    };
                    let normalized = match key.as_str() {
                        "my_anime_list" | "myanimelist" => "mal",
                        "manga_updates"                 => "mangaupdates",
                        "anime_planet"                  => "animeplanet",
                        "anime_news_network"            => "animenewsnetwork",
                        other                           => other,
                    };
                    out.insert(normalized.to_string(), id_str);
                }
            }
        }
        out
    }

    async fn persist_mappings(
        pool: &SqlitePool,
        cid: &str,
        cross_ids: &HashMap<String, String>,
        now: i64,
    ) {
        for (tracker_name, tracker_id) in cross_ids {
            match MappingService::add_tracker_mapping(pool, TrackerMapping {
                cid: cid.to_string(),
                tracker_name: tracker_name.clone(),
                tracker_id: tracker_id.clone(),
                tracker_url: None,
                created_at: now,
                updated_at: now,
            }).await {
                Ok(_) => debug!(cid = %cid, tracker_name = %tracker_name, "Mapping saved OK"),
                Err(e) => error!(cid = %cid, tracker_name = %tracker_name, tracker_id = %tracker_id, error = ?e, "Failed to save tracker mapping"),
            }
        }
    }
}