use std::sync::Arc;
use std::time::Instant;
use serde::Serialize;
use crate::extensions::types::TorrentSearchResult;
use crate::torrent::parser::parser::ParsedRelease;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentLiveStats {
    pub state: String,
    pub progress_bytes: u64,
    pub total_bytes: u64,
    pub download_bps: u64,
    pub upload_bps: u64,
    pub peers: u64,
}

pub struct StreamSession {
    pub torrent: Arc<librqbit::ManagedTorrent>,
    pub torrent_id: usize,
    pub dir: String,
    pub file_index: usize,
    pub file_len: u64,
}

/// An episode being saved.
pub struct SavingStats {
    pub bytes: u64,
    /// Download speed of the whole torrent, in bytes per second.
    pub bps: u64,
    pub finished: bool,
    pub error: Option<String>,
}

/// One episode of the show inside a torrent.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentEpisode {
    pub number: u32,
    pub file_index: usize,
    pub file_path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentEpisodes {
    /// Resolved, for torrents whose source only gives it on request.
    pub magnet: String,
    pub is_pack: bool,
    pub episodes: Vec<TorrentEpisode>,
}

pub struct Lingering {
    pub since: Instant,
    pub dir: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentStreamInfo {
    pub session_id: String,
    pub url: String,
    pub total_size: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankedTorrent {
    pub result: TorrentSearchResult,
    pub parsed: ParsedRelease,
    pub confidence: f32,
    pub reason: &'static str,
}

/// A search result as the picker shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundTorrent {
    #[serde(flatten)]
    pub result: TorrentSearchResult,
    pub parsed: ParsedRelease,
    /// It's what was asked for: the episode, or a pack that has it.
    pub fits: bool,
}

/// A torrent that played an episode, enough to start it again without a search.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TorrentChoice {
    pub torrent_id: String,
    pub title: String,
    pub magnet: String,
    pub is_pack: bool,
    /// Saved for this exact episode (otherwise it's a pack saved for another one).
    #[sqlx(default)]
    pub exact: bool,
}
