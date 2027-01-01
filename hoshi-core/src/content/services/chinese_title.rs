use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};

use serde::Deserialize;
use sqlx::SqlitePool;
use tokio::sync::Mutex;
use tracing::{info, warn};
use crate::config::types::TitleLanguage;
use crate::config::repository::ConfigRepository;
use crate::error::{CoreError, CoreResult};
use crate::state::AppState;

const CHINESE_TITLES_URL: &str =
    "https://raw.githubusercontent.com/soruly/anilist-chinese/refs/heads/master/anilist-chinese.json";

#[derive(Deserialize)]
struct RawEntry {
    id: u32,
    title: String,
}

type ChineseTitleMap = HashMap<u32, String>;

const FILE: &str = "chinese_titles.json";
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const DOWNLOAD_LIMIT: Duration = Duration::from_secs(20);
/// How long to go without them after failing: GitHub can't be reached from everywhere.
const RETRY_AFTER: Duration = Duration::from_secs(10 * 60);

static TITLES: RwLock<Option<ChineseTitleMap>> = RwLock::new(None);
/// Held while loading. Keeps when the last download failed.
static LOADING: Mutex<Option<Instant>> = Mutex::const_new(None);
/// Where the downloaded list is kept, and what to download it with.
static SOURCE: OnceLock<(reqwest::Client, PathBuf)> = OnceLock::new();

pub struct ChineseTitleService;

impl ChineseTitleService {
    pub fn init(state: &AppState) {
        let _ = SOURCE.set((state.http_client.clone(), state.paths.base_dir.join(FILE)));
        let pool = state.pool.clone();
        tokio::spawn(async move {
            if Self::enabled(&pool).await {
                Self::ensure_loaded().await;
            }
        });
    }

    pub fn is_loaded() -> bool {
        TITLES.read().is_ok_and(|t| t.is_some())
    }

    pub async fn ensure_loaded() {
        if Self::is_loaded() {
            return;
        }
        let mut failed_at = LOADING.lock().await;
        let Some((client, path)) = SOURCE.get() else { return };
        if Self::is_loaded() {
            return;
        }

        let saved = tokio::fs::read(path).await.ok().and_then(|bytes| Self::parse(&bytes).ok());
        let fresh = tokio::fs::metadata(path).await.and_then(|m| m.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < MAX_AGE));
        let have_saved = saved.is_some();
        if let Some(map) = saved {
            Self::store(map);
        }
        if (fresh && have_saved) || failed_at.is_some_and(|t| t.elapsed() < RETRY_AFTER) {
            return;
        }
        if have_saved {
            // An old list is good enough until the new one is here.
            tokio::spawn(async move {
                if let Err(e) = Self::download(client, path).await {
                    warn!(error = ?e, "Failed to refresh the Chinese titles, using the saved ones");
                }
            });
            return;
        }
        *failed_at = match Self::download(client, path).await {
            Ok(()) => None,
            Err(e) => {
                warn!(error = ?e, "Failed to load Chinese title map; Chinese titles will be skipped");
                Some(Instant::now())
            }
        };
    }

    fn store(map: ChineseTitleMap) {
        info!(entries = map.len(), "Chinese title map loaded into memory");
        if let Ok(mut titles) = TITLES.write() {
            *titles = Some(map);
        }
    }

    fn lookup(anilist_id: u32) -> Option<String> {
        TITLES.read().ok()?.as_ref()?.get(&anilist_id).cloned()
    }

    fn parse(bytes: &[u8]) -> CoreResult<ChineseTitleMap> {
        let entries: Vec<RawEntry> = serde_json::from_slice(bytes)
            .map_err(|e| CoreError::Parse(e.to_string()))?;
        Ok(entries.into_iter().filter(|e| !e.title.is_empty()).map(|e| (e.id, e.title)).collect())
    }

    async fn download(client: &reqwest::Client, path: &Path) -> CoreResult<()> {
        info!("Fetching Chinese title map from upstream");
        let bytes = client.get(CHINESE_TITLES_URL)
            .timeout(DOWNLOAD_LIMIT)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| CoreError::Network(e.to_string()))?
            .bytes()
            .await
            .map_err(|e| CoreError::Network(e.to_string()))?;
        Self::store(Self::parse(&bytes)?);
        if let Err(e) = tokio::fs::write(path, &bytes).await {
            warn!(error = ?e, "Failed to save the Chinese titles");
        }
        Ok(())
    }

    pub async fn enabled(pool: &SqlitePool) -> bool {
        match ConfigRepository::get_active_user_config(pool).await {
            Ok(c) => matches!(c.ui.title_language, TitleLanguage::Chinese),
            Err(e) => {
                warn!(error = ?e, "Could not read config for Chinese title check");
                false
            }
        }
    }

    /// Adds the title if the list is in memory; doesn't wait for it.
    pub fn inject(anilist_tracker_id: &str, title_i18n: &mut HashMap<String, String>) {
        let Ok(anilist_id) = anilist_tracker_id.parse::<u32>() else {
            warn!(tracker_id = %anilist_tracker_id, "AniList tracker_id is not a valid u32, skipping Chinese title");
            return;
        };
        if let Some(chinese_title) = Self::lookup(anilist_id) {
            title_i18n.insert("chinese".into(), chinese_title);
        }
    }

    pub async fn maybe_inject_chinese_title(
        pool: &SqlitePool,
        anilist_tracker_id: &str,
        title_i18n: &mut HashMap<String, String>,
    ) {
        if Self::enabled(pool).await {
            Self::ensure_loaded().await;
            Self::inject(anilist_tracker_id, title_i18n);
        }
    }
}
