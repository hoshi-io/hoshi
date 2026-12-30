//! Episodes saved for offline watching. They download inside the torrent's cache folder, next to
//! whatever is being streamed from it, and the finished file moves out as a plain video.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use librqbit::dht::Id20;
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, TorrentStatsState};
use tracing::{info, warn};

use crate::core_err;
use crate::error::CoreResult;
use crate::storage::{cache, disk};
use crate::torrent::handle::{magnet_key, torrent_files, TorrentHandle, METADATA_TIMEOUT};
use crate::torrent::parser::files::TorrentFile;
use crate::torrent::types::{SavingStats, StreamSession};

/// Everything already on disk is checked first, which takes a while for a big pack on a phone.
const CHECK_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const MAX_RESOLVED: usize = 32;
/// Files share pieces with their neighbours, so saving one also brings a bit of those.
const LEFTOVERS: u64 = 32 * 1024 * 1024;

/// A magnet's contents, so listing a pack and then saving from it asks the peers only once.
#[derive(Clone)]
pub(super) struct ResolvedTorrent {
    torrent: Vec<u8>,
    peers: Vec<SocketAddr>,
    files: Vec<TorrentFile>,
}

impl TorrentHandle {
    /// Files of a torrent, without downloading any.
    pub async fn files(&self, magnet: &str) -> CoreResult<Vec<TorrentFile>> {
        let dir = magnet_key(magnet).ok_or_else(|| core_err!(BadRequest, "error.torrent.invalid_magnet"))?;
        Ok(self.resolve(magnet, &dir).await?.files)
    }

    async fn resolve(&self, magnet: &str, dir: &str) -> CoreResult<ResolvedTorrent> {
        if let Some(known) = self.0.resolved.get(dir) {
            return Ok(known.clone());
        }
        let session = self.ensure_session().await?;
        let resolved = if let Some(torrent) = managed(session, dir) {
            ResolvedTorrent {
                torrent: torrent
                    .with_metadata(|m| m.torrent_bytes.to_vec())
                    .map_err(|e| core_err!(Internal, "error.torrent.metadata_resolve_failed", e))?,
                peers: Vec::new(),
                files: torrent_files(&torrent)?,
            }
        } else {
            let response = tokio::time::timeout(
                METADATA_TIMEOUT,
                session.add_torrent(
                    AddTorrent::from_url(magnet),
                    Some(AddTorrentOptions {
                        list_only: true,
                        output_folder: Some(self.0.data_dir.join(dir).to_string_lossy().into_owned()),
                        ..Default::default()
                    }),
                ),
            )
                .await
                .map_err(|_| core_err!(BadRequest, "error.torrent.metadata_timeout"))?
                .map_err(|e| core_err!(Internal, "error.torrent.add_failed", e))?;
            let AddTorrentResponse::ListOnly(list) = response else {
                return Err(core_err!(Internal, "error.torrent.add_failed_no_handle"));
            };
            ResolvedTorrent {
                files: list.info.iter_file_details().enumerate()
                    .map(|(i, f)| TorrentFile::new(i, &f.filename.to_pathbuf(), f.len))
                    .collect(),
                torrent: list.torrent_bytes.to_vec(),
                peers: list.seen_peers,
            }
        };
        if self.0.resolved.len() >= MAX_RESOLVED {
            self.0.resolved.clear();
        }
        self.0.resolved.insert(dir.to_owned(), resolved.clone());
        Ok(resolved)
    }

    /// The file a session is playing.
    pub fn streamed_file(&self, session_id: &str) -> Option<TorrentFile> {
        let (torrent, index) = self.0.streams.get(session_id).map(|s| (s.torrent.clone(), s.file_index))?;
        torrent_files(&torrent).ok()?.into_iter().nth(index)
    }

    /// Downloads one file of the torrent. Returns once it's running; `end_saving` must follow,
    /// also after an error or if this was cancelled halfway.
    pub async fn start_saving(&self, id: i64, magnet: &str, file_index: usize) -> CoreResult<()> {
        let dir = magnet_key(magnet).ok_or_else(|| core_err!(BadRequest, "error.torrent.invalid_magnet"))?;
        let resolved = self.resolve(magnet, &dir).await?;
        let file_len = resolved.files.get(file_index)
            .ok_or_else(|| core_err!(BadRequest, "error.torrent.episode_not_in_torrent"))?
            .len;
        let session = self.ensure_session().await?;

        let torrent = {
            let _gate = self.0.gate.lock().await;
            let response = session
                .add_torrent(
                    AddTorrent::from_bytes(resolved.torrent),
                    Some(AddTorrentOptions {
                        output_folder: Some(self.0.data_dir.join(&dir).to_string_lossy().into_owned()),
                        overwrite: true, // continue with what is already on disk
                        paused: true,
                        only_files: Some(vec![file_index]),
                        initial_peers: Some(resolved.peers),
                        ..Default::default()
                    }),
                )
                .await
                .map_err(|e| core_err!(Internal, "error.torrent.add_failed", e))?;
            let (torrent_id, torrent) = match response {
                AddTorrentResponse::Added(id, h) | AddTorrentResponse::AlreadyManaged(id, h) => (id, h),
                _ => return Err(core_err!(Internal, "error.torrent.add_failed_no_handle")),
            };
            self.0.lingering.remove(&torrent_id);
            self.0.saving.insert(
                id,
                StreamSession { torrent: torrent.clone(), torrent_id, dir, file_index, file_len },
            );
            torrent
            // The gate opens here: starting a stream shouldn't wait for the check below.
        };

        tokio::time::timeout(CHECK_TIMEOUT, torrent.wait_until_initialized())
            .await
            .map_err(|_| core_err!(BadRequest, "error.torrent.init_timeout"))?
            .map_err(|e| core_err!(Internal, "error.torrent.metadata_resolve_failed", e))?;

        let _gate = self.0.gate.lock().await;
        session
            .update_only_files(&torrent, &self.selected_files(torrent.id()))
            .await
            .map_err(|e| core_err!(Internal, "error.torrent.add_failed", e))?;
        if torrent.is_paused() {
            session
                .unpause(&torrent)
                .await
                .map_err(|e| core_err!(Internal, "error.torrent.add_failed", e))?;
        }
        Ok(())
    }

    pub fn saving_stats(&self, id: i64) -> Option<SavingStats> {
        let (torrent, file_index, file_len) =
            self.0.saving.get(&id).map(|s| (s.torrent.clone(), s.file_index, s.file_len))?;
        let stats = torrent.stats();
        let bytes = stats.file_progress.get(file_index).copied().unwrap_or(0);
        Some(SavingStats {
            bytes,
            finished: bytes >= file_len && matches!(stats.state, TorrentStatsState::Live | TorrentStatsState::Paused),
            error: stats.error,
            // librqbit's "mbps" is MiB/s despite the name
            bps: stats.live.map_or(0, |l| (l.download_speed.mbps * 1024.0 * 1024.0) as u64),
        })
    }

    /// Moves a finished file out of the cache. Works while it's being streamed: librqbit keeps it
    /// open, and reads by handle.
    pub async fn move_saved(&self, id: i64, dest: &Path) -> CoreResult<()> {
        let source = {
            let s = self.0.saving.get(&id)
                .ok_or_else(|| core_err!(Internal, "error.torrent.add_failed_no_handle"))?;
            let files = torrent_files(&s.torrent)?;
            self.0.data_dir.join(&s.dir).join(&files[s.file_index].path)
        };
        let dest = dest.to_owned();
        tokio::task::spawn_blocking(move || disk::move_file(&source, &dest))
            .await
            .map_err(|e| core_err!(Internal, "error.system.internal", e))??;
        Ok(())
    }

    /// Stops fetching it. What is on disk stays while the episode is still wanted.
    pub async fn end_saving(&self, id: i64) {
        let Some((_, s)) = self.0.saving.remove(&id) else { return };
        let Some(session) = self.0.session.get() else { return };
        {
            let _gate = self.0.gate.lock().await;
            if self.in_use(s.torrent_id) {
                if let Err(e) = session.update_only_files(&s.torrent, &self.selected_files(s.torrent_id)).await {
                    warn!(torrent_id = s.torrent_id, error = ?e, "failed to narrow file selection");
                }
                return;
            }
            if matches!(s.torrent.stats().state, TorrentStatsState::Live) {
                // Paused, not released: the next episode of a pack starts right away.
                let _ = session.pause(&s.torrent).await;
            } else if !matches!(s.torrent.stats().state, TorrentStatsState::Paused) {
                self.release_torrent(s.torrent_id, false).await;
            }
        }
        if !self.is_kept(&s.dir) {
            self.clean_after_saving(&s.dir).await;
        }
    }

    pub(super) fn is_kept(&self, dir: &str) -> bool {
        self.0.kept.read().unwrap().contains_key(dir)
    }

    /// Torrents with episodes still to save (by info-hash) and those episodes' files. The cache
    /// cleanup leaves them alone, and they don't count as cache.
    /// Returns the ones that no longer have any, for `clean_after_saving`.
    pub fn keep(&self, kept: HashMap<String, HashSet<String>>) -> Vec<String> {
        let mut current = self.0.kept.write().unwrap();
        let gone = current.keys().filter(|k| !kept.contains_key(*k)).cloned().collect();
        *current = kept;
        gone
    }

    /// How much of a file is already on disk.
    pub fn partial_size(&self, magnet: &str, file_path: &str) -> u64 {
        let Some(dir) = magnet_key(magnet) else { return 0 };
        let path = self.0.data_dir.join(dir).join(file_path);
        std::fs::metadata(&path).map_or(0, |meta| disk::allocated(&path, &meta))
    }

    /// Drops what saving left of a torrent: other files' borders, or a cancelled episode.
    pub async fn clean_after_saving(&self, dir: &str) {
        let _gate = self.0.gate.lock().await;
        if self.is_kept(dir) {
            return;
        }
        if let Some(torrent) = self.0.session.get().and_then(|s| managed(s, dir)) {
            if self.in_use(torrent.id()) || self.0.lingering.contains_key(&torrent.id()) {
                return;
            }
            self.release_torrent(torrent.id(), false).await;
        }
        let path = self.0.data_dir.join(dir);
        // Also streamed: the rest is cache like any other.
        let keep_cache = self.0.limits.read().await.cache_ttl_seconds > 0;
        let removed = tokio::task::spawn_blocking(move || {
            let worth_it = keep_cache && cache::was_used(&path) && disk::dir_stats(&path).0 > LEFTOVERS;
            if worth_it { Ok(()) } else { disk::remove_dir(&path) }
        }).await;
        match removed {
            Ok(Ok(())) => info!(dir = %dir, "cleaned up after saving"),
            other => warn!(dir = %dir, error = ?other, "failed to clean up after saving"),
        }
    }
}

fn managed(session: &librqbit::Session, dir: &str) -> Option<Arc<ManagedTorrent>> {
    let hash = Id20::from_str(dir).ok(); // the folder's name may be the base32 form
    session.with_torrents(|torrents| {
        for (_, torrent) in torrents {
            if Some(torrent.info_hash()) == hash {
                return Some(torrent.clone());
            }
        }
        None
    })
}
