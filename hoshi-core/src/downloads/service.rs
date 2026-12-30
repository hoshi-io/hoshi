use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use tracing::{error, info, warn};

use crate::content::repositories::content::{ContentRepository, FullContentParts};
use crate::content::services::extensions::ExtensionService;
use crate::downloads::files;
use crate::downloads::queue::DownloadQueue;
use crate::downloads::repository::{DownloadRepository, ItemDir};
use crate::downloads::types::{
    DownloadEvent, DownloadItem, DownloadQueueState, DownloadStatus, DownloadTally, DownloadTitle, EnqueueResult,
    EpisodeToSave, FinishedDownloads, QueueSummary, SavedTitle, TorrentToSave,
};
use crate::error::{CoreError, CoreResult};
use crate::extensions::types::{CachedContentItems, Chapter, ContentItems, Page, PlayContentResult};
use crate::proxy::ProxyResponse;
use crate::state::AppState;
use crate::torrent::handle::magnet_key;
use crate::torrent::repository::TorrentRepository;

/// Chapters and episodes kept on disk to read and watch without internet.
/// Each profile sees only what it saved; the files are shared between them.
pub struct DownloadService;

impl DownloadService {
    /// `item_ids` are ids of the extension's chapter list. They download in reading order.
    pub async fn enqueue(
        state: &Arc<AppState>,
        user_id: i32,
        cid: &str,
        ext_name: &str,
        item_ids: &[String],
    ) -> CoreResult<EnqueueResult> {
        let ContentItems::Chapters(list) = ExtensionService::get_content_items(state, cid, ext_name).await? else {
            return Err(CoreError::BadRequest("error.download.unsupported".into()));
        };
        let list = CachedContentItems::Chapters(list);
        let list_json = serde_json::to_string(&list)?;
        let CachedContentItems::Chapters(list) = &list else { unreachable!() };

        let mut chapters: Vec<&Chapter> = list.iter().filter(|c| item_ids.contains(&c.id)).collect();
        if chapters.is_empty() {
            return Err(CoreError::NotFound("error.content.item_number_not_found".into()));
        }
        chapters.sort_by(|a, b| a.number.total_cmp(&b.number));

        let queued = DownloadRepository::enqueue(&state.pool, user_id, cid, ext_name, &list_json, &chapters).await?;
        info!(cid = %cid, ext = %ext_name, queued, asked = item_ids.len(), "Chapters queued for download");
        Self::changed();
        Ok(EnqueueResult { queued, skipped: chapters.len() - queued })
    }

    /// They download in order. Ones already saved, from any torrent, are skipped.
    pub async fn enqueue_episodes(
        state: &Arc<AppState>,
        user_id: i32,
        cid: &str,
        torrent: &TorrentToSave,
        mut episodes: Vec<EpisodeToSave>,
    ) -> CoreResult<EnqueueResult> {
        let hash = magnet_key(&torrent.magnet)
            .ok_or_else(|| CoreError::BadRequest("error.torrent.invalid_magnet".into()))?;
        episodes.sort_by_key(|e| e.number);
        let Some(first) = episodes.first() else {
            return Err(CoreError::BadRequest("error.torrent.episode_not_in_torrent".into()));
        };

        let (queued, gone) = DownloadRepository::enqueue_episodes(
            &state.pool, user_id, cid, &torrent.ext_name, &torrent.magnet, &hash, &episodes,
        ).await?;
        // Like after playing it: next time this show starts from the same torrent.
        if let Err(e) = TorrentRepository::save(
            &state.pool, user_id, cid, &torrent.ext_name, first.number, &torrent.content_id, &torrent.title,
            &torrent.magnet, torrent.is_pack,
        ).await {
            warn!(cid = %cid, error = ?e, "Failed to save the torrent choice");
        }
        info!(cid = %cid, ext = %torrent.ext_name, queued, asked = episodes.len(), "Episodes queued for download");
        DownloadQueue::keep_torrents(state).await;
        Self::delete_files(state, gone).await;
        Ok(EnqueueResult { queued, skipped: episodes.len() - queued })
    }

    /// The episode a torrent session is playing: same torrent, same file.
    pub async fn enqueue_watched(
        state: &Arc<AppState>,
        user_id: i32,
        cid: &str,
        ext_name: &str,
        session_id: &str,
        number: u32,
        title: String,
    ) -> CoreResult<EnqueueResult> {
        let not_found = || CoreError::NotFound("error.torrent.episode_not_in_torrent".into());
        let file = state.torrent.streamed_file(session_id).ok_or_else(not_found)?;
        // Written when it started playing.
        let choice = TorrentRepository::find(&state.pool, user_id, cid, ext_name, number).await?
            .filter(|c| c.exact)
            .ok_or_else(not_found)?;
        let torrent = TorrentToSave {
            ext_name: ext_name.to_owned(),
            content_id: choice.torrent_id,
            title: choice.title,
            magnet: choice.magnet,
            is_pack: choice.is_pack,
        };
        let episode = EpisodeToSave {
            number,
            title,
            file_index: file.index,
            file_path: file.path,
            size_bytes: file.len as i64,
        };
        Self::enqueue_episodes(state, user_id, cid, &torrent, vec![episode]).await
    }

    /// `ids: None` = everything of this profile. Same for `resume` and `retry`.
    pub async fn pause(state: &AppState, user_id: i32, ids: Option<&[i64]>) -> CoreResult<()> {
        DownloadRepository::pause(&state.pool, user_id, ids).await?;
        Self::changed();
        Ok(())
    }

    pub async fn resume(state: &AppState, user_id: i32, ids: Option<&[i64]>) -> CoreResult<()> {
        DownloadRepository::resume(&state.pool, user_id, ids).await?;
        Self::changed();
        Ok(())
    }

    pub async fn retry(state: &AppState, user_id: i32, ids: Option<&[i64]>) -> CoreResult<()> {
        DownloadRepository::retry(&state.pool, user_id, ids).await?;
        Self::changed();
        Ok(())
    }

    /// Cancels what is queued and deletes what is saved.
    pub async fn remove(state: &AppState, user_id: i32, ids: &[i64]) -> CoreResult<()> {
        let gone = DownloadRepository::remove(&state.pool, user_id, ids).await?;
        DownloadQueue::keep_torrents(state).await;
        Self::delete_files(state, gone).await;
        Ok(())
    }

    /// Cancels what is downloading or queued. Paused and failed ones stay.
    pub async fn cancel_all(state: &AppState, user_id: i32) -> CoreResult<()> {
        let ids: Vec<i64> = DownloadRepository::queue(&state.pool, user_id).await?.into_iter()
            .filter(|i| matches!(i.status, DownloadStatus::Downloading | DownloadStatus::Queued))
            .map(|i| i.id)
            .collect();
        Self::remove(state, user_id, &ids).await
    }

    /// After deleting a profile: what only it had saved goes with it.
    pub async fn remove_unowned(state: &AppState) {
        match DownloadRepository::remove_unowned(&state.pool).await {
            Ok(gone) => {
                DownloadQueue::keep_torrents(state).await;
                Self::delete_files(state, gone).await;
            }
            Err(e) => error!(error = ?e, "Failed to remove downloads without a profile"),
        }
    }

    async fn delete_files(state: &AppState, gone: Vec<ItemDir>) {
        if !gone.is_empty() {
            DownloadQueue::remove_files(state, gone).await;
        }
        Self::changed();
    }

    fn changed() {
        DownloadQueue::emit(DownloadEvent::Changed);
        DownloadQueue::wake();
    }

    pub async fn queue(state: &AppState, user_id: i32) -> CoreResult<DownloadQueueState> {
        let items = DownloadRepository::queue(&state.pool, user_id).await?;
        let titles = Self::titles(state, items.iter().map(|i| i.cid.as_str())).await?;
        Ok(DownloadQueueState { waiting: DownloadQueue::waiting(), titles, items })
    }

    pub async fn summary(state: &AppState, user_id: i32) -> CoreResult<QueueSummary> {
        let (left, paused) = DownloadRepository::count_unfinished(&state.pool, user_id).await?;
        let current = DownloadRepository::current(&state.pool, user_id).await?;
        let title = match &current {
            Some(item) => Self::titles(state, std::iter::once(item.cid.as_str())).await?.remove(&item.cid),
            None => None,
        };
        Ok(QueueSummary { current, title, left, paused })
    }

    /// How everything that ended since then (in seconds) went.
    pub async fn tally(state: &AppState, user_id: i32, since: i64) -> CoreResult<DownloadTally> {
        DownloadRepository::tally(&state.pool, user_id, since).await
    }

    /// Titles with something saved, most recent first.
    pub async fn saved(state: &AppState, user_id: i32) -> CoreResult<Vec<SavedTitle>> {
        let rows = DownloadRepository::saved(&state.pool, user_id).await?;
        let mut titles = Self::titles(state, rows.iter().map(|r| r.cid.as_str())).await?;

        let mut saved = Vec::with_capacity(rows.len());
        for row in rows {
            let Some(title) = titles.remove(&row.cid) else { continue };
            let saved_cover = DownloadRepository::dir(&state.pool, row.any_id).await?
                .and_then(|dir| files::cover(&state.paths.downloads, &dir.folder))
                .and_then(|path| Some(files::saved_url(row.any_id, path.file_name()?.to_str()?)));
            saved.push(SavedTitle {
                title,
                saved_cover,
                item_count: row.item_count,
                size_bytes: row.size_bytes,
                last_saved_at: row.last_saved_at,
            });
        }
        Ok(saved)
    }

    pub async fn finished(state: &AppState, user_id: i32) -> CoreResult<FinishedDownloads> {
        let rows = DownloadRepository::finished(&state.pool, user_id).await?;
        Ok(FinishedDownloads {
            size_bytes: rows.iter().map(|(_, size)| size).sum(),
            ids: rows.into_iter().map(|(id, _)| id).collect(),
        })
    }

    /// Chapters or episodes of one title: saved, queued and failed.
    pub async fn items(state: &AppState, user_id: i32, cid: &str) -> CoreResult<Vec<DownloadItem>> {
        DownloadRepository::items(&state.pool, user_id, cid).await
    }

    async fn titles(state: &AppState, cids: impl Iterator<Item = &str>) -> CoreResult<HashMap<String, DownloadTitle>> {
        let cids: Vec<&str> = cids.collect();
        let contents = ContentRepository::get_full_contents(&state.pool, &cids, FullContentParts::SUMMARY).await?;
        Ok(contents.into_iter()
            .map(|(cid, full)| {
                let meta = full.primary_metadata();
                let title = DownloadTitle {
                    title: meta.map(|m| m.title.clone()).unwrap_or_default(),
                    title_i18n: meta.map(|m| m.title_i18n.clone()).unwrap_or_default(),
                    cover_image: meta.and_then(|m| m.cover_image.clone()),
                    nsfw: full.content.nsfw,
                    content_type: full.content.content_type,
                    cid: cid.clone(),
                };
                (cid, title)
            })
            .collect())
    }

    /// The chapter from disk, if it's saved. Its images have `saved://` links for the image proxy.
    pub async fn open(
        state: &AppState,
        cid: &str,
        ext_name: &str,
        number: f64,
        item_id: Option<&str>,
    ) -> Option<PlayContentResult> {
        let (item, total) = match DownloadRepository::find_saved(&state.pool, cid, ext_name, number, item_id).await {
            Ok(found) => found?,
            Err(e) => {
                warn!(cid = %cid, error = ?e, "Failed to look for a saved chapter");
                return None;
            }
        };

        let dir = files::item_dir(&state.paths.downloads, &item);
        let images = files::numbered(&dir);
        if let Ok(html) = tokio::fs::read_to_string(dir.join(files::NOVEL_FILE)).await {
            return Some(PlayContentResult::Novel(files::localize_novel(&html, item.id, &images)));
        }
        if !images.is_empty() && images.len() as i64 == total {
            let pages = images.into_iter()
                .map(|(number, file)| Page {
                    url: files::saved_url(item.id, &file.name),
                    index: Some((number - 1) as f64),
                    headers: None,
                })
                .collect();
            return Some(PlayContentResult::Reader(pages));
        }

        warn!(id = item.id, cid = %cid, found = images.len(), total, "Saved chapter is missing files");
        if let Err(e) = DownloadRepository::mark_broken(&state.pool, item.id, "error.download.files_missing").await {
            warn!(id = item.id, error = ?e, "Failed to mark the saved chapter as broken");
        }
        Self::changed();
        None
    }

    /// The file behind the `saved://` link of an episode, for the player. None if `url` isn't one.
    pub async fn video_path(state: &AppState, url: &str) -> Option<CoreResult<PathBuf>> {
        files::is_saved_url(url).then_some(())?;
        Some(Self::find_video(state, url).await)
    }

    async fn find_video(state: &AppState, url: &str) -> CoreResult<PathBuf> {
        const MISSING: &str = "error.download.video_missing";
        let not_found = || CoreError::NotFound(MISSING.into());
        let (id, _) = files::parse_saved_url(url).ok_or_else(not_found)?;
        let item = DownloadRepository::dir(&state.pool, id).await?.ok_or_else(not_found)?;
        if let Some(path) = files::video(&files::item_dir(&state.paths.downloads, &item)) {
            return Ok(path);
        }
        warn!(id, "Saved episode is missing its file");
        DownloadRepository::mark_broken(&state.pool, id, MISSING).await?;
        Self::changed();
        Err(not_found())
    }

    /// Chapter list kept with the downloads, for when the extension can't be reached.
    pub async fn chapter_list(state: &AppState, cid: &str, ext_name: &str) -> Option<ContentItems> {
        let json = DownloadRepository::chapter_list(&state.pool, cid, ext_name).await.ok()??;
        serde_json::from_str::<CachedContentItems>(&json).ok().map(Into::into)
    }

    /// Keeps that list up to date. Does nothing for titles without downloads.
    pub async fn refresh_chapter_list(state: &AppState, cid: &str, ext_name: &str, items: &CachedContentItems) {
        let Ok(json) = serde_json::to_string(items) else { return };
        if let Err(e) = DownloadRepository::update_chapter_list(&state.pool, cid, ext_name, &json).await {
            warn!(cid = %cid, ext = %ext_name, error = ?e, "Failed to update the saved chapter list");
        }
    }

    /// Reads a `saved://` link. None if `url` isn't one.
    pub async fn read_saved(state: &AppState, url: &str) -> Option<CoreResult<ProxyResponse>> {
        files::is_saved_url(url).then_some(())?;
        Some(Self::read_file(state, url).await)
    }

    async fn read_file(state: &AppState, url: &str) -> CoreResult<ProxyResponse> {
        let not_found = || CoreError::NotFound("error.download.files_missing".into());
        let (id, name) = files::parse_saved_url(url).ok_or_else(not_found)?;
        let item = DownloadRepository::dir(&state.pool, id).await?.ok_or_else(not_found)?;

        let root = &state.paths.downloads;
        let path = if name.starts_with("cover.") {
            root.join(&item.folder).join(name)
        } else {
            files::item_dir(root, &item).join(name)
        };
        let body = tokio::fs::read(path).await.map_err(|_| not_found())?;
        Ok(ProxyResponse { status: 200, content_type: files::content_type(name).to_string(), body })
    }
}
