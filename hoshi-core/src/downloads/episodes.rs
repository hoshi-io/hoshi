//! Saving an episode: one file of a torrent. `torrent/saving.rs` has the torrent side.

use std::sync::Arc;
use std::time::{Duration, Instant};

use tracing::warn;

use crate::auth::repository::AuthRepository;
use crate::downloads::files;
use crate::downloads::queue::{DownloadQueue, Outcome};
use crate::downloads::repository::{DownloadJob, DownloadRepository};
use crate::downloads::types::{DownloadEvent, WaitReason};
use crate::error::CoreError;
use crate::state::AppState;
use crate::storage::disk;
use crate::torrent::TorrentService;

const POLL: Duration = Duration::from_secs(1);
const REPORT_EVERY: Duration = Duration::from_secs(2);
const CONNECT_RETRY: Duration = Duration::from_secs(10);
/// Without any data for this long, the next episode gets its turn.
const STALLED: Duration = Duration::from_secs(10 * 60);
/// Less than this isn't progress.
const MIN_BPS: u64 = 1024;
/// An antivirus may hold a finished file for a moment.
const MOVE_TRIES: usize = 5;

impl DownloadQueue {
    pub(super) async fn download_episode(state: &Arc<AppState>, job: &DownloadJob) -> Outcome {
        match Self::try_episode(state, job).await {
            Ok(()) => Outcome::Done,
            Err(outcome) => outcome,
        }
    }

    async fn try_episode(state: &Arc<AppState>, job: &DownloadJob) -> Result<(), Outcome> {
        let failed = |key: &str| Outcome::Failed(key.to_owned());
        let internal = |e: CoreError| Outcome::Failed(e.key_and_message().0.to_string());

        let (Some(magnet), Some(index), Some(path)) = (&job.magnet, job.file_index, &job.file_path) else {
            return Err(failed("error.download.unsupported"));
        };
        let total = job.total_bytes.unwrap_or(0);
        let dir = files::item_dir(&state.paths.downloads, &Self::dir_of(job));
        files::prepare(&dir).map_err(|e| internal(CoreError::Io(e)))?;

        // The app closed after moving it here but before writing it down.
        let moved = files::video(&dir).and_then(|p| std::fs::metadata(p).ok());
        if moved.is_some_and(|m| m.len() as i64 == total) {
            return DownloadRepository::set_size(&state.pool, job.id, total).await.map_err(internal);
        }

        let min_free = Self::min_free(state).await;
        let missing = (total as u64).saturating_sub(state.torrent.partial_size(magnet, path));
        if disk::free_space(&state.paths.downloads).is_ok_and(|free| free < min_free + missing) {
            return Err(failed("error.download.no_space"));
        }

        Self::save_cover(state, job).await;
        if let Ok(Some(user_id)) = AuthRepository::get_active_user(&state.pool).await {
            if let Err(e) = TorrentService::sync_config(state, user_id).await {
                warn!(error = ?e, "Failed to load the profile's torrent settings");
            }
        }

        let mut last_data = Instant::now();
        while let Err(e) = state.torrent.start_saving(job.id, magnet, index as usize).await {
            warn!(id = job.id, error = %e, "Failed to start the torrent");
            let key = e.key_and_message().0.to_string();
            if matches!(key.as_str(), "error.torrent.invalid_magnet" | "error.torrent.episode_not_in_torrent") {
                return Err(Outcome::Failed(key));
            }
            Self::check_stalled(state, last_data).await?;
            // Starts clean: a torrent that ended in an error stays that way.
            state.torrent.end_saving(job.id).await;
            tokio::time::sleep(CONNECT_RETRY).await;
        }

        // Finding the torrent doesn't count as waiting for data.
        last_data = Instant::now();
        let mut best = 0;
        let mut reported = None::<Instant>;
        loop {
            let Some(stats) = state.torrent.saving_stats(job.id) else {
                return Err(failed("error.download.torrent_failed"));
            };
            if stats.finished {
                break;
            }
            if Self::low_disk(state, min_free) {
                return Err(Outcome::Wait(WaitReason::LowDisk));
            }
            if let Some(error) = stats.error {
                warn!(id = job.id, error = %error, "The torrent stopped");
                return Err(failed("error.download.torrent_failed"));
            }
            if stats.bytes > best || stats.bps >= MIN_BPS {
                best = best.max(stats.bytes);
                last_data = Instant::now();
            }
            Self::check_stalled(state, last_data).await?;
            if reported.is_none_or(|t| t.elapsed() >= REPORT_EVERY) {
                reported = Some(Instant::now());
                Self::report_episode(state, job, stats.bytes as i64, stats.bps).await.map_err(internal)?;
            }
            tokio::time::sleep(POLL).await;
        }

        let dest = files::video_dest(&dir, path);
        let mut tries = 1;
        while let Err(e) = state.torrent.move_saved(job.id, &dest).await {
            warn!(id = job.id, tries, error = ?e, "Failed to move the finished episode");
            if tries == MOVE_TRIES {
                return Err(internal(e));
            }
            tries += 1;
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        Self::report_episode(state, job, total, 0).await.map_err(internal)
    }

    /// Resolves when something else starts streaming: it needs the connection more.
    pub(super) async fn another_playing(state: &AppState, job: &DownloadJob) {
        loop {
            if Self::watching(state).is_some_and(|(cid, ep)| cid != job.cid || ep as f64 != job.number) {
                return;
            }
            tokio::time::sleep(POLL).await;
        }
    }

    async fn check_stalled(state: &AppState, last_data: Instant) -> Result<(), Outcome> {
        if last_data.elapsed() < STALLED {
            return Ok(());
        }
        if !Self::is_online(state).await {
            return Err(Outcome::Wait(WaitReason::Offline));
        }
        Err(Outcome::Failed("error.download.no_peers".into()))
    }

    async fn report_episode(state: &AppState, job: &DownloadJob, size: i64, speed: u64) -> Result<(), CoreError> {
        DownloadRepository::set_size(&state.pool, job.id, size).await?;
        Self::emit(DownloadEvent::Progress {
            id: job.id,
            cid: job.cid.clone(),
            files_done: 0,
            files_total: None,
            size_bytes: size,
            speed: Some(speed),
        });
        Ok(())
    }
}
