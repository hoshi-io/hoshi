use std::collections::HashMap;
use tracing::{debug, instrument};
use crate::content::models::{ContentUnit, EpisodeData, FullContent};
use crate::content::repositories::content::{ContentRepository, FullContentParts};
use crate::error::CoreResult;
use crate::progress::repository::ProgressRepository;
use crate::progress::types::{
    ContentProgressResponse, ContinueItem, ContinueWatchingResponse,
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

    #[instrument(skip(state))]
    pub async fn get_continue_watching(
        state: &AppState,
        user_id: i32,
        limit: Option<i64>,
    ) -> CoreResult<ContinueWatchingResponse> {
        let limit = limit.unwrap_or(20);
        let pool = state.pool();

        let anime_rows = ProgressRepository::get_latest_anime_per_cid(pool, user_id, limit).await?;
        let chapter_rows = ProgressRepository::get_latest_chapter_per_cid(pool, user_id, limit).await?;

        let cids: Vec<&str> = anime_rows.iter().map(|r| r.cid.as_str())
            .chain(chapter_rows.iter().map(|r| r.cid.as_str()))
            .collect();
        let mut contents = ContentRepository::get_full_contents(
            pool, &cids, FullContentParts { relations: false, units: true },
        ).await?;

        let mut items: Vec<ContinueItem> = Vec::new();

        for row in anime_rows {
            let (title, cover_image, title_i18n, nsfw, units, _) = Self::summary(contents.remove(&row.cid));

            let display_episode = if row.completed { row.episode + 1 } else { row.episode };
            let unit = units.into_iter().find(|u| u.unit_number == display_episode as f64);

            // Finished the last episode: nothing left to continue.
            if row.completed && unit.is_none() {
                continue;
            }

            items.push(ContinueItem {
                cid: row.cid,
                content_type: "anime".into(),
                title,
                title_i18n,
                cover_image,
                nsfw,
                episode: Some(display_episode),
                timestamp_seconds: Some(if row.completed { 0 } else { row.timestamp_seconds }),
                episode_duration_seconds: if row.completed { None } else { row.episode_duration_seconds },
                chapter: None,
                unit,
                extension: row.extension,
                next_chapter: false,
                last_accessed: row.last_accessed,
            });
        }

        for row in chapter_rows {
            if items.iter().any(|i| i.cid == row.cid) {
                continue;
            }

            let full = contents.remove(&row.cid);
            let total = full.as_ref()
                .and_then(|f| f.primary_metadata())
                .and_then(|m| match m.eps_or_chapters {
                    EpisodeData::Count(n) if n > 0 => Some(n as f64),
                    _ => None,
                });
            // Finished the last chapter: nothing left to continue.
            if row.completed && total.is_some_and(|t| row.chapter >= t) {
                continue;
            }

            let (title, cover_image, title_i18n, nsfw, units, content_type) = Self::summary(full);
            let unit = units.into_iter().find(|u| (u.unit_number - row.chapter).abs() < 1e-6);

            items.push(ContinueItem {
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
                unit,
                extension: row.extension,
                next_chapter: row.completed,
                last_accessed: row.last_accessed,
            });
        }

        items.sort_by(|a, b| b.last_accessed.cmp(&a.last_accessed));
        items.truncate(limit as usize);

        Ok(ContinueWatchingResponse { items })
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