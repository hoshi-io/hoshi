use std::sync::{Arc, LazyLock};
use std::time::Duration;
use chrono::Utc;
use dashmap::DashMap;
use tokio::sync::Mutex;
use tracing::{error, info, instrument, warn};
use serde_json::{json, Value};

use crate::content::models::{ContentType, EpisodeData, ExtensionSource, FullContent, Metadata};
use crate::content::repositories::cache::CacheRepository;
use crate::content::repositories::content::ContentRepository;
use crate::content::repositories::extension::ExtensionRepository;
use crate::content::services::backfill::BackfillService;
use crate::content::services::enrichment::EnrichmentService;
use crate::content::services::extensions::ExtensionService;
use crate::content::types::parse_content_type;
use crate::content::utils::{generate_cid, split_year_suffix, year_of, PageTitle, TitleKey, TitleScore, TITLE_MATCH};
use crate::error::{CoreError, CoreResult};
use crate::extensions::types::ExtensionMetadata;
use crate::state::AppState;
use crate::tracker::provider::TrackerMedia;
use crate::tracker::repository::TrackerRepository;

const TRACKER_SOURCES: &[&str] = &["anilist", "mal", "kitsu", "simkl", "mangabaka", "shikimori", "mangaupdates"];
const MAX_TRACKER_CANDIDATES: usize = 3;
/// How long opening a new title waits for the ID databases.
const LOOKUP_WAIT: Duration = Duration::from_secs(3);
/// How long opening a new page waits for the trackers; after that it's matched in the background.
const MATCH_WAIT: Duration = Duration::from_secs(4);
/// How long a new title waits for the preferred provider's metadata before showing what it has.
const FIRST_VIEW_WAIT: Duration = Duration::from_millis(1500);
/// How long a page that couldn't be matched is tried again for.
const REMATCH_FOR: i64 = 365 * 24 * 60 * 60;

fn value_to_id(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => {
            let s = s.trim();
            if s.is_empty() { None } else { Some(s.to_string()) }
        }
        Value::Number(n) => Some(n.as_i64().map(|i| i.to_string()).unwrap_or_else(|| n.to_string())),
        _ => None,
    }
}

fn mal_id_with_prefix(v: &Value, prefix: &str) -> Option<String> {
    let id = value_to_id(v)?;
    if id.starts_with(&format!("{prefix}:")) {
        Some(id)
    } else {
        Some(format!("{prefix}:{id}"))
    }
}

fn is_ordinal(w: &str) -> bool {
    let w = w.to_lowercase();
    ["st", "nd", "rd", "th"].iter().any(|suf| {
        w.strip_suffix(suf).map_or(false, |n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    })
}

/// "Jujutsu Kaisen 2nd Season" / "Jujutsu Kaisen: Shimetsu Kaiyuu" -> "Jujutsu Kaisen".
/// Cuts at the first ": " and at the first season/part marker. None when nothing changed.
fn plain_title(title: &str) -> Option<String> {
    let (no_year, _) = split_year_suffix(title);
    // Not every ':' starts a subtitle ("Re:Zero").
    let head = no_year.split(": ").next().unwrap_or(no_year);
    let mut kept: Vec<&str> = Vec::new();
    for w in head.split_whitespace() {
        let lw = w.to_lowercase();
        if matches!(lw.as_str(), "season" | "part" | "cour" | "final") || is_ordinal(w) {
            break;
        }
        kept.push(w);
    }
    let out = kept.join(" ");
    if out.is_empty() || out.eq_ignore_ascii_case(title.trim()) { None } else { Some(out) }
}

/// What the trackers and the saved entries say about an extension's page.
enum PageMatch {
    Entry(String),
    Nothing,
    /// A tracker couldn't be reached, so it may still have it.
    Unknown,
}

/// Held while a title is being opened for the first time, so opening it twice at once doesn't create it twice.
static OPENING: LazyLock<DashMap<String, Arc<Mutex<()>>>> = LazyLock::new(DashMap::new);

fn opening(source: &str, id: &str) -> Arc<Mutex<()>> {
    OPENING.entry(format!("{source}:{id}")).or_default().clone()
}

pub struct ContentResolverService;

impl ContentResolverService {
    pub async fn resolve_source(
        state: &Arc<AppState>,
        source: &str,
        source_id: &str,
    ) -> CoreResult<FullContent> {
        if TRACKER_SOURCES.contains(&source) {
            Self::resolve_tracker_source(state, source, source_id).await
        } else {
            Self::resolve_extension_source(state, source, source_id).await
        }
    }

    #[instrument(skip(state))]
    pub async fn ensure_extension_link(
        state: &Arc<AppState>,
        cid: &str,
        ext_name: &str,
    ) -> CoreResult<(ContentType, String)> {
        let cid = &ContentRepository::current_cid(&state.pool, cid).await?;
        let existing = ExtensionRepository::get_extension_id_and_type(&state.pool, cid, ext_name).await?;

        if let Some((type_str, id)) = existing {
            let ct = parse_content_type(&type_str);

            let has_meta = ExtensionRepository::has_metadata(&state.pool, cid, ext_name).await?;
            if !has_meta {
                let (state, cid, ext_name, id) = (state.clone(), cid.to_string(), ext_name.to_string(), id.clone());
                tokio::spawn(async move { ExtensionService::save_extension_metadata(&state, &cid, &ext_name, &id).await });
            }
            return Ok((ct, id));
        }

        let full = Self::load_full_content(state, cid).await?;
        let meta = full.metadata.first()
            .ok_or_else(|| CoreError::NotFound("error.content.metadata_not_found".into()))?;

        let title = meta.title.clone();
        let ct = full.content.content_type.clone();
        let ext_nsfw = state.extension_manager.is_nsfw(ext_name);

        const MAX_FALLBACK_QUERIES: usize = 2;
        let min_score = Self::min_score(ext_nsfw, full.content.nsfw);

        let mut all_titles: Vec<String> = Vec::with_capacity(meta.title_i18n.len() + 1);
        all_titles.push(title.clone());
        // The ones sites use most first: only some are searched for.
        let mut translated: Vec<(&String, &String)> = meta.title_i18n.iter().collect();
        translated.sort_by_key(|(lang, _)| (lang.as_str() != "english", lang.as_str() != "romaji", lang.as_str()));
        all_titles.extend(translated.into_iter().map(|(_, t)| t.clone()));
        let keys: Vec<TitleKey> = all_titles.iter().chain(&meta.alt_titles).map(|t| TitleKey::new(t)).collect();
        let tracker_year = year_of(meta.release_date.as_deref());

        let mut results = Self::search_candidates(state, ext_name, &title).await?;
        let mut best = Self::pick_candidate(&results, &keys, tracker_year, min_score);

        // Pass 2 (rare, only on a miss): sites that only know the English name, or disambiguate
        // seasons with "(YYYY)" or different subtitles. Search by plain title and let the year decide.
        if best.is_none() {
            let mut queries: Vec<String> = Vec::new();
            for t in &all_titles {
                let q = plain_title(t).unwrap_or_else(|| t.trim().to_string());
                if !q.is_empty() && !q.eq_ignore_ascii_case(&title) && !queries.iter().any(|x| x.eq_ignore_ascii_case(&q)) {
                    queries.push(q);
                }
            }
            queries.truncate(MAX_FALLBACK_QUERIES);

            if !queries.is_empty() {
                info!(ext = %ext_name, ?queries, "No match on full title, retrying with plain title");
                let q0 = queries.first().cloned();
                let q1 = queries.get(1).cloned();
                let run = |q: Option<String>| async move {
                    match q {
                        Some(q) => Self::search_candidates(state, ext_name, &q).await.unwrap_or_else(|e| {
                            warn!(ext = %ext_name, error = ?e, "Fallback search failed");
                            Vec::new()
                        }),
                        None => Vec::new(),
                    }
                };
                let (r0, r1) = tokio::join!(run(q0), run(q1));
                for (id, t) in r0.into_iter().chain(r1) {
                    if !results.iter().any(|(rid, _)| *rid == id) {
                        results.push((id, t));
                    }
                }
                info!(ext = %ext_name, year = ?tracker_year, candidates = ?results, "Fallback search candidates");
                best = Self::pick_candidate(&results, &keys, tracker_year, min_score);
            }
        }

        let candidate_id = best.ok_or_else(|| {
            warn!(
                title = %title,
                titles = ?all_titles,
                year = ?tracker_year,
                ext = %ext_name,
                "No search result met similarity threshold across any title variant"
            );
            CoreError::NotFound("error.content.no_match_found".into())
        })?;

        let ext_meta = Self::fetch_ext_metadata(state, ext_name, &candidate_id).await?;
        if !Self::is_page_of(&full, &ext_meta, min_score) {
            warn!(cid = %cid, ext = %ext_name, page = %ext_meta.title, "The page found is about another title");
            return Err(CoreError::NotFound("error.content.extension_no_match".into()));
        }

        // Opened from the extension while it couldn't be matched: now it can.
        if let Some(owner) = ExtensionRepository::find_cid_by_extension(&state.pool, ext_name, &candidate_id).await? {
            if Self::is_leftover(state, &owner, ext_name, &candidate_id).await? {
                info!(cid = %cid, page_entry = %owner, "Merging the entry made for this page");
                if let Err(e) = ContentRepository::merge(&state.pool, cid, &owner).await {
                    warn!(cid = %cid, page_entry = %owner, error = ?e, "Couldn't merge it");
                }
            }
        }
        Self::attach_page(state, cid, ext_name, &candidate_id, &ext_meta, ext_nsfw).await?;
        Ok((ct, candidate_id))
    }

    /// An adult source wrongly linked to a safe entry is far worse than a missed match, so only
    /// an exact title links it automatically.
    fn min_score(ext_nsfw: bool, entry_nsfw: bool) -> f64 {
        if ext_nsfw && !entry_nsfw { 1.0 } else { TITLE_MATCH }
    }

    async fn search_candidates(
        state: &Arc<AppState>,
        ext_name: &str,
        query: &str,
    ) -> CoreResult<Vec<(String, String)>> {
        let items = state
            .extension_manager
            .search(ext_name, query, json!({}), 1)
            .await
            .map_err(|e| {
                error!(ext = %ext_name, error = ?e, "Extension search failed");
                CoreError::Internal("error.content.extension_search_failed".into())
            })?;
        Ok(items.into_iter().map(|i| (i.id, i.title)).collect())
    }

    fn pick_candidate(
        results: &[(String, String)],
        titles: &[TitleKey],
        tracker_year: Option<i32>,
        min_score: f64,
    ) -> Option<String> {
        results.iter()
            .enumerate()
            .filter_map(|(i, (id, title))| {
                let score = PageTitle::new(title, None).score(titles, tracker_year)?;
                (score.score >= min_score).then_some((score, std::cmp::Reverse(i), id))
            })
            // The site's first result wins a tie.
            .max_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(_, _, id)| id.clone())
    }

    /// Whether a page is about this entry: by the tracker ids it gives, else by title and year.
    fn is_page_of(full: &FullContent, ext_meta: &ExtensionMetadata, min_score: f64) -> bool {
        for (tracker, id) in Self::tracker_ids_from_ext_meta(ext_meta, &full.content.content_type) {
            if let Some(m) = full.tracker_mappings.iter().find(|m| m.tracker_name == tracker) {
                return m.tracker_id == id;
            }
        }
        let page = PageTitle::new(&ext_meta.title, ext_meta.year);
        full.metadata.iter().any(|m| {
            let keys: Vec<TitleKey> = std::iter::once(&m.title).chain(&m.alt_titles).chain(m.title_i18n.values())
                .map(|t| TitleKey::new(t))
                .collect();
            page.score(&keys, year_of(m.release_date.as_deref())).is_some_and(|s| s.score >= min_score)
        })
    }

    /// An entry that exists only because this page couldn't be matched to anything, and that
    /// nobody uses. With someone's progress in it, merging is up to them.
    pub(crate) async fn is_leftover(state: &AppState, cid: &str, ext_name: &str, ext_id: &str) -> CoreResult<bool> {
        if state.extension_manager.skip_default_processing(ext_name) {
            return Ok(false);
        }
        let Some(full) = ContentRepository::get_full_content(&state.pool, cid).await? else { return Ok(false) };
        let only_this_page = full.tracker_mappings.is_empty()
            && matches!(&full.extension_sources[..], [s] if s.extension_name == ext_name && s.extension_id == ext_id);
        Ok(only_this_page && !ContentRepository::has_user_data(&state.pool, cid).await?)
    }

    async fn resolve_tracker_source(
        state: &Arc<AppState>,
        tracker: &str,
        tracker_id: &str,
    ) -> CoreResult<FullContent> {
        let opening = opening(tracker, tracker_id);
        let _opening = opening.lock().await;
        if let Some(cid) = TrackerRepository::find_cid_by_tracker(&state.pool, tracker, tracker_id).await? {
            return Self::load_full_content(state, &cid).await;
        }

        let media = Self::fetch_tracker_media(state, tracker, tracker_id).await?;
        let id = if media.tracker_id.is_empty() { tracker_id } else { &media.tracker_id };
        let full = EnrichmentService::create_enriched_content(
            state, &media.content_type, &media, id, tracker, Some(LOOKUP_WAIT),
        ).await?;

        // A new entry has only the opened tracker's metadata; better to show the preferred one
        // from the start, if it doesn't take long.
        let cid = full.content.cid.clone();
        let preferred = BackfillService::preferred_provider(state).await?;
        let has = |list: &FullContent| list.metadata.iter().any(|m| m.source_name == preferred);
        if has(&full) || !full.tracker_mappings.iter().any(|m| m.tracker_name == preferred) {
            return Ok(full);
        }
        let _ = tokio::time::timeout(FIRST_VIEW_WAIT, BackfillService::spawn(state, &cid)).await;
        Self::load_full_content(state, &cid).await
    }

    async fn resolve_extension_source(
        state: &Arc<AppState>,
        ext_name: &str,
        ext_id: &str,
    ) -> CoreResult<FullContent> {
        let opening = opening(ext_name, ext_id);
        let _opening = opening.lock().await;
        if let Some(cid) = ExtensionRepository::find_cid_by_extension(&state.pool, ext_name, ext_id).await? {
            return Self::load_full_content(state, &cid).await;
        }

        let ext_meta = Self::fetch_ext_metadata(state, ext_name, ext_id).await?;
        let ext_nsfw = state.extension_manager.is_nsfw(ext_name);
        let content_type = state.extension_manager.content_type(ext_name);

        let found = if state.extension_manager.skip_default_processing(ext_name) {
            // Not searched for, but an id the extension gives still counts.
            match Self::entry_with_page_ids(state, &ext_meta, &content_type, None).await? {
                Some(cid) => PageMatch::Entry(cid),
                None => PageMatch::Nothing,
            }
        } else {
            let matching = Self::match_page(state, &ext_meta, &content_type, ext_nsfw, None);
            match tokio::time::timeout(MATCH_WAIT, matching).await {
                Ok(found) => found?,
                Err(_) => PageMatch::Unknown,
            }
        };

        let cid = match &found {
            PageMatch::Entry(cid) => cid.clone(),
            PageMatch::Nothing | PageMatch::Unknown => {
                warn!(ext = %ext_name, title = %ext_meta.title, "No tracker match, creating derived entry");
                Self::create_derived(state, ext_name, ext_id, &ext_meta, &content_type, ext_nsfw).await?
            }
        };
        if matches!(found, PageMatch::Unknown) {
            CacheRepository::set(&state.pool, &Self::rematch_key(&cid), ext_name, "rematch", &json!(true), REMATCH_FOR).await?;
        }
        Self::attach_page(state, &cid, ext_name, ext_id, &ext_meta, ext_nsfw).await?;
        Self::load_full_content(state, &cid).await
    }

    fn rematch_key(cid: &str) -> String {
        format!("rematch:{cid}")
    }

    /// For an entry without trackers because they couldn't be reached when its page was opened.
    /// Returns the entry it was merged into, if they know it now.
    pub(crate) async fn retry_match(state: &Arc<AppState>, full: &FullContent) -> CoreResult<Option<String>> {
        let cid = full.content.cid.as_str();
        let key = Self::rematch_key(cid);
        let [page] = &full.extension_sources[..] else { return Ok(None) };
        if CacheRepository::get(&state.pool, &key).await?.is_none() {
            return Ok(None);
        }

        let ext_meta = Self::fetch_ext_metadata(state, &page.extension_name, &page.extension_id).await?;
        let found = Self::match_page(state, &ext_meta, &full.content.content_type, page.nsfw, Some(cid)).await?;
        if matches!(found, PageMatch::Unknown) {
            return Ok(None);
        }
        CacheRepository::delete(&state.pool, &key).await?;
        let PageMatch::Entry(other) = found else { return Ok(None) };
        info!(cid = %cid, into = %other, "Entry without trackers matched, merging");
        ContentRepository::merge(&state.pool, &other, cid).await?;
        Ok(Some(other))
    }

    /// For an entry made from a page no tracker had: the saved title it is, if one with the same
    /// name and year came later. Returns the entry it was merged into.
    pub(crate) async fn join_saved(state: &Arc<AppState>, full: &FullContent) -> CoreResult<Option<String>> {
        let cid = full.content.cid.as_str();
        let ([page], Some(meta)) = (&full.extension_sources[..], full.metadata.first()) else { return Ok(None) };
        let ext = &page.extension_name;
        let Some(year) = year_of(meta.release_date.as_deref()) else { return Ok(None) };
        if !state.extension_manager.has(ext) || state.extension_manager.skip_default_processing(ext) {
            return Ok(None);
        }
        let title = PageTitle::new(&meta.title, Some(year.into()));
        let found = ContentRepository::find_by_title(&state.pool, &title, &full.content.content_type, Some(cid), |_| 1.0).await?;
        let Some(other) = found else { return Ok(None) };
        let same = ContentRepository::get_full_content(&state.pool, &other).await?.is_some_and(|o| {
            !o.tracker_mappings.is_empty() && o.metadata.iter().any(|m| year_of(m.release_date.as_deref()) == Some(year))
        });
        if !same {
            return Ok(None);
        }
        info!(cid = %cid, into = %other, "Entry without trackers is a saved title, merging");
        ContentRepository::merge(&state.pool, &other, cid).await?;
        Ok(Some(other))
    }

    /// The entry a page is about, creating it from a tracker if it isn't saved yet. `exclude` is
    /// the page's own entry.
    async fn match_page(
        state: &Arc<AppState>,
        ext_meta: &ExtensionMetadata,
        content_type: &ContentType,
        ext_nsfw: bool,
        exclude: Option<&str>,
    ) -> CoreResult<PageMatch> {
        // The extension naming the title beats anything guessed from the text.
        if let Some(cid) = Self::entry_with_page_ids(state, ext_meta, content_type, exclude).await? {
            return Ok(PageMatch::Entry(cid));
        }
        let mut unreachable = false;
        for (tracker, id) in Self::tracker_ids_from_ext_meta(ext_meta, content_type) {
            match Self::fetch_tracker_media(state, tracker, &id).await {
                Ok(media) => if let Some(cid) = Self::entry_from_media(state, tracker, &media, content_type).await? {
                    return Ok(PageMatch::Entry(cid));
                },
                Err(CoreError::NotFound(_)) => {}
                Err(_) => unreachable = true,
            }
        }

        let page = PageTitle::new(&ext_meta.title, ext_meta.year);
        let min = |entry_nsfw: bool| Self::min_score(ext_nsfw, entry_nsfw);
        if let Some(cid) = ContentRepository::find_by_title(&state.pool, &page, content_type, exclude, min).await? {
            let full = Self::load_full_content(state, &cid).await?;
            // Same name, but the page says it's another one.
            if Self::is_page_of(&full, ext_meta, min(full.content.nsfw)) {
                info!(cid = %cid, title = %ext_meta.title, "Found existing entry in local DB, linking");
                return Ok(PageMatch::Entry(cid));
            }
        }

        let (anilist, mal) = tokio::join!(
            Self::search_tracker(state, "anilist", &ext_meta.title, content_type),
            Self::search_tracker(state, "mal", &ext_meta.title, content_type),
        );
        let mut candidates: Vec<(TitleScore, &str, TrackerMedia)> = Vec::new();
        for (tracker, result) in [("anilist", anilist), ("mal", mal)] {
            match result {
                Ok(results) => candidates.extend(results.into_iter().filter_map(|media| {
                    let keys: Vec<TitleKey> = std::iter::once(&media.title)
                        .chain(&media.alt_titles)
                        .chain(media.title_i18n.values())
                        .map(|t| TitleKey::new(t))
                        .collect();
                    let score = page.score(&keys, year_of(media.release_date.as_deref()))?;
                    (score.score >= min(media.nsfw)).then_some((score, tracker, media))
                })),
                Err(e) => {
                    warn!(tracker, error = ?e, "Tracker search failed");
                    unreachable = true;
                }
            }
        }
        // Stable: with equal titles, the tracker's own order decides.
        candidates.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        for (_, tracker, media) in candidates.into_iter().take(MAX_TRACKER_CANDIDATES) {
            match Self::entry_from_media(state, tracker, &media, content_type).await {
                Ok(Some(cid)) => return Ok(PageMatch::Entry(cid)),
                Ok(None) => {}
                Err(e) => warn!(tracker, id = %media.tracker_id, error = ?e, "Tracker candidate failed, trying next"),
            }
        }
        Ok(if unreachable { PageMatch::Unknown } else { PageMatch::Nothing })
    }

    /// The saved entry with one of the tracker ids a page gives.
    async fn entry_with_page_ids(
        state: &AppState,
        ext_meta: &ExtensionMetadata,
        content_type: &ContentType,
        exclude: Option<&str>,
    ) -> CoreResult<Option<String>> {
        for (tracker, id) in Self::tracker_ids_from_ext_meta(ext_meta, content_type) {
            let Some(cid) = TrackerRepository::find_cid_by_tracker(&state.pool, tracker, &id).await? else { continue };
            let entry = ContentRepository::get_content_by_cid(&state.pool, &cid).await?;
            if exclude != Some(cid.as_str()) && entry.is_some_and(|c| c.content_type == *content_type) {
                return Ok(Some(cid));
            }
        }
        Ok(None)
    }

    /// `None` if the tracker has it as another type (a novel's page with its manga's id).
    async fn entry_from_media(
        state: &Arc<AppState>,
        tracker: &str,
        media: &TrackerMedia,
        content_type: &ContentType,
    ) -> CoreResult<Option<String>> {
        if media.content_type != *content_type {
            return Ok(None);
        }
        let full = EnrichmentService::create_enriched_content(
            state, content_type, media, &media.tracker_id, tracker, Some(LOOKUP_WAIT),
        ).await?;
        Ok((full.content.content_type == *content_type).then_some(full.content.cid))
    }

    async fn search_tracker(
        state: &Arc<AppState>,
        tracker: &str,
        query: &str,
        content_type: &ContentType,
    ) -> CoreResult<Vec<TrackerMedia>> {
        match state.tracker_registry.get(tracker) {
            Some(provider) => provider.search(
                Some(query), content_type.clone(), 10, 1, None, None, None, None, None, None
            ).await,
            None => Ok(vec![]),
        }
    }

    async fn create_derived(
        state: &Arc<AppState>,
        ext_name: &str,
        ext_id: &str,
        ext_meta: &ExtensionMetadata,
        content_type: &ContentType,
        ext_nsfw: bool,
    ) -> CoreResult<String> {
        let cid = generate_cid();
        let now = Utc::now().timestamp();
        let meta = Self::ext_meta_to_metadata(&cid, ext_name, ext_id, ext_meta, now);
        ContentRepository::create_with_type(&state.pool, content_type, ext_nsfw, meta).await?;
        Ok(cid)
    }

    pub fn ext_meta_to_metadata(
        cid: &str,
        source_name: &str,
        source_id: &str,
        ext_meta: &ExtensionMetadata,
        now: i64,
    ) -> Metadata {
        Metadata {
            id: None,
            cid: cid.to_string(),
            source_name: source_name.to_string(),
            source_id: Some(source_id.to_string()),
            subtype: None,
            title: ext_meta.title.clone(),
            alt_titles: vec![],
            title_i18n: Default::default(),
            synopsis: ext_meta.synopsis.clone(),
            cover_image: ext_meta.image.clone(),
            banner_image: ext_meta.image.clone(),
            eps_or_chapters: ext_meta
                .eps_or_chapters
                .map(|n| EpisodeData::Count(n as i32))
                .unwrap_or(EpisodeData::Count(0)),
            status: None,
            genres: ext_meta.genres.clone().unwrap_or_default(),
            release_date: ext_meta.year.map(|y| format!("{}-01-01", y)),
            end_date: None,
            rating: ext_meta.rating.map(|v| v as f32),
            trailer_url: None,
            characters: vec![],
            studio: None,
            staff: vec![],
            external_ids: json!({}),
            episode_duration: None,
            created_at: now,
            updated_at: now,
        }
    }

    fn tracker_ids_from_ext_meta(
        ext_meta: &ExtensionMetadata,
        content_type: &ContentType,
    ) -> Vec<(&'static str, String)> {
        let mut ids = Vec::with_capacity(2);

        if let Some(id) = ext_meta.anilist_id.as_ref().and_then(value_to_id) {
            ids.push(("anilist", id));
        }

        let prefix = match content_type {
            ContentType::Anime => "anime",
            ContentType::Manga | ContentType::Novel => "manga",
        };
        if let Some(id) = ext_meta.mal_id.as_ref().and_then(|v| mal_id_with_prefix(v, prefix)) {
            ids.push(("mal", id));
        }

        ids
    }

    /// Links a page to its entry and saves what the extension says about it.
    async fn attach_page(
        state: &AppState,
        cid: &str,
        ext_name: &str,
        ext_id: &str,
        ext_meta: &ExtensionMetadata,
        nsfw: bool,
    ) -> CoreResult<()> {
        // It can have been merged into another while the page was being looked for.
        let cid = &ContentRepository::current_cid(&state.pool, cid).await?;
        let now = Utc::now().timestamp();
        ExtensionRepository::add_source(&state.pool, &ExtensionSource {
            id: None,
            cid: cid.to_string(),
            extension_name: ext_name.to_string(),
            extension_id: ext_id.to_string(),
            nsfw,
            language: None,
            url: ext_meta.url.clone(),
            created_at: now,
            updated_at: now,
        }).await?;
        ExtensionService::store_extension_metadata(&state.pool, cid, ext_name, ext_id, ext_meta).await;
        Ok(())
    }

    pub async fn load_full_content(state: &Arc<AppState>, cid: &str) -> CoreResult<FullContent> {
        ContentRepository::get_full_content(&state.pool, cid).await?
            .ok_or_else(|| {
                warn!(cid = %cid, "Content not found after resolution");
                CoreError::NotFound("error.content.not_found".into())
            })
    }

    pub async fn fetch_tracker_media(
        state: &Arc<AppState>,
        tracker: &str,
        tracker_id: &str,
    ) -> CoreResult<TrackerMedia> {
        let provider = state.tracker_registry.get(tracker)
            .ok_or_else(|| CoreError::Internal(format!("error.tracker.not_registered: {tracker}")))?;
        provider.get_by_id(tracker_id)
            .await
            .map_err(|e| {
                error!(tracker = %tracker, id = %tracker_id, error = ?e, "Failed to fetch from tracker");
                e
            })?
            .ok_or_else(|| {
                warn!(tracker = %tracker, id = %tracker_id, "Tracker returned no media for ID");
                CoreError::NotFound("error.content.tracker_media_not_found".into())
            })
    }

    pub async fn fetch_ext_metadata(
        state: &Arc<AppState>,
        ext_name: &str,
        ext_id: &str,
    ) -> CoreResult<ExtensionMetadata> {
        state
            .extension_manager
            .get_metadata(ext_name, ext_id)
            .await
            .map_err(|e| {
                error!(ext = %ext_name, id = %ext_id, error = ?e, "getMetadata failed");
                CoreError::Internal("error.content.extension_metadata_failed".into())
            })
    }

}
