use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::content::models::{ContentType, FullContent};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Failed,
    Done,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: i64,
    pub cid: String,
    pub extension: String,
    pub item_id: String,
    pub number: f64,
    pub title: String,
    pub status: DownloadStatus,
    /// Pages for manga, the text plus its images for novels.
    pub files_done: i64,
    /// Unknown until the extension answers.
    pub files_total: Option<i64>,
    pub size_bytes: i64,
    /// Episodes only: a chapter's isn't known until it's saved.
    pub total_bytes: Option<i64>,
    /// Translation key, only when failed.
    pub error: Option<String>,
}

/// Why something queued isn't downloading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WaitReason {
    Offline,
    /// On mobile data, and downloads are set to Wi-Fi only.
    NoWifi,
    LowDisk,
    /// Only holds episodes: something is being streamed.
    Watching,
}

/// Whether the app is needed for downloads while it isn't on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueActivity {
    /// Nothing to do, or nothing that can continue without the user.
    Idle,
    /// Continues by itself once there is a connection or the player closes.
    Waiting,
    Downloading,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTitle {
    pub cid: String,
    pub content_type: ContentType,
    pub title: String,
    pub title_i18n: HashMap<String, String>,
    pub cover_image: Option<String>,
    pub nsfw: bool,
}

impl From<&FullContent> for DownloadTitle {
    fn from(full: &FullContent) -> Self {
        let meta = full.primary_metadata();
        Self {
            cid: full.content.cid.clone(),
            content_type: full.content.content_type.clone(),
            title: meta.map(|m| m.title.clone()).unwrap_or_default(),
            title_i18n: meta.map(|m| m.title_i18n.clone()).unwrap_or_default(),
            cover_image: meta.and_then(|m| m.cover_image.clone()),
            nsfw: full.content.nsfw,
        }
    }
}

/// Everything not saved yet, in the order it will download.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadQueueState {
    pub waiting: Option<WaitReason>,
    /// By cid.
    pub titles: HashMap<String, DownloadTitle>,
    pub items: Vec<DownloadItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedTitle {
    #[serde(flatten)]
    pub title: DownloadTitle,
    /// Slimmed down, for the cards on Home.
    pub content: FullContent,
    /// Copy on disk, to request through the image proxy like any other page.
    pub saved_cover: Option<String>,
    pub item_count: i64,
    pub size_bytes: i64,
    pub last_saved_at: i64,
}

/// The queue in a few words, for a notification.
#[derive(Debug, Clone)]
pub struct QueueSummary {
    /// The one downloading, or the next.
    pub current: Option<DownloadItem>,
    pub title: Option<DownloadTitle>,
    /// Downloading or queued, `current` included.
    pub left: i64,
    pub paused: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct DownloadTally {
    pub saved_chapters: i64,
    pub saved_episodes: i64,
    pub failed_chapters: i64,
    pub failed_episodes: i64,
}

/// Saved chapters and episodes the profile has already read or watched.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishedDownloads {
    pub ids: Vec<i64>,
    pub size_bytes: i64,
}

/// Where the episodes come from.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentToSave {
    pub ext_name: String,
    /// The torrent's id in the extension.
    pub content_id: String,
    pub title: String,
    pub magnet: String,
    pub is_pack: bool,
}

/// One file of a torrent, as `TorrentService::list_episodes` returns it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeToSave {
    pub number: u32,
    #[serde(default)]
    pub title: String,
    pub file_index: usize,
    pub file_path: String,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueResult {
    pub queued: usize,
    /// Saved already, or on their way.
    pub skipped: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DownloadEvent {
    Progress {
        id: i64,
        cid: String,
        files_done: i64,
        files_total: Option<i64>,
        size_bytes: i64,
        /// Episodes only, in bytes per second.
        speed: Option<u64>,
    },
    /// Something was added, removed, finished, failed or paused: read the lists again.
    Changed,
    Waiting { reason: Option<WaitReason> },
}
