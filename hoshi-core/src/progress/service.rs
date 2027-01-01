use std::collections::HashMap;
use sqlx::SqlitePool;
use tracing::{debug, instrument};
use crate::content::models::{ContentType, ContentUnit, EpisodeData, FullContent, Status};
use crate::content::repositories::content::{ContentRepository, FullContentParts};
use crate::error::CoreResult;
use crate::progress::repository::ProgressRepository;
use crate::progress::types::{
    AnimeProgress, ChapterProgress, ContentProgressResponse, ContinueItem, ContinueWatchingResponse,
    ProgressResponse, UpdateAnimeProgressBody, UpdateChapterProgressBody,
};
use crate::state::AppState;

pub struct ProgressService;

impl ProgressService {
    #[instrument(skip(state))]
    pub async fn update_anime_progress(
        state: &AppState,
        user_id: i32,
        mut body: UpdateAnimeProgressBody,
    ) -> CoreResult<ProgressResponse> {
        // It can be merged into another while it plays.
        body.cid = ContentRepository::current_cid(state.pool(), &body.cid).await?;
        ProgressRepository::upsert_anime(state.pool(), user_id, &body).await?;

        debug!(cid = %body.cid, episode = body.episode, "Anime progress saved successfully");

        Ok(ProgressResponse { success: true })
    }

    #[instrument(skip(state))]
    pub async fn update_chapter_progress(
        state: &AppState,
        user_id: i32,
        mut body: UpdateChapterProgressBody,
    ) -> CoreResult<ProgressResponse> {
        body.cid = ContentRepository::current_cid(state.pool(), &body.cid).await?;
        ProgressRepository::upsert_chapter(state.pool(), user_id, &body).await?;

        debug!(cid = %body.cid, chapter = body.chapter, "Chapter progress saved successfully");

        Ok(ProgressResponse { success: true })
    }

    /// Up to `limit` of each type, so reading a lot doesn't hide what's being watched.
    #[instrument(skip(state))]
    pub async fn get_continue_watching(
        state: &AppState,
        user_id: i32,
        limit: Option<i64>,
    ) -> CoreResult<ContinueWatchingResponse> {
        let limit = limit.unwrap_or(20).max(1) as usize;
        Ok(ContinueWatchingResponse { items: Self::continue_items(state.pool(), user_id, limit).await? })
    }

    pub async fn continue_items(pool: &SqlitePool, user_id: i32, limit: usize) -> CoreResult<Vec<ContinueItem>> {
        let anime = ProgressRepository::latest_anime_per_cid(pool, user_id).await?;
        let mut items = Self::first_cards(pool, anime, limit, |r| &r.cid, Self::anime_card).await?;
        for content_type in [ContentType::Manga, ContentType::Novel] {
            let chapters = ProgressRepository::latest_chapter_per_cid(pool, user_id, &content_type).await?;
            items.extend(Self::first_cards(pool, chapters, limit, |r| &r.cid, Self::chapter_card).await?);
        }
        items.sort_by(|a, b| b.last_accessed.cmp(&a.last_accessed));
        Ok(items)
    }

    /// The first `limit` rows that have something to continue: finished titles don't take a place.
    async fn first_cards<R>(
        pool: &SqlitePool,
        rows: Vec<R>,
        limit: usize,
        cid: fn(&R) -> &str,
        card: fn(R, Option<FullContent>) -> Option<ContinueItem>,
    ) -> CoreResult<Vec<ContinueItem>> {
        let mut cards = Vec::new();
        let mut rows = rows.into_iter();
        while cards.len() < limit {
            let page: Vec<R> = rows.by_ref().take(limit).collect();
            if page.is_empty() {
                break;
            }
            let cids: Vec<&str> = page.iter().map(cid).collect();
            let parts = FullContentParts { relations: false, units: true };
            let mut contents = ContentRepository::get_full_contents(pool, &cids, parts).await?;
            cards.extend(page.into_iter().filter_map(|row| {
                let full = contents.remove(cid(&row));
                card(row, full)
            }));
        }
        cards.truncate(limit);
        Ok(cards)
    }

    fn anime_card(row: AnimeProgress, full: Option<FullContent>) -> Option<ContinueItem> {
        let ended = row.ended();
        let episode = if ended { row.episode + 1 } else { row.episode };
        // Finished the last episode: nothing left to continue.
        if ended && !full.as_ref().is_some_and(|f| Self::has_episode(f, episode)) {
            return None;
        }
        let (title, cover_image, title_i18n, nsfw, units, _) = Self::summary(full);
        Some(ContinueItem {
            cid: row.cid,
            content_type: "anime".into(),
            title,
            title_i18n,
            cover_image,
            nsfw,
            episode: Some(episode),
            timestamp_seconds: Some(if ended { 0 } else { row.timestamp_seconds }),
            episode_duration_seconds: if ended { None } else { row.episode_duration_seconds },
            chapter: None,
            unit: units.into_iter().find(|u| u.unit_number == episode as f64),
            extension: row.extension,
            next_chapter: false,
            last_accessed: row.last_accessed,
        })
    }

    /// Not every title has an episode list; the trackers' count decides for those.
    fn has_episode(full: &FullContent, episode: i32) -> bool {
        if !full.content_units.is_empty() {
            return full.content_units.iter().any(|u| u.unit_number == episode as f64);
        }
        match Self::total(full) {
            Some(total) => episode as f64 <= total,
            None => full.metadata.iter().any(|m| matches!(m.status, Some(Status::Ongoing))),
        }
    }

    fn total(full: &FullContent) -> Option<f64> {
        full.primary_metadata().and_then(|m| match m.eps_or_chapters {
            EpisodeData::Count(n) if n > 0 => Some(n as f64),
            _ => None,
        })
    }

    fn chapter_card(row: ChapterProgress, full: Option<FullContent>) -> Option<ContinueItem> {
        // Finished the last chapter: nothing left to continue.
        if row.completed && full.as_ref().and_then(Self::total).is_some_and(|t| row.chapter >= t) {
            return None;
        }
        let (title, cover_image, title_i18n, nsfw, units, content_type) = Self::summary(full);
        Some(ContinueItem {
            cid: row.cid,
            content_type,
            title,
            title_i18n,
            cover_image,
            nsfw,
            episode: None,
            timestamp_seconds: None,
            episode_duration_seconds: None,
            chapter: Some(row.chapter),
            unit: units.into_iter().find(|u| (u.unit_number - row.chapter).abs() < 1e-6),
            extension: row.extension,
            next_chapter: row.completed,
            last_accessed: row.last_accessed,
        })
    }

    /// (title, cover, title_i18n, nsfw, units, content_type) with "Unknown" fallbacks.
    fn summary(
        full: Option<FullContent>,
    ) -> (String, Option<String>, HashMap<String, String>, bool, Vec<ContentUnit>, String) {
        match full {
            Some(f) => {
                let primary = f.primary_metadata();
                let title = primary.map(|m| m.title.clone()).unwrap_or_else(|| "Unknown".into());
                let cover_image = primary.and_then(|m| m.cover_image.clone());
                let title_i18n = primary.map(|m| m.title_i18n.clone()).unwrap_or_default();
                let content_type = f.content.content_type.as_str().to_string();
                let nsfw = f.content.nsfw || primary.is_some_and(|m| {
                    m.genres.iter().any(|g| g.eq_ignore_ascii_case("hentai") || g.eq_ignore_ascii_case("adult"))
                });
                (title, cover_image, title_i18n, nsfw, f.content_units, content_type)
            }
            None => ("Unknown".into(), None, HashMap::new(), false, vec![], "unknown".into()),
        }
    }

    #[instrument(skip(state))]
    pub async fn get_content_progress(
        state: &AppState,
        user_id: i32,
        cid: String,
    ) -> CoreResult<ContentProgressResponse> {
        let cid = ContentRepository::current_cid(state.pool(), &cid).await?;
        let (anime_progress, chapter_progress) =
            ProgressRepository::get_progress_for_cid(state.pool(), user_id, &cid).await?;
        let last_extension =
            ProgressRepository::last_extension_for_cid(state.pool(), user_id, &cid).await?;

        Ok(ContentProgressResponse {
            cid,
            anime_progress,
            chapter_progress,
            last_extension,
        })
    }
}
