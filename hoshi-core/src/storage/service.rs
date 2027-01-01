use std::collections::HashMap;
use std::path::Path;

use crate::content::repositories::content::ContentRepository;
use crate::downloads::repository::DownloadRepository;
use crate::downloads::DownloadQueue;
use crate::error::CoreResult;
use crate::state::AppState;
use crate::storage::disk;
use crate::storage::types::{
    CacheClearResult, CacheDeleteResult, CacheEntry, CacheUsage, SavedStats, StorageStats,
};
use crate::torrent::repository::TorrentRepository;

/// What the app keeps on disk. Torrents are the only cache with limits, so its
/// operations go through their handle, which knows what is in use.
pub struct StorageService;

impl StorageService {
    pub async fn stats(state: &AppState, user_id: Option<i32>) -> CoreResult<StorageStats> {
        let cache = state.torrent.cache_stats().await?;
        let (used_bytes, item_count) = DownloadRepository::totals(&state.pool).await?;
        let other_profiles_bytes = match user_id {
            Some(id) => DownloadRepository::others_size(&state.pool, id).await?,
            None => 0,
        };
        let base = &state.paths.base_dir;
        Ok(StorageStats {
            free_bytes: disk::free_space(base)?,
            total_bytes: disk::total_space(base)?,
            cache,
            saved: SavedStats { used_bytes, item_count, other_profiles_bytes },
        })
    }

    /// With a user, each entry also lists the shows and episodes it played for them.
    pub async fn list_cache(state: &AppState, user_id: Option<i32>) -> CoreResult<Vec<CacheEntry>> {
        let mut entries = state.torrent.list_cache().await?;

        let Some(user_id) = user_id else { return Ok(entries) };
        let usages = TorrentRepository::usages(&state.pool, user_id).await.unwrap_or_default();
        let mut titles: HashMap<String, String> = HashMap::new();
        for entry in &mut entries {
            let mut by_cid: Vec<CacheUsage> = Vec::new();
            for (_, cid, ep) in usages.iter().filter(|(hash, _, _)| *hash == entry.key) {
                match by_cid.iter_mut().find(|u| &u.cid == cid) {
                    Some(u) => u.episodes.push(*ep),
                    None => by_cid.push(CacheUsage { cid: cid.clone(), title: String::new(), episodes: vec![*ep] }),
                }
            }
            for usage in &mut by_cid {
                if !titles.contains_key(&usage.cid) {
                    let title = ContentRepository::get_full_content(&state.pool, &usage.cid).await.ok().flatten()
                        .and_then(|fc| fc.primary_metadata().map(|m| m.title.clone()))
                        .unwrap_or_default();
                    titles.insert(usage.cid.clone(), title);
                }
                usage.title = titles[&usage.cid].clone();
            }
            entry.used_by = by_cid;
        }
        Ok(entries)
    }

    pub async fn delete_cache_entry(state: &AppState, key: &str) -> CoreResult<CacheDeleteResult> {
        DownloadQueue::note_torrents(state).await;
        let freed_bytes = state.torrent.delete_cache_entry(key).await?;
        Ok(CacheDeleteResult { freed_bytes })
    }

    pub async fn clear_cache(state: &AppState) -> CoreResult<CacheClearResult> {
        DownloadQueue::note_torrents(state).await;
        state.torrent.clear_cache().await
    }

    pub fn cache_dir(state: &AppState) -> &Path {
        state.torrent.cache_dir()
    }
}
