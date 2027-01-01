use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use sqlx::SqlitePool;
use tokio::sync::Notify;
use tracing::{debug, info, warn};

use crate::content::models::ContentType;
use crate::content::repositories::content::ContentRepository;
use crate::content::services::anime_ids::AnimeIdIndex;
use crate::content::services::backfill::BackfillService;
use crate::content::services::enrichment::EnrichmentService;
use crate::content::types::parse_content_type;
use crate::content::utils::year_of;
use crate::error::CoreResult;
use crate::state::AppState;

/// Lets the app finish loading first.
const FIRST_CHECK: Duration = Duration::from_secs(20);
/// After a new entry, so a page of them is checked once.
const AFTER_NEW: Duration = Duration::from_secs(10);
/// A tracker can take days to get a new title's other ids.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Online lookups per check, and the pause between them.
const MAX_LOOKUPS: usize = 100;
const LOOKUP_PAUSE: Duration = Duration::from_millis(1500);
const MAX_FAILED: usize = 3;

static NEW_ENTRY: Notify = Notify::const_new();

/// Joins entries that are the same title. Lists only say part of a title's ids, so some copies
/// can't be told when they're saved: this finds them without waiting for one to be opened.
pub struct DuplicateService;

impl DuplicateService {
    pub fn start(state: Arc<AppState>) {
        tokio::spawn(async move {
            tokio::time::sleep(FIRST_CHECK).await;
            loop {
                if let Err(e) = Self::check(&state).await {
                    warn!(error = ?e, "Duplicates check failed");
                }
                if tokio::time::timeout(CHECK_EVERY, NEW_ENTRY.notified()).await.is_ok() {
                    tokio::time::sleep(AFTER_NEW).await;
                }
            }
        });
    }

    /// There's a new entry that may be a copy.
    pub fn check_soon() {
        NEW_ENTRY.notify_one();
    }

    pub async fn check(state: &Arc<AppState>) -> CoreResult<()> {
        // Gets it if it isn't there. Without it there's still the rest.
        if let Err(e) = AnimeIdIndex::get(state).await {
            debug!(error = ?e, "Checking for duplicates without the anime ID index");
        }
        let before = Self::redirects(&state.pool).await?;
        Self::join_known(&state.pool).await?;
        Self::ask_about_suspects(state).await?;
        let joined = Self::redirects(&state.pool).await? - before;
        if joined > 0 {
            info!(joined, "Joined duplicate entries");
        }
        Ok(())
    }

    async fn redirects(pool: &SqlitePool) -> CoreResult<i64> {
        let (count,) = sqlx::query_as("SELECT COUNT(*) FROM content_redirects").fetch_one(pool).await?;
        Ok(count)
    }

    /// Joins the entries that what's saved on this device already proves to be the same title.
    pub async fn join_known(pool: &SqlitePool) -> CoreResult<()> {
        let rows: Vec<(String, ContentType, String, String)> = sqlx::query_as::<_, (String, String, String, String)>(
            "SELECT m.cid, c.type, m.tracker_name, m.tracker_id
               FROM tracker_mappings m JOIN content c ON c.cid = m.cid ORDER BY c.created_at, m.cid",
        )
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(|(cid, kind, tracker, id)| (cid, parse_content_type(&kind), tracker, id))
            .collect();

        let index = AnimeIdIndex::loaded();
        // What each entry goes by: its ids, and the rows of the ID database that have them.
        let mut groups: HashMap<(bool, String, String), Vec<&str>> = HashMap::new();
        for (cid, kind, tracker, id) in &rows {
            let anime = *kind == ContentType::Anime;
            let Some(id) = EnrichmentService::clean_id(tracker, id, kind) else { continue };
            if let Some(row) = index.as_ref().filter(|_| anime && tracker != "simkl").and_then(|i| i.row(tracker, &id)) {
                groups.entry((anime, "row".into(), row.to_string())).or_default().push(cid);
            }
            // The same numbers on both.
            let tracker = if tracker == "shikimori" { "mal" } else { tracker };
            if EnrichmentService::identifies(tracker) {
                groups.entry((anime, tracker.to_string(), id)).or_default().push(cid);
            }
        }

        let kinds: HashMap<&str, &ContentType> = rows.iter().map(|(cid, kind, ..)| (cid.as_str(), kind)).collect();
        for ((_, tracker, id), mut cids) in groups {
            cids.dedup();
            if cids.len() < 2 {
                continue;
            }
            let ids = match &index {
                Some(index) if tracker == "row" => id.parse().ok().and_then(|row| index.ids(row)).unwrap_or_default(),
                _ => HashMap::from([(tracker, id)]),
            };
            for cid in cids {
                let Some(kind) = kinds.get(cid) else { continue };
                // Already joined by another of its ids.
                if ContentRepository::current_cid(pool, cid).await? != cid {
                    continue;
                }
                EnrichmentService::adopt(pool, cid, &EnrichmentService::clean_ids(ids.clone(), kind)).await?;
            }
        }
        Ok(())
    }

    /// Looks up the ids of entries with the same name as another.
    async fn ask_about_suspects(state: &Arc<AppState>) -> CoreResult<()> {
        let (mut lookups, mut failed) = (0, 0);
        for cid in Self::suspects(&state.pool).await? {
            let Some(full) = ContentRepository::get_full_content(&state.pool, &cid).await? else { continue };
            if full.content.cid != cid || !BackfillService::can_complete(state, &full).await {
                continue;
            }
            if !full.tracker_mappings.is_empty() {
                if lookups == MAX_LOOKUPS {
                    // The rest are for the next check.
                    Self::check_soon();
                    break;
                }
                lookups += 1;
                tokio::time::sleep(LOOKUP_PAUSE).await;
            }
            match BackfillService::complete_ids(state, &full).await {
                Ok(_) => failed = 0,
                Err(e) => {
                    debug!(cid = %cid, error = ?e, "Couldn't look up a possible duplicate");
                    failed += 1;
                    // No connection: next time.
                    if failed == MAX_FAILED {
                        break;
                    }
                }
            }
        }
        debug!(lookups, "Looked up possible duplicates");
        Ok(())
    }

    /// Entries with a title another of the same type has, unless something says they're different.
    /// Only worth a lookup: different works share titles too.
    pub async fn suspects(pool: &SqlitePool) -> CoreResult<Vec<String>> {
        #[derive(Default)]
        struct Entry {
            listed: bool,
            years: HashSet<i32>,
            ids: HashMap<String, String>,
        }
        let mut entries: HashMap<String, Entry> = HashMap::new();
        let mut named: HashMap<(String, String), Vec<String>> = HashMap::new();

        let rows: Vec<(String, String, bool, String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT c.cid, c.type, EXISTS (SELECT 1 FROM ListEntry l WHERE l.cid = c.cid),
                    m.title, m.alt_titles, m.title_i18n, m.release_date
               FROM metadata m JOIN content c ON c.cid = m.cid",
        )
            .fetch_all(pool)
            .await?;
        for (cid, kind, listed, title, alt_titles, title_i18n, date) in rows {
            for key in ContentRepository::title_keys(title, &alt_titles, &title_i18n) {
                let cids = named.entry((kind.clone(), key.name())).or_default();
                if cids.last() != Some(&cid) {
                    cids.push(cid.clone());
                }
            }
            let entry = entries.entry(cid).or_default();
            entry.listed = listed;
            entry.years.extend(year_of(date.as_deref()));
        }
        let mappings: Vec<(String, String, String)> =
            sqlx::query_as("SELECT cid, tracker_name, tracker_id FROM tracker_mappings").fetch_all(pool).await?;
        for (cid, tracker, id) in mappings {
            if let Some(entry) = entries.get_mut(&cid) {
                entry.ids.insert(tracker, id);
            }
        }

        let different = |a: &Entry, b: &Entry| {
            let years_apart = !a.years.is_empty() && !b.years.is_empty()
                && !a.years.iter().any(|x| b.years.iter().any(|y| (x - y).abs() <= 1));
            years_apart || ["anilist", "mal", "kitsu"].iter()
                .any(|t| matches!((a.ids.get(*t), b.ids.get(*t)), (Some(x), Some(y)) if x != y))
        };
        let mut found: HashSet<&String> = HashSet::new();
        for cids in named.values() {
            for (i, a) in cids.iter().enumerate() {
                for b in cids[i + 1..].iter().filter(|b| *b != a) {
                    if !different(&entries[a], &entries[b]) {
                        found.extend([a, b]);
                    }
                }
            }
        }
        let mut found: Vec<String> = found.into_iter().cloned().collect();
        found.sort_by_key(|cid| (!entries[cid].listed, cid.clone()));
        Ok(found)
    }
}
