//! What the download notification says.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use hoshi_core::auth::repository::AuthRepository;
use hoshi_core::config::repository::ConfigRepository;
use hoshi_core::downloads::types::{
    DownloadItem, DownloadStatus, DownloadTitle, QueueActivity, QueueSummary, WaitReason,
};
use hoshi_core::downloads::{DownloadQueue, DownloadService};
use hoshi_core::AppState;
use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;
use tracing::warn;

use crate::commands::i18n::get_locale_str;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Labels {
    /// Name of the notifications in Android's settings.
    channel: String,
    pause: String,
    cancel_all: String,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    title: String,
    text: String,
    /// Small text next to the app's name.
    sub_text: Option<String>,
    /// The bar: no bar if None, moving without a value if below 0.
    percent: Option<i32>,
    /// Shows the buttons. Not when what is running belongs to another profile.
    can_stop: bool,
}

struct Texts {
    lang: String,
    data: Value,
}

impl Texts {
    fn load(lang: &str) -> Self {
        let data = get_locale_str(lang).and_then(|json| serde_json::from_str(json).ok()).unwrap_or_default();
        Self { lang: lang.to_owned(), data }
    }

    /// `path` as in the frontend, but with slashes: `/downloads/title`.
    fn get(&self, path: &str) -> String {
        self.data.pointer(path).and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    fn count(&self, path: &str, name: &str, value: impl ToString) -> String {
        self.get(path).replace(&format!("{{{{{name}}}}}"), &value.to_string())
    }
}

pub struct Notifier {
    app: AppHandle,
    state: Arc<AppState>,
    texts: Texts,
    /// Last known speed of an episode: (download id, bytes per second).
    speed: Option<(i64, u64)>,
    /// When the queue started, in seconds, until its result has been told.
    since: Option<i64>,
}

impl Notifier {
    pub fn new(app: AppHandle, state: Arc<AppState>) -> Self {
        Self { app, state, texts: Texts::load("en"), speed: None, since: None }
    }

    pub fn set_speed(&mut self, id: i64, speed: Option<u64>) {
        self.speed = speed.map(|s| (id, s));
    }

    pub fn labels(&mut self) -> Labels {
        self.update_language();
        Labels {
            channel: self.texts.get("/downloads/title"),
            pause: self.texts.get("/downloads/pause"),
            cancel_all: self.texts.get("/downloads/cancel_all"),
        }
    }

    /// The language chosen in the app, which the frontend keeps in this file.
    fn update_language(&mut self) {
        let lang = self.app.store("settings.json").ok()
            .and_then(|s| s.get("app_lang"))
            .and_then(|v| v.as_str().map(str::to_owned));
        if let Some(lang) = lang.filter(|l| *l != self.texts.lang && get_locale_str(l).is_some()) {
            self.texts = Texts::load(&lang);
        }
    }

    pub async fn running(&mut self, activity: QueueActivity) -> Content {
        self.since.get_or_insert_with(now);
        let summary = self.summary().await;
        let left = summary.as_ref().map_or(0, |s| s.left);
        let base = Content {
            sub_text: (left > 1).then(|| format!("{} · {left}", self.texts.get("/downloads/queue"))),
            can_stop: left > 0,
            ..Default::default()
        };

        if activity == QueueActivity::Waiting {
            return Content {
                title: self.texts.get("/downloads/title"),
                text: DownloadQueue::waiting().map(|r| self.reason(r)).unwrap_or_default(),
                ..base
            };
        }
        let generic = self.texts.get("/downloads/downloading");
        let Some((item, title)) = summary.and_then(|s| Some((s.current?, s.title))) else {
            return Content { title: generic, percent: Some(-1), ..base };
        };
        let title = match title {
            Some(title) => self.title(title).await,
            None => None,
        };
        Content {
            title: title.unwrap_or(generic),
            text: self.progress_text(&item),
            percent: Some(percent(&item).unwrap_or(-1)),
            ..base
        }
    }

    /// None if there is nothing to tell, like when the user paused it.
    pub async fn ended(&mut self) -> Option<Content> {
        let summary = self.summary().await?;
        if DownloadQueue::waiting() == Some(WaitReason::LowDisk) {
            return Some(Content {
                title: self.texts.get("/downloads/title"),
                text: self.reason(WaitReason::LowDisk),
                ..Default::default()
            });
        }
        if summary.left + summary.paused > 0 {
            return None;
        }

        let since = self.since.take()?;
        let user_id = self.user_id().await?;
        let tally = DownloadService::tally(&self.state, user_id, since).await
            .inspect_err(|e| warn!(error = ?e, "failed to count the finished downloads"))
            .ok()?;
        let saved = self.counts(tally.saved_episodes, tally.saved_chapters);
        let failed = self.counts(tally.failed_episodes, tally.failed_chapters);
        let failed_title = self.texts.get("/downloads/failed");
        let (title, text) = match (saved, failed) {
            (None, None) => return None,
            (Some(saved), None) => (self.texts.get("/downloads/saved"), saved),
            (None, Some(failed)) => (failed_title, failed),
            (Some(saved), Some(failed)) => {
                (self.texts.get("/downloads/saved"), format!("{saved}\n{failed_title} · {failed}"))
            }
        };
        Some(Content { title, text, ..Default::default() })
    }

    async fn user_id(&self) -> Option<i32> {
        AuthRepository::get_active_user(&self.state.pool).await.ok().flatten()
    }

    async fn summary(&self) -> Option<QueueSummary> {
        let user_id = self.user_id().await?;
        DownloadService::summary(&self.state, user_id).await
            .inspect_err(|e| warn!(error = ?e, "failed to read the queue for the notification"))
            .ok()
    }

    /// In the language chosen for titles. None if it shouldn't be seen outside the app.
    async fn title(&self, title: DownloadTitle) -> Option<String> {
        let config = ConfigRepository::get_active_user_config(&self.state.pool).await.ok()?;
        if title.nsfw && config.general.blur_adult_content {
            return None;
        }
        let lang = serde_json::to_value(&config.ui.title_language).ok()?;
        let in_lang = |lang: &str| title.title_i18n.get(lang).filter(|t| !t.is_empty());
        let name = lang.as_str().and_then(in_lang).or_else(|| in_lang("romaji")).unwrap_or(&title.title);
        Some(name.clone()).filter(|n| !n.is_empty())
    }

    /// "Episode 5 · 340 MB / 1.4 GB · 2 MB/s" or "Chapter 12 · 8 / 40".
    fn progress_text(&self, item: &DownloadItem) -> String {
        let mut parts = Vec::new();
        if let Some(total) = item.total_bytes {
            parts.push(self.texts.count("/content/episode_title", "num", item.number));
            if item.status == DownloadStatus::Downloading {
                parts.push(format!("{} / {}", format_bytes(item.size_bytes as u64), format_bytes(total as u64)));
                if let Some((_, speed)) = self.speed.filter(|(id, speed)| *id == item.id && *speed > 0) {
                    parts.push(format!("{}/s", format_bytes(speed)));
                }
            }
        } else {
            parts.push(self.texts.count("/reader/chapter_number", "count", item.number));
            if let Some(total) = item.files_total {
                parts.push(format!("{} / {total}", item.files_done));
            }
        }
        parts.join(" · ")
    }

    fn counts(&self, episodes: i64, chapters: i64) -> Option<String> {
        let parts: Vec<String> = [("/downloads/episodes_count", episodes), ("/downloads/chapters_count", chapters)]
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .map(|(path, n)| self.texts.count(path, "count", n))
            .collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    fn reason(&self, reason: WaitReason) -> String {
        self.texts.get(match reason {
            WaitReason::Offline => "/downloads/waiting_offline",
            WaitReason::NoWifi => "/downloads/waiting_wifi",
            WaitReason::LowDisk => "/downloads/waiting_low_disk",
            WaitReason::Watching => "/downloads/waiting_watching",
        })
    }
}

fn percent(item: &DownloadItem) -> Option<i32> {
    let (done, total) = match item.total_bytes {
        Some(total) => (item.size_bytes, total),
        None => (item.files_done, item.files_total?),
    };
    (total > 0).then(|| (done * 100 / total).clamp(0, 100) as i32)
}

/// Same format as the app's.
fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 || unit == 0 { format!("{value:.0} {}", UNITS[unit]) } else { format!("{value:.1} {}", UNITS[unit]) }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
