use std::sync::Arc;
use chrono::Utc;
use sqlx::SqlitePool;
use tokio::sync::Mutex;
use tracing::{debug, info, instrument};
use crate::content::repositories::content::{ContentRepository, FullContentParts};
use crate::content::repositories::cache::CacheRepository;
use crate::content::services::import::ImportService;
use crate::core_err;
use crate::error::{CoreError, CoreResult};
use crate::schedule::types::{AiringEntryEnriched, ScheduleWindow};
use crate::state::AppState;

const SCHEDULE_CACHE_TTL: i64 = 3 * 3600;
const PAST_WEEK_CACHE_TTL: i64 = 7 * 86_400;

const WEEK: i64 = 7 * 86_400;
const WEEK_ORIGIN: i64 = 4 * 86_400;

static FETCH_LOCK: Mutex<()> = Mutex::const_new(());

/// The schedule is cached per week, so every window (list view, calendar grid, home rows) reuses the same data
/// and fetches only the weeks it shows.
fn week_key(user_id: i32, week: i64) -> String {
    format!("schedule:anilist:{user_id}:week:{week}")
}

fn week_of(ts: i64) -> i64 {
    (ts - WEEK_ORIGIN).div_euclid(WEEK)
}

fn week_start(week: i64) -> i64 {
    WEEK_ORIGIN + week * WEEK
}

async fn cached_week(pool: &SqlitePool, user_id: i32, week: i64) -> CoreResult<Option<Vec<AiringEntryEnriched>>> {
    CacheRepository::get(pool, &week_key(user_id, week)).await?
        .map(|v| serde_json::from_value(v)
            .map_err(|e| core_err!(Internal, "error.schedule.cache_deserialize_failed", e)))
        .transpose()
}

/// The cached weeks of `weeks`, and the ones that are not cached.
async fn cached_weeks(
    pool: &SqlitePool,
    user_id: i32,
    weeks: std::ops::RangeInclusive<i64>,
) -> CoreResult<(Vec<Vec<AiringEntryEnriched>>, Vec<i64>)> {
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for week in weeks {
        match cached_week(pool, user_id, week).await? {
            Some(entries) => found.push(entries),
            None => missing.push(week),
        }
    }
    Ok((found, missing))
}

pub struct ScheduleService;

impl ScheduleService {
    #[instrument(skip(state))]
    pub async fn get_schedule(
        state: Arc<AppState>,
        user_id: i32,
        window: ScheduleWindow,
    ) -> CoreResult<Vec<AiringEntryEnriched>> {
        let pool = state.pool();
        let now = Utc::now().timestamp();
        let from_ts = now - window.days_back  * 86_400;
        let to_ts   = now + window.days_ahead * 86_400;
        let weeks = week_of(from_ts)..=week_of(to_ts);

        let (mut by_week, mut missing) = cached_weeks(pool, user_id, weeks.clone()).await?;
        if !missing.is_empty() {
            let _guard = FETCH_LOCK.lock().await;
            (by_week, missing) = cached_weeks(pool, user_id, weeks).await?;

            // Neighbouring weeks go in one request: AniList pages hold 50 episodes, and a week is a few pages.
            let mut run_start = 0;
            for i in 1..=missing.len() {
                if i == missing.len() || missing[i] != missing[i - 1] + 1 {
                    by_week.extend(Self::fetch_weeks(&state, user_id, missing[run_start], missing[i - 1], now).await?);
                    run_start = i;
                }
            }
        }

        let mut entries: Vec<_> = by_week.into_iter()
            .flatten()
            .filter(|e| e.airing_at >= from_ts && e.airing_at <= to_ts)
            .collect();
        entries.sort_by_key(|e| e.airing_at);
        Ok(entries)
    }

    /// Fetches weeks `first..=last` and caches each one, empty weeks included.
    async fn fetch_weeks(
        state: &Arc<AppState>,
        user_id: i32,
        first: i64,
        last: i64,
        now: i64,
    ) -> CoreResult<Vec<Vec<AiringEntryEnriched>>> {
        let pool = state.pool();
        let start = week_start(first);
        let end   = week_start(last + 1);
        debug!(first, last, "Schedule cache miss, fetching from AniList");

        let provider = state
            .tracker_registry
            .get("anilist")
            .ok_or_else(|| CoreError::Internal("error.tracker.anilist_not_registered".into()))?;

        // AniList's bounds are exclusive.
        let episodes = provider.fetch_airing_schedule(start - 1, end).await?;

        let medias: Vec<_> = episodes.iter().filter_map(|e| e.media.as_ref()).collect();
        let cid_by_tracker_id = ImportService::ensure_imported(pool, "anilist", &medias).await?;

        let cids: Vec<&str> = cid_by_tracker_id.values().map(String::as_str).collect();
        let contents = ContentRepository::get_full_contents(pool, &cids, FullContentParts::ALL).await?;

        let mut weeks: Vec<Vec<AiringEntryEnriched>> = vec![Vec::new(); (last - first + 1) as usize];
        for episode in episodes {
            let Some(media) = episode.media else { continue };
            let Some(full_content) = cid_by_tracker_id.get(&media.tracker_id).and_then(|cid| contents.get(cid)) else {
                continue;
            };
            let Some(bucket) = weeks.get_mut((week_of(episode.airing_at) - first) as usize) else { continue };
            bucket.push(AiringEntryEnriched {
                tracker_id: media.tracker_id,
                episode: episode.episode,
                airing_at: episode.airing_at,
                full_content: full_content.clone(),
            });
        }

        info!(count = weeks.iter().map(Vec::len).sum::<usize>(), weeks = weeks.len(), "Fetched airing schedule from AniList");

        for (week, entries) in (first..).zip(&weeks) {
            let ttl = if week_start(week + 1) <= now { PAST_WEEK_CACHE_TTL } else { SCHEDULE_CACHE_TTL };
            CacheRepository::set(
                pool, &week_key(user_id, week), "anilist", "airing_schedule",
                &serde_json::to_value(entries)
                    .map_err(|e| core_err!(Internal, "error.schedule.cache_serialize_failed", e))?,
                ttl,
            ).await?;
        }

        Ok(weeks)
    }
}
