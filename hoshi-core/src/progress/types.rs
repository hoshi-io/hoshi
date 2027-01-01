use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use crate::content::models::ContentUnit;
use crate::impl_from_row;

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AnimeProgress {
    pub id: i64,
    pub user_id: i32,
    pub cid: String,
    pub episode: i32,
    pub timestamp_seconds: i32,
    pub episode_duration_seconds: Option<i32>,
    pub completed: bool,
    pub extension: Option<String>,
    pub last_accessed: i64,
}
impl_from_row!(AnimeProgress { id, user_id, cid, episode, timestamp_seconds, episode_duration_seconds, completed, extension, last_accessed });

impl AnimeProgress {
    /// Finished and left near its end, so what comes next is another episode. A finished one that's
    /// being watched again isn't.
    pub fn ended(&self) -> bool {
        self.completed
            && self.episode_duration_seconds.is_none_or(|d| f64::from(self.timestamp_seconds) >= f64::from(d) * 0.9)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ChapterProgress {
    pub id: i64,
    pub user_id: i32,
    pub cid: String,
    pub chapter: f64,
    pub completed: bool,
    /// How far into the chapter the reader was, 0..1.
    pub position: Option<f64>,
    pub extension: Option<String>,
    pub last_accessed: i64,
}
impl_from_row!(ChapterProgress { id, user_id, cid, chapter, completed, position, extension, last_accessed });

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAnimeProgressBody {
    pub cid: String,
    pub episode: i32,
    pub timestamp_seconds: i32,
    pub episode_duration_seconds: Option<i32>,
    pub completed: Option<bool>,
    #[serde(default)]
    pub extension: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateChapterProgressBody {
    pub cid: String,
    pub chapter: f64,
    /// Missing = keep what is stored.
    pub completed: Option<bool>,
    #[serde(default)]
    pub position: Option<f64>,
    #[serde(default)]
    pub extension: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContinueItem {
    pub cid: String,
    pub content_type: String,
    pub title: String,
    #[serde(default)]
    pub title_i18n: HashMap<String, String>,
    pub cover_image: Option<String>,
    pub nsfw: bool,
    pub episode: Option<i32>,
    pub timestamp_seconds: Option<i32>,
    pub episode_duration_seconds: Option<i32>,
    pub chapter: Option<f64>,
    pub unit: Option<ContentUnit>,
    /// Extension the item was last watched/read with; lets readers open directly.
    pub extension: Option<String>,
    /// `chapter` was finished: continue with whichever chapter follows it.
    pub next_chapter: bool,
    pub last_accessed: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContinueWatchingResponse {
    pub items: Vec<ContinueItem>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressResponse {
    pub success: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentProgressResponse {
    pub cid: String,
    pub anime_progress: Vec<AnimeProgress>,
    pub chapter_progress: Vec<ChapterProgress>,
    /// Extension of the most recently watched/read unit, if any was recorded.
    pub last_extension: Option<String>,
}