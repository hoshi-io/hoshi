use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime};

use tokio::sync::Mutex;
use tracing::{info, warn};

use crate::core_err;
use crate::error::{CoreError, CoreResult};
use crate::state::AppState;

const TSV_URL: &str = "https://raw.githubusercontent.com/nattadasu/animeApi/refs/heads/v3/database/animeapi.tsv";
const TSV_FILE: &str = "anime_ids.tsv";
const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

const ALLOWED: &[&str] = &[
    "anidb", "anilist", "animeplanet", "hikka", "kitsu", "myanimelist",
    "notify", "shikimori", "simkl", "trakt", "annict",
];
const INDEXED: &[&str] = &["anilist", "mal", "kitsu", "simkl"];

/// How long to go without the file after failing to download it.
const RETRY_AFTER: Duration = Duration::from_secs(10 * 60);

static INDEX: RwLock<Option<(SystemTime, Arc<AnimeIdIndex>)>> = RwLock::new(None);
/// Held while loading or downloading. Keeps when the last download failed.
static LOADING: Mutex<Option<Instant>> = Mutex::const_new(None);

pub struct AnimeIdIndex {
    text: String,
    cols: Vec<(usize, &'static str)>,
    lines: Vec<(usize, usize)>,
    by_key: HashMap<String, usize>,
}

impl AnimeIdIndex {

    /// Only waits for a download when there's no file yet: a day-old one is used while the new
    /// one comes.
    pub async fn get(state: &Arc<AppState>) -> CoreResult<Arc<AnimeIdIndex>> {
        if let Some(index) = Self::loaded() {
            if Self::is_old() {
                tokio::spawn(Self::update(state.clone()));
            }
            return Ok(index);
        }
        // Its own task, so a caller that stops waiting doesn't cut the download.
        let index = tokio::spawn(Self::load(state.clone())).await
            .map_err(|e| CoreError::Internal(format!("anime id index task failed: {e}").into()))??;
        if Self::is_old() {
            tokio::spawn(Self::update(state.clone()));
        }
        Ok(index)
    }

    /// The index if it's in memory already.
    pub fn loaded() -> Option<Arc<AnimeIdIndex>> {
        INDEX.read().ok()?.as_ref().map(|(_, index)| index.clone())
    }

    /// Gets it ready before the first title is opened.
    pub fn preload(state: Arc<AppState>) {
        tokio::spawn(async move {
            if let Err(e) = Self::load(state).await {
                warn!(error = ?e, "Anime ID index not ready");
            }
        });
    }

    fn is_old() -> bool {
        INDEX.read().is_ok_and(|i| i.as_ref().is_some_and(|(at, _)| at.elapsed().is_ok_and(|age| age > MAX_AGE)))
    }

    async fn load(state: Arc<AppState>) -> CoreResult<Arc<AnimeIdIndex>> {
        let mut failed_at = LOADING.lock().await;
        if let Some(index) = Self::loaded() {
            return Ok(index);
        }
        let path = state.paths.base_dir.join(TSV_FILE);
        if path.exists() {
            match Self::read(&path).await {
                Ok(index) => return Ok(index),
                Err(e) => warn!(error = ?e, "Saved anime cross-ID dump can't be used"),
            }
        }
        if failed_at.is_some_and(|t| t.elapsed() < RETRY_AFTER) {
            return Err(CoreError::Network("error.system.network".into()));
        }
        if let Err(e) = Self::download(&state, &path).await {
            *failed_at = Some(Instant::now());
            return Err(e);
        }
        *failed_at = None;
        Self::read(&path).await
    }

    async fn update(state: Arc<AppState>) {
        // Another one is at it.
        let Ok(mut failed_at) = LOADING.try_lock() else { return };
        if !Self::is_old() || failed_at.is_some_and(|t| t.elapsed() < RETRY_AFTER) {
            return;
        }
        info!("Refreshing anime cross-ID dump");
        let path = state.paths.base_dir.join(TSV_FILE);
        let result = match Self::download(&state, &path).await {
            Ok(()) => Self::read(&path).await.map(|_| ()),
            Err(e) => Err(e),
        };
        *failed_at = result.is_err().then(Instant::now);
        if let Err(e) = result {
            warn!(error = ?e, "Anime cross-ID dump refresh failed, using the saved one");
        }
    }

    async fn read(path: &std::path::Path) -> CoreResult<Arc<AnimeIdIndex>> {
        let from = tokio::fs::metadata(path).await.and_then(|m| m.modified()).map_err(CoreError::Io)?;
        let text = tokio::fs::read_to_string(path).await.map_err(CoreError::Io)?;
        let index = tokio::task::spawn_blocking(move || Self::parse(text))
            .await
            .map_err(|e| CoreError::Internal(format!("anime id index task failed: {e}").into()))??;

        info!(rows = index.lines.len(), keys = index.by_key.len(), "Anime cross-ID index loaded");
        let index = Arc::new(index);
        if let Ok(mut current) = INDEX.write() {
            *current = Some((from, index.clone()));
        }
        Ok(index)
    }

    pub fn lookup(&self, tracker: &str, id: &str) -> Option<HashMap<String, String>> {
        self.ids(self.row(tracker, id)?)
    }

    /// The title an id is of.
    pub fn row(&self, tracker: &str, id: &str) -> Option<usize> {
        let tracker = match tracker.to_lowercase().as_str() {
            "mal" | "myanimelist" | "shikimori" => "mal",
            "anilist" => "anilist",
            "kitsu" => "kitsu",
            "simkl" => "simkl",
            _ => return None,
        };
        // MAL and Kitsu IDs are stored as "anime:123" in the app; the dump uses raw numbers.
        let id = if tracker == "mal" || tracker == "kitsu" {
            id.split_once(':').map_or(id, |(_, raw)| raw)
        } else {
            id
        };

        self.by_key.get(&format!("{tracker}:{id}")).copied()
    }

    /// Every id of a title.
    pub fn ids(&self, row: usize) -> Option<HashMap<String, String>> {
        let &(start, end) = self.lines.get(row)?;
        let fields: Vec<&str> = self.text[start..end].split('\t').collect();

        let mut out = HashMap::new();
        for (col, name) in &self.cols {
            if let Some(v) = fields.get(*col).map(|v| v.trim()).filter(|v| !v.is_empty()) {
                out.insert((*name).to_string(), v.to_string());
            }
        }
        Some(out)
    }

    fn parse(text: String) -> CoreResult<Self> {
        let mut lines = Vec::new();
        let mut cols: Vec<(usize, &'static str)> = Vec::new();
        let mut by_key = HashMap::new();
        let mut offset = 0usize;
        let mut first = true;

        for raw in text.split_inclusive('\n') {
            let start = offset;
            offset += raw.len();
            let line = raw.trim_end_matches(['\n', '\r']);

            if first {
                first = false;
                for (i, h) in line.split('\t').enumerate() {
                    if let Some(a) = ALLOWED.iter().find(|a| **a == h) {
                        cols.push((i, if *a == "myanimelist" { "mal" } else { *a }));
                    }
                }
                if !cols.iter().any(|(_, n)| *n == "anilist") {
                    return Err(CoreError::Internal("error.enrichment.bad_id_dump".into()));
                }
                continue;
            }
            if line.is_empty() {
                continue;
            }

            let fields: Vec<&str> = line.split('\t').collect();
            let row = lines.len();
            let mut any = false;
            for (col, name) in &cols {
                if !INDEXED.contains(name) {
                    continue;
                }
                if let Some(v) = fields.get(*col).map(|v| v.trim()).filter(|v| !v.is_empty()) {
                    by_key.entry(format!("{name}:{v}")).or_insert(row);
                    any = true;
                }
            }
            if any {
                lines.push((start, start + line.len()));
            }
        }

        Ok(Self { text, cols, lines, by_key })
    }

    async fn download(state: &Arc<AppState>, path: &std::path::Path) -> CoreResult<()> {
        let bytes = state.http_client.get(TSV_URL).send().await
            .map_err(|e| core_err!(Network, "error.system.network", e))?
            .error_for_status()
            .map_err(|e| core_err!(Network, "error.system.network", e))?
            .bytes().await
            .map_err(|e| core_err!(Network, "error.system.network", e))?;

        if !bytes.starts_with(b"title\t") {
            return Err(CoreError::Internal("error.enrichment.bad_id_dump".into()));
        }

        let tmp = path.with_extension("tsv.tmp");
        tokio::fs::write(&tmp, &bytes).await.map_err(CoreError::Io)?;
        tokio::fs::rename(&tmp, path).await.map_err(CoreError::Io)?;
        Ok(())
    }
}