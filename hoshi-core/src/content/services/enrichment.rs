use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tracing::{debug, error, warn};
use sqlx::SqlitePool;
use crate::content::models::{ContentType, FullContent};
use crate::content::repositories::content::ContentRepository;
use crate::content::services::anime_ids::AnimeIdIndex;
use crate::content::services::import::ImportService;
use crate::core_err;
use crate::error::{CoreError, CoreResult};
use crate::state::AppState;
use crate::tracker::provider::TrackerMedia;
use crate::tracker::repository::TrackerRepository;
use crate::tracker::types::TrackerMapping;

/// Trackers where an id is exactly one entry, most reliable first. Not simkl, which sometimes
/// files several seasons under one id, nor the ones that number whole shows (trakt, tmdb, imdb, tvdb).
const MATCH_ORDER: &[&str] = &["anilist", "mal", "kitsu", "shikimori", "mangabaka", "mangaupdates", "anidb", "animeplanet"];

/// Catalogues that can have one title twice: an entry keeps its id and the other leads to it too.
const REPEATING: &[&str] = &["mangabaka", "mangaupdates"];

/// Trackers the ID databases can be asked about, best first.
const ANIME_SEEDS: &[&str] = &["anilist", "mal", "kitsu", "shikimori", "simkl"];
const MANGA_SEEDS: &[&str] = &["anilist", "mal", "shikimori", "kitsu", "mangaupdates", "animeplanet"];
/// ID databases asked before giving up on a title.
const MAX_SEEDS: usize = 2;

pub struct EnrichmentService;

impl EnrichmentService {
    /// The entry for a tracker's title: the existing one if any of its ids is already known, else a new one.
    /// `wait` limits how long the ID databases can hold it up; what they know is added later when
    /// the title is opened.
    pub async fn create_enriched_content(
        state: &Arc<AppState>,
        c_type: &ContentType,
        media: &TrackerMedia,
        id: &str,
        tracker: &str,
        wait: Option<Duration>,
    ) -> CoreResult<FullContent> {
        let pool = &state.pool;
        let own = Self::own_ids(media, tracker, id);
        if let Some(cid) = Self::find_known(pool, media, tracker, id).await? {
            return Self::load(pool, &cid).await;
        }

        let lookup = Self::lookup_ids(state, c_type, tracker, id);
        let found = match wait {
            Some(limit) => tokio::time::timeout(limit, lookup).await
                .unwrap_or_else(|_| Err(CoreError::Network("error.system.network".into()))),
            None => lookup.await,
        };
        // Enrichment failure must not fail the import; backfill-on-open can retry later.
        let cross_ids = found.unwrap_or_else(|e| {
            warn!(error = ?e, tracker = %tracker, id = %id, "Cross-ID resolution failed, using only the tracker's IDs");
            HashMap::new()
        });
        let cross_ids = Self::prefer_own_ids(cross_ids, own, tracker, id);

        if let Some(cid) = Self::find_owner(pool, &cross_ids, c_type).await? {
            debug!(cid = %cid, tracker = %tracker, id = %id, "Cross IDs belong to an existing entry, linking");
            Self::save_ids(pool, &cid, &cross_ids).await;
            return Self::load(pool, &cid).await;
        }

        let cid = ImportService::import_media(pool, tracker, media).await?;
        debug!(cid = %cid, count = cross_ids.len(), mappings = ?cross_ids, "Persisting mappings");
        Self::save_ids(pool, &cid, &cross_ids).await;
        Self::load(pool, &cid).await
    }

    async fn load(pool: &SqlitePool, cid: &str) -> CoreResult<FullContent> {
        ContentRepository::get_full_content(pool, cid).await?
            .ok_or_else(|| CoreError::NotFound("error.content.not_found".into()))
    }

    /// The entry of a tracker's title, going only by what the tracker itself says and what's saved.
    pub async fn find_known(
        pool: &SqlitePool,
        media: &TrackerMedia,
        tracker: &str,
        id: &str,
    ) -> CoreResult<Option<String>> {
        if let Some(cid) = TrackerRepository::find_cid_by_tracker_of_kind(pool, tracker, id, &media.content_type).await? {
            return Ok(Some(cid));
        }

        let own = Self::own_ids(media, tracker, id);
        let mut ids = own.clone();
        if media.content_type == ContentType::Anime {
            if let Some(row) = AnimeIdIndex::loaded().and_then(|index| index.lookup(tracker, id)) {
                let row = Self::normalize_prefixed_ids(row, "anime");
                ids = Self::prefer_own_ids(row, own.clone(), tracker, id);
            }
        }
        let Some(cid) = Self::find_owner(pool, &ids, &media.content_type).await? else { return Ok(None) };

        debug!(cid = %cid, tracker = %tracker, id = %id, "Found existing entry via cross-ID, linking");
        // The tracker's own record names this entry, so its ID beats one an ID database gave it.
        if own.len() > 1 && !REPEATING.contains(&tracker) && !Self::is_confirmed(pool, &cid, tracker).await? {
            if let Err(e) = TrackerRepository::set_mapping(pool, &cid, tracker, id).await {
                warn!(error = ?e, cid = %cid, tracker = %tracker, "Failed to persist tracker mapping");
            }
        }
        Self::save_ids(pool, &cid, &ids).await;
        Ok(Some(cid))
    }

    /// Whether the entry's id on `tracker` comes from the tracker itself and not from an ID database.
    async fn is_confirmed(pool: &SqlitePool, cid: &str, tracker: &str) -> CoreResult<bool> {
        let Some(id) = TrackerRepository::find_tracker_id_by_cid(pool, cid, tracker).await? else { return Ok(false) };
        Ok(ContentRepository::get_all_metadata(pool, cid).await?
            .iter()
            .any(|m| m.source_name == tracker && m.source_id.as_deref() == Some(id.as_str())))
    }

    /// What the tracker's own record says about a title, its own id included.
    pub fn own_ids(media: &TrackerMedia, tracker: &str, id: &str) -> HashMap<String, String> {
        let mut own: HashMap<String, String> = Self::normalize_prefixed_ids(
            media.cross_ids.clone(), Self::id_prefix(&media.content_type),
        )
            .into_iter()
            .filter(|(k, v)| (k == "simkl" || MATCH_ORDER.contains(&k.as_str())) && !v.is_empty())
            .collect();
        own.insert(tracker.to_string(), id.to_string());
        own
    }

    /// The first entry that has one of these ids and doesn't contradict the others.
    pub async fn find_owner(
        pool: &SqlitePool,
        ids: &HashMap<String, String>,
        c_type: &ContentType,
    ) -> CoreResult<Option<String>> {
        Ok(Self::find_owners(pool, ids, c_type).await?.into_iter().next())
    }

    pub async fn find_owners(
        pool: &SqlitePool,
        ids: &HashMap<String, String>,
        c_type: &ContentType,
    ) -> CoreResult<Vec<String>> {
        let mut owners: Vec<String> = Vec::new();
        for tracker in MATCH_ORDER {
            let Some(id) = ids.get(*tracker) else { continue };
            let Some(cid) = TrackerRepository::find_cid_by_tracker_of_kind(pool, tracker, id, c_type).await? else { continue };
            if !owners.contains(&cid) && !Self::contradicts(pool, &cid, ids).await? {
                owners.push(cid);
            }
        }
        Ok(owners)
    }

    /// Sharing one id isn't enough: ID databases sometimes file one under the wrong season. It's
    /// another title if a main tracker has a different id for it, or if the user said so.
    async fn contradicts(pool: &SqlitePool, cid: &str, ids: &HashMap<String, String>) -> CoreResult<bool> {
        for (tracker, id) in ids {
            if TrackerRepository::was_removed(pool, cid, tracker, id).await? {
                return Ok(true);
            }
        }
        for tracker in ["anilist", "mal", "kitsu"] {
            let Some(id) = ids.get(tracker) else { continue };
            let Some(theirs) = TrackerRepository::find_tracker_id_by_cid(pool, cid, tracker).await? else { continue };
            if theirs == *id || TrackerRepository::find_cid_by_tracker(pool, tracker, id).await?.as_deref() == Some(cid) {
                continue;
            }
            // Kitsu ids mostly come from the ID databases, which correct them over time.
            if tracker != "kitsu" || Self::is_confirmed(pool, cid, tracker).await? {
                warn!(cid = %cid, tracker = %tracker, theirs = %theirs, ours = %id, "Same cross ID but different titles");
                return Ok(true);
            }
        }
        Ok(false)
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
            "shikimori" => format!("shikimori/{}", id.split_once(':').map_or(id, |(_, id)| id)),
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

    /// What the ID databases know about a title. Empty when they don't have it.
    pub async fn lookup_ids(
        state: &Arc<AppState>,
        c_type: &ContentType,
        tracker: &str,
        id: &str,
    ) -> CoreResult<HashMap<String, String>> {
        let ids = match c_type {
            ContentType::Anime => Self::lookup_anime_ids(state, tracker, id).await?,
            ContentType::Manga | ContentType::Novel => match Self::manga_cross_id_endpoint(tracker, id) {
                Ok(url) => Self::extract_manga_cross_ids(&Self::fetch_manga_cross_ids_json(state, &url).await?),
                Err(_) => HashMap::new(),
            },
        };
        Ok(Self::normalize_prefixed_ids(ids, Self::id_prefix(c_type)))
    }

    async fn lookup_anime_ids(state: &Arc<AppState>, tracker: &str, id: &str) -> CoreResult<HashMap<String, String>> {
        match AnimeIdIndex::get(state).await {
            Ok(index) => Ok(index.lookup(tracker, id).unwrap_or_default()),
            Err(e) => {
                warn!(error = ?e, "Anime ID index unavailable, falling back to API");
                let Ok(url) = Self::anime_cross_id_endpoint(tracker, id) else { return Ok(HashMap::new()) };
                Ok(Self::extract_anime_cross_ids(&Self::fetch_cross_ids_json(state, &url).await?))
            }
        }
    }

    /// Ids for an entry that already has some: from the ID databases, or from the tracker it came
    /// from, since new titles reach the trackers first. Returns them with the tracker they were found by.
    pub async fn find_ids(
        state: &Arc<AppState>,
        c_type: &ContentType,
        mappings: &[TrackerMapping],
    ) -> CoreResult<HashMap<String, String>> {
        let id_on = |tracker: &str| mappings.iter().find(|m| m.tracker_name == tracker).map(|m| m.tracker_id.as_str());
        let seeds = if *c_type == ContentType::Anime { ANIME_SEEDS } else { MANGA_SEEDS };
        let mut failure = None;
        for (tracker, id) in seeds.iter().filter_map(|t| Some((*t, id_on(t)?))).take(MAX_SEEDS) {
            match Self::lookup_ids(state, c_type, tracker, id).await {
                Ok(ids) if !ids.is_empty() => return Ok(ids),
                Ok(_) => {}
                Err(e) => failure = Some(e),
            }
        }
        for tracker in ["mangabaka", "anilist", "kitsu", "shikimori", "simkl"] {
            let (Some(id), Some(provider)) = (id_on(tracker), state.tracker_registry.get(tracker)) else { continue };
            match provider.get_by_id(id).await {
                Ok(Some(media)) => {
                    let ids = Self::own_ids(&media, tracker, id);
                    if ids.len() > 1 {
                        return Ok(ids);
                    }
                }
                Ok(None) => {}
                Err(e) => failure = Some(e),
            }
            break;
        }
        failure.map_or_else(|| Ok(HashMap::new()), Err)
    }

    /// ID databases sometimes file an ID under the wrong season. If the tracker's own record
    /// disagrees with them on AniList or MAL, trust the tracker.
    fn prefer_own_ids(
        mut resolved: HashMap<String, String>,
        own: HashMap<String, String>,
        tracker: &str,
        id: &str,
    ) -> HashMap<String, String> {
        let conflict = ["anilist", "mal"].iter().any(|k| {
            matches!((own.get(*k), resolved.get(*k)), (Some(a), Some(b)) if a != b)
        });
        if conflict {
            warn!(tracker = %tracker, id = %id, ?resolved, ?own, "ID database disagrees with the tracker, using the tracker's IDs");
            return own;
        }
        for (k, v) in own {
            if k == tracker {
                resolved.insert(k, v);
            } else {
                resolved.entry(k).or_insert(v);
            }
        }
        resolved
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

    /// These number anime and manga separately, so their ids carry the kind: "anime:123".
    pub const PREFIXED_TRACKERS: &'static [&'static str] = &["mal", "kitsu", "shikimori"];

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
            let active = arr.iter().find(|s| s.get("state").and_then(|v| v.as_str()) == Some("active")).or(arr.first());
            if let (1, Some(id)) = (arr.len(), active.and_then(|s| s.get("id")).and_then(|v| v.as_i64())) {
                out.insert("mangabaka".to_string(), id.to_string());
            }
            if let Some(source_obj) = active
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

    /// Adds the ids an entry is missing. Returns whether any was new.
    pub async fn save_ids(pool: &SqlitePool, cid: &str, ids: &HashMap<String, String>) -> bool {
        let mut added = false;
        for (tracker, id) in ids {
            match TrackerRepository::add_mapping(pool, cid, tracker, id).await {
                Ok(true) => {
                    debug!(cid = %cid, tracker = %tracker, id = %id, "Mapping saved");
                    added = true;
                }
                Ok(false) if REPEATING.contains(&tracker.as_str()) => {
                    if let Err(e) = TrackerRepository::add_other_id(pool, cid, tracker, id).await {
                        warn!(cid = %cid, tracker = %tracker, error = ?e, "Failed to save an entry's other id");
                    }
                }
                Ok(false) => {}
                Err(e) => error!(cid = %cid, tracker = %tracker, id = %id, error = ?e, "Failed to save tracker mapping"),
            }
        }
        added
    }
}
