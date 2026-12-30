use std::collections::HashMap;

use serde::Serialize;

use crate::content::models::ContentType;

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
    /// Translation key, only when failed.
    pub error: Option<String>,
}

/// Why nothing is downloading even though something is queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WaitReason {
    Offline,
    LowDisk,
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
    /// Copy on disk, to request through the image proxy like any other page.
    pub saved_cover: Option<String>,
    pub item_count: i64,
    pub size_bytes: i64,
    pub last_saved_at: i64,
}

/// Saved chapters the profile has already read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishedDownloads {
    pub ids: Vec<i64>,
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
    Progress { id: i64, cid: String, files_done: i64, files_total: Option<i64>, size_bytes: i64 },
    /// Something was added, removed, finished, failed or paused: read the lists again.
    Changed,
    Waiting { reason: Option<WaitReason> },
}
