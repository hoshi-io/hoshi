use std::collections::HashMap;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures::future::select_ok;
use futures::{stream, FutureExt, StreamExt};
use tokio::sync::{broadcast, watch, Notify};
use tokio::task::{Id, JoinSet};
use tracing::{error, info, warn};

use crate::config::repository::ConfigRepository;
use crate::config::types::StorageConfig;
use crate::content::repositories::content::ContentRepository;
use crate::content::models::ContentType;
use crate::downloads::files;
use crate::downloads::repository::{DownloadJob, DownloadRepository, ItemDir};
use crate::downloads::types::{DownloadEvent, DownloadStatus, QueueActivity, WaitReason};
use crate::error::{CoreError, CoreResult};
use crate::extensions::types::Page;
use crate::proxy::{ProxyQuery, ProxyService};
use crate::state::AppState;
use crate::storage::disk;

/// Chapters at once, always from different extensions. One episode runs besides them.
const MAX_CHAPTERS: usize = 2;
const IMAGES_AT_ONCE: usize = 3;
/// A site that is down would fail page by page, each after its own timeout.
const MAX_FAILED_IMAGES: usize = 3;
/// Wait before each try of a chapter. Every try asks for fresh links and only gets what is missing.
const TRY_DELAYS: [Duration; 3] = [Duration::ZERO, Duration::from_secs(5), Duration::from_secs(20)];
const IMAGE_TIMEOUT: Duration = Duration::from_secs(90);
const OFFLINE_PROBE: Duration = Duration::from_secs(15);
const DISK_PROBE: Duration = Duration::from_secs(60);
const WATCHING_PROBE: Duration = Duration::from_secs(5);
const WIFI_PROBE: Duration = Duration::from_secs(30);
/// Hoshi and Hoshi Yoru share their data: what the other one queues only shows up in the database.
/// Phones have one app per folder.
const SHARED_PROBE: Option<Duration> = if cfg!(any(target_os = "android", target_os = "ios")) {
    None
} else {
    Some(Duration::from_secs(15))
};
const LOCK_PROBE: Duration = Duration::from_secs(5);
/// Kept free even when the profile's own limit is lower: the database needs room too.
const MIN_FREE_FLOOR: u64 = 100 * 1024 * 1024;
/// Services the app uses anyway; an answer from any of them means there is internet.
const PROBE_URLS: [&str; 3] = [
    "https://graphql.anilist.co",
    "https://api.simkl.com",
    "https://raw.githubusercontent.com",
];

fn wake() -> &'static Notify {
    static N: OnceLock<Notify> = OnceLock::new();
    N.get_or_init(Notify::new)
}

fn events() -> &'static broadcast::Sender<DownloadEvent> {
    static E: OnceLock<broadcast::Sender<DownloadEvent>> = OnceLock::new();
    E.get_or_init(|| broadcast::channel(256).0)
}

fn activity() -> &'static watch::Sender<QueueActivity> {
    static A: OnceLock<watch::Sender<QueueActivity>> = OnceLock::new();
    A.get_or_init(|| watch::channel(QueueActivity::Idle).0)
}

static WAITING: Mutex<Option<WaitReason>> = Mutex::new(None);
/// Reported by the phone. Always false where nobody reports them.
static ON_CELLULAR: AtomicBool = AtomicBool::new(false);
static IN_BACKGROUND: AtomicBool = AtomicBool::new(false);

pub(super) enum Outcome {
    Done,
    Failed(String),
    /// Not its fault: it goes back to the queue.
    Wait(WaitReason),
    /// Paused or removed meanwhile.
    Stopped,
}

enum TryError {
    LowDisk,
    Core(CoreError),
}

impl From<CoreError> for TryError {
    fn from(e: CoreError) -> Self {
        Self::Core(e)
    }
}

impl From<std::io::Error> for TryError {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::StorageFull => Self::LowDisk,
            _ => Self::Core(CoreError::Io(e)),
        }
    }
}

struct WantedImage {
    number: usize,
    /// File name without extension.
    stem: String,
    query: ProxyQuery,
}

pub struct DownloadQueue;

impl DownloadQueue {
    /// Call once at app startup.
    pub fn start(state: Arc<AppState>) {
        tokio::spawn(Self::run(state));
    }

    pub fn subscribe() -> broadcast::Receiver<DownloadEvent> {
        events().subscribe()
    }

    pub fn waiting() -> Option<WaitReason> {
        *WAITING.lock().unwrap()
    }

    pub fn subscribe_activity() -> watch::Receiver<QueueActivity> {
        activity().subscribe()
    }

    /// `on_cellular`: connected through mobile data. `in_background`: the app isn't on screen.
    pub fn set_device_state(on_cellular: bool, in_background: bool) {
        let cellular_changed = ON_CELLULAR.swap(on_cellular, Ordering::Relaxed) != on_cellular;
        let background_changed = IN_BACKGROUND.swap(in_background, Ordering::Relaxed) != in_background;
        if cellular_changed || background_changed {
            info!(on_cellular, in_background, "Device state changed");
            Self::wake();
        }
    }

    pub(crate) fn wake() {
        wake().notify_one();
    }

    pub(crate) fn emit(event: DownloadEvent) {
        let _ = events().send(event);
    }

    fn set_waiting(reason: Option<WaitReason>) {
        let previous = std::mem::replace(&mut *WAITING.lock().unwrap(), reason);
        if previous != reason {
            info!(?reason, "Download queue waiting state changed");
            Self::emit(DownloadEvent::Waiting { reason });
        }
    }

    fn set_activity(downloading: bool) {
        let now = match Self::waiting() {
            _ if downloading => QueueActivity::Downloading,
            None | Some(WaitReason::LowDisk) => QueueActivity::Idle,
            Some(_) => QueueActivity::Waiting,
        };
        activity().send_if_modified(|current| std::mem::replace(current, now) != now);
    }

    async fn run(state: Arc<AppState>) {
        let _lock = Self::wait_turn(&state).await;
        if let Err(e) = Self::recover(&state).await {
            error!(error = ?e, "Download queue recovery failed");
        }

        let mut running: JoinSet<Outcome> = JoinSet::new();
        let mut jobs: HashMap<Id, DownloadJob> = HashMap::new();
        loop {
            let recheck = Self::fill(&state, &mut running, &mut jobs).await.or(SHARED_PROBE);
            Self::set_activity(!jobs.is_empty());
            tokio::select! {
                _ = wake().notified() => {}
                Some(ended) = running.join_next_with_id() => {
                    let (task, outcome) = match ended {
                        Ok((task, outcome)) => (task, outcome),
                        Err(e) => {
                            error!(error = ?e, "Download task crashed");
                            (e.id(), Outcome::Failed("error.system.internal".into()))
                        }
                    };
                    if let Some(job) = jobs.remove(&task) {
                        Self::settle(&state, &job, outcome).await;
                    }
                }
                _ = tokio::time::sleep(recheck.unwrap_or_default()), if recheck.is_some() => {}
            }
        }
    }

    /// Two apps working through the queue would take each other's downloads, so the second one
    /// waits until the first closes. None if the folder can't be locked.
    async fn wait_turn(state: &AppState) -> Option<File> {
        let path = state.paths.downloads.join(".lock");
        let file = match OpenOptions::new().create(true).truncate(false).write(true).open(path) {
            Ok(file) => file,
            Err(e) => {
                warn!(error = ?e, "Can't open the download lock");
                return None;
            }
        };
        let mut waiting = false;
        loop {
            match file.try_lock() {
                Ok(()) => return Some(file),
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => {
                    warn!(error = ?e, "Can't lock the download folder");
                    return None;
                }
            }
            if !std::mem::replace(&mut waiting, true) {
                info!("Another app is downloading, waiting for it to close");
            }
            tokio::time::sleep(LOCK_PROBE).await;
            Self::note_torrents(state).await;
            // The other app's progress only gets here through the database.
            Self::emit(DownloadEvent::Changed);
        }
    }

    async fn recover(state: &AppState) -> CoreResult<()> {
        DownloadRepository::recover(&state.pool).await?;
        let known = DownloadRepository::all_dirs(&state.pool).await?;
        let root = state.paths.downloads.clone();
        let _ = tokio::task::spawn_blocking(move || files::sweep(&root, &known)).await;
        Ok(())
    }

    /// Starts what can start. Returns when to look again if something is holding the queue.
    async fn fill(
        state: &Arc<AppState>,
        running: &mut JoinSet<Outcome>,
        jobs: &mut HashMap<Id, DownloadJob>,
    ) -> Option<Duration> {
        const DB_RETRY: Duration = Duration::from_secs(5);

        let mut chapters = jobs.values().filter(|j| !j.is_episode()).count();
        let saving_episode = chapters < jobs.len();
        if chapters >= MAX_CHAPTERS && saving_episode {
            return None;
        }
        let episode_queued = match DownloadRepository::has_queued(&state.pool).await {
            Ok((true, episode)) => episode,
            Ok((false, _)) => {
                Self::set_waiting(None);
                return None;
            }
            Err(e) => {
                error!(error = ?e, "Download queue DB error");
                return Some(DB_RETRY);
            }
        };

        if Self::needs_wifi(state).await {
            Self::set_waiting(Some(WaitReason::NoWifi));
            return Some(WIFI_PROBE);
        }
        if Self::waiting() == Some(WaitReason::Offline) && !Self::is_online(state).await {
            return Some(OFFLINE_PROBE);
        }
        if Self::low_disk(state, Self::min_free(state).await) {
            Self::set_waiting(Some(WaitReason::LowDisk));
            return Some(DISK_PROBE);
        }

        let mut start = |jobs: &mut HashMap<Id, DownloadJob>, job: DownloadJob| {
            info!(id = job.id, cid = %job.cid, ext = %job.extension, number = job.number, "Downloading");
            let task = running.spawn(Self::process(state.clone(), job.clone()));
            jobs.insert(task.id(), job);
            Self::emit(DownloadEvent::Changed);
        };

        while chapters < MAX_CHAPTERS {
            let busy: Vec<String> = jobs.values().map(|j| j.extension.clone()).collect();
            match DownloadRepository::claim_chapter(&state.pool, &busy).await {
                Ok(Some(job)) => start(jobs, job),
                Ok(None) => break,
                Err(e) => {
                    error!(error = ?e, "Download queue DB error");
                    return Some(DB_RETRY);
                }
            }
            chapters += 1;
        }

        let mut waiting = None;
        if episode_queued && !saving_episode {
            let watching = Self::watching(state);
            match DownloadRepository::claim_episode(&state.pool, watching.as_ref()).await {
                Ok(Some(job)) => start(jobs, job),
                Ok(None) => waiting = watching.map(|_| WaitReason::Watching),
                Err(e) => {
                    error!(error = ?e, "Download queue DB error");
                    return Some(DB_RETRY);
                }
            }
        }
        Self::set_waiting(waiting);
        waiting.map(|_| WATCHING_PROBE)
    }

    async fn process(state: Arc<AppState>, job: DownloadJob) -> Outcome {
        if !job.is_episode() {
            return tokio::select! {
                outcome = Self::download(&state, &job) => outcome,
                _ = Self::stopped(&state, job.id) => Outcome::Stopped,
                _ = Self::lost_wifi(&state) => Outcome::Wait(WaitReason::NoWifi),
            };
        }
        let outcome = tokio::select! {
            outcome = Self::download_episode(&state, &job) => outcome,
            _ = Self::stopped(&state, job.id) => Outcome::Stopped,
            _ = Self::another_playing(&state, &job) => Outcome::Wait(WaitReason::Watching),
            _ = Self::lost_wifi(&state) => Outcome::Wait(WaitReason::NoWifi),
        };
        state.torrent.end_saving(job.id).await;
        outcome
    }

    /// Tells the torrent cache what is still being saved, so it isn't cleaned up.
    pub(crate) async fn keep_torrents(state: &AppState) {
        // One at a time, or an older list could replace a newer one.
        static ORDER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let gone = {
            let _order = ORDER.lock().await;
            match DownloadRepository::torrents_in_queue(&state.pool).await {
                Ok(torrents) => state.torrent.keep(torrents),
                Err(e) => {
                    error!(error = ?e, "Failed to list the torrents being saved");
                    return;
                }
            }
        };
        for dir in gone {
            state.torrent.clean_after_saving(&dir).await;
        }
    }

    /// Same, counting what another app is saving. Cleaning up after it is that app's job.
    pub(crate) async fn note_torrents(state: &AppState) {
        if let Ok(torrents) = DownloadRepository::torrents_in_queue(&state.pool).await {
            state.torrent.keep(torrents);
        }
    }

    /// Resolves once it was paused or removed. The database is what everyone changes,
    /// so watching it covers every way that can happen.
    async fn stopped(state: &AppState, id: i64) {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if matches!(DownloadRepository::is_downloading(&state.pool, id).await, Ok(false)) {
                return;
            }
        }
    }

    async fn lost_wifi(state: &AppState) {
        while !Self::needs_wifi(state).await {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    async fn needs_wifi(state: &AppState) -> bool {
        ON_CELLULAR.load(Ordering::Relaxed) && Self::storage_config(state).await.wifi_only
    }

    /// The episode being streamed, which gets the connection for itself. Not once the user
    /// left the app with the player open.
    pub(super) fn watching(state: &AppState) -> Option<(String, i64)> {
        if IN_BACKGROUND.load(Ordering::Relaxed) {
            return None;
        }
        state.playback.streaming()
    }

    async fn settle(state: &AppState, job: &DownloadJob, outcome: Outcome) {
        let pool = &state.pool;
        let res = match outcome {
            Outcome::Done => {
                info!(id = job.id, cid = %job.cid, number = job.number, "Saved");
                DownloadRepository::finish(pool, job.id, DownloadStatus::Done, None).await
            }
            Outcome::Failed(key) => {
                warn!(id = job.id, cid = %job.cid, ext = %job.extension, number = job.number, error = %key, "Download failed");
                DownloadRepository::finish(pool, job.id, DownloadStatus::Failed, Some(&key)).await
            }
            Outcome::Wait(reason) => {
                Self::set_waiting(Some(reason));
                DownloadRepository::finish(pool, job.id, DownloadStatus::Queued, None).await
            }
            Outcome::Stopped => Ok(()),
        };
        if let Err(e) = res {
            error!(id = job.id, error = ?e, "Failed to record download result");
        }

        if job.is_episode() {
            Self::keep_torrents(state).await;
        }
        // Removed while it was running: it may have written files after they were deleted.
        if matches!(DownloadRepository::exists(pool, job.id).await, Ok(false)) {
            Self::remove_files(state, vec![Self::dir_of(job)]).await;
        }
        Self::emit(DownloadEvent::Changed);
    }

    /// Deletes the items' files, and their title's folder if nothing else uses it.
    pub(super) async fn remove_files(state: &AppState, items: Vec<ItemDir>) {
        let mut folders: Vec<String> = Vec::new();
        for item in &items {
            if !folders.contains(&item.folder)
                && matches!(DownloadRepository::folder_in_use(&state.pool, &item.folder).await, Ok(false))
            {
                folders.push(item.folder.clone());
            }
        }
        let root = state.paths.downloads.clone();
        let _ = tokio::task::spawn_blocking(move || {
            for item in &items {
                files::remove_item(&root, item);
            }
            for folder in &folders {
                files::remove_folder(&root, folder);
            }
        }).await;
    }

    pub(super) fn dir_of(job: &DownloadJob) -> ItemDir {
        ItemDir { id: job.id, folder: job.folder.clone() }
    }

    async fn download(state: &Arc<AppState>, job: &DownloadJob) -> Outcome {
        let dir = files::item_dir(&state.paths.downloads, &Self::dir_of(job));
        let mut known_total = job.files_total;
        let mut last_error = String::new();

        for (i, delay) in TRY_DELAYS.iter().enumerate() {
            tokio::time::sleep(*delay).await;
            let last_try = i + 1 == TRY_DELAYS.len();
            let error = match Self::try_download(state, job, &dir, &mut known_total, last_try).await {
                Ok(()) => return Outcome::Done,
                Err(TryError::LowDisk) => return Outcome::Wait(WaitReason::LowDisk),
                Err(TryError::Core(e)) => e,
            };
            warn!(id = job.id, attempt = i + 1, error = %error, "Chapter download attempt failed");
            // Extensions report a lost connection as any other script error.
            if !Self::is_online(state).await {
                return Outcome::Wait(WaitReason::Offline);
            }
            last_error = error.key_and_message().0.to_string();
            if last_error.starts_with("error.extension.") {
                break; // uninstalled: trying again won't help
            }
        }
        Outcome::Failed(last_error)
    }

    async fn try_download(
        state: &Arc<AppState>,
        job: &DownloadJob,
        dir: &Path,
        known_total: &mut Option<i64>,
        last_try: bool,
    ) -> Result<(), TryError> {
        files::prepare(dir)?;
        Self::save_cover(state, job).await;

        // It can be merged into another meanwhile.
        let cid = ContentRepository::current_cid(&state.pool, &job.cid).await?;
        let content = ContentRepository::get_content_by_cid(&state.pool, &cid).await?
            .ok_or_else(|| CoreError::NotFound("error.content.not_found".into()))?;
        let manager = &state.extension_manager;

        if content.content_type == ContentType::Novel {
            let html = manager.find_novel_html(&job.extension, &job.item_id).await?;
            if html.trim().is_empty() {
                return Err(CoreError::NotFound("error.download.empty_chapter".into()).into());
            }
            // Images are named after their position in the text, so another text means other images.
            let saved = tokio::fs::read(dir.join(files::NOVEL_FILE)).await.ok();
            if saved.as_deref() != Some(html.as_bytes()) {
                Self::start_over(dir)?;
                files::write(dir, files::NOVEL_FILE, html.as_bytes()).await?;
            }
            let wanted = files::novel_images(&html).into_iter().enumerate()
                .map(|(i, url)| WantedImage {
                    number: i + 1,
                    stem: (i + 1).to_string(),
                    query: ProxyQuery { url, referer: None, origin: None, user_agent: None },
                })
                .collect();
            return Self::save_images(state, job, dir, wanted, Some(html.len() as i64), last_try).await;
        }

        let pages = manager.find_manga_pages(&job.extension, &job.item_id).await?;
        if pages.is_empty() {
            return Err(CoreError::NotFound("error.download.empty_chapter".into()).into());
        }
        let total = pages.len() as i64;
        if known_total.replace(total).is_some_and(|known| known != total) {
            Self::start_over(dir)?;
        }
        let width = pages.len().to_string().len().max(3);
        let wanted = pages.into_iter().enumerate()
            .map(|(i, page)| WantedImage {
                number: i + 1,
                stem: format!("{:0width$}", i + 1),
                query: Self::page_query(page),
            })
            .collect();
        Self::save_images(state, job, dir, wanted, None, last_try).await
    }

    /// The chapter changed on the site since the last try.
    fn start_over(dir: &Path) -> std::io::Result<()> {
        disk::remove_dir(dir)?;
        std::fs::create_dir_all(dir)
    }

    /// `text`: size of a novel's text, already saved. Its images may be dead links nobody can
    /// load, so those are left out instead of failing the chapter; manga needs every page.
    async fn save_images(
        state: &Arc<AppState>,
        job: &DownloadJob,
        dir: &Path,
        wanted: Vec<WantedImage>,
        text: Option<i64>,
        last_try: bool,
    ) -> Result<(), TryError> {
        let saved = files::numbered(dir);
        let total = wanted.len() as i64 + text.is_some() as i64;
        let mut done = saved.len() as i64 + text.is_some() as i64;
        let mut size = saved.values().map(|f| f.size as i64).sum::<i64>() + text.unwrap_or(0);
        Self::report(state, job, done, total, size).await?;

        let min_free = Self::min_free(state).await;
        let mut downloads = stream::iter(
            wanted.into_iter()
                .filter(|w| !saved.contains_key(&w.number))
                .map(|w| Self::save_image(state.clone(), dir.to_path_buf(), w, min_free)),
        ).buffer_unordered(IMAGES_AT_ONCE);

        let mut failed = 0;
        let mut first_error = None;
        let mut left_out = None;
        while let Some(res) = downloads.next().await {
            match res {
                Ok(bytes) => size += bytes,
                Err(TryError::LowDisk) => return Err(TryError::LowDisk),
                Err(TryError::Core(e)) => {
                    let dead = matches!(e, CoreError::NotFound(_));
                    if text.is_none() || !(dead || last_try) {
                        first_error.get_or_insert(e);
                        failed += 1;
                        if failed >= MAX_FAILED_IMAGES {
                            break;
                        }
                        continue;
                    }
                    if !dead {
                        left_out.get_or_insert(e);
                    }
                }
            }
            done += 1;
            Self::report(state, job, done, total, size).await?;
        }

        match (first_error, left_out) {
            (Some(e), _) => Err(e.into()),
            // Without internet every link looks dead, so that isn't a reason to leave images out.
            (None, Some(e)) if !Self::is_online(state).await => Err(e.into()),
            _ => Ok(()),
        }
    }

    async fn save_image(state: Arc<AppState>, dir: PathBuf, image: WantedImage, min_free: u64) -> Result<i64, TryError> {
        if Self::low_disk(&state, min_free) {
            return Err(TryError::LowDisk);
        }
        let (bytes, ext) = Self::fetch_image(&state, image.query).await?;
        files::write(&dir, &format!("{}.{ext}", image.stem), &bytes).await?;
        Ok(bytes.len() as i64)
    }

    async fn fetch_image(state: &AppState, query: ProxyQuery) -> CoreResult<(Vec<u8>, &'static str)> {
        let res = tokio::time::timeout(IMAGE_TIMEOUT, ProxyService::handle_request(state, query))
            .await
            .map_err(|_| CoreError::Network("error.proxy.upstream_timeout".into()))??;
        match files::image_ext(&res.body, &res.content_type) {
            Some(ext) => Ok((res.body, ext)),
            None => Err(CoreError::Parse("error.download.not_an_image".into())),
        }
    }

    /// Same headers the reader sends.
    fn page_query(page: Page) -> ProxyQuery {
        let headers = page.headers.unwrap_or_default();
        let header = |name: &str| {
            headers.iter()
                .find(|(k, v)| k.eq_ignore_ascii_case(name) && !v.trim().is_empty())
                .map(|(_, v)| v.trim().to_string())
        };
        ProxyQuery {
            url: page.url.trim().to_string(),
            referer: header("referer"),
            origin: header("origin"),
            user_agent: header("user-agent"),
        }
    }

    /// Nice to have: a missing cover never fails a chapter, the title's next one tries again.
    pub(super) async fn save_cover(state: &AppState, job: &DownloadJob) {
        let root = &state.paths.downloads;
        if files::cover(root, &job.folder).is_some() {
            return;
        }
        let url = ContentRepository::get_full_content(&state.pool, &job.cid).await.ok().flatten()
            .and_then(|c| c.primary_metadata().and_then(|m| m.cover_image.clone()))
            .filter(|url| !url.is_empty());
        let Some(url) = url else { return };

        let query = ProxyQuery { url, referer: None, origin: None, user_agent: None };
        match Self::fetch_image(state, query).await {
            Ok((bytes, ext)) => {
                if let Err(e) = files::write(&root.join(&job.folder), &format!("cover.{ext}"), &bytes).await {
                    warn!(cid = %job.cid, error = ?e, "Failed to write the cover");
                }
            }
            Err(e) => warn!(cid = %job.cid, error = %e, "Failed to download the cover"),
        }
    }

    async fn report(state: &AppState, job: &DownloadJob, done: i64, total: i64, size: i64) -> CoreResult<()> {
        DownloadRepository::set_progress(&state.pool, job.id, done, total, size).await?;
        Self::emit(DownloadEvent::Progress {
            id: job.id,
            cid: job.cid.clone(),
            files_done: done,
            files_total: Some(total),
            size_bytes: size,
            speed: None,
        });
        Ok(())
    }

    pub(super) async fn min_free(state: &AppState) -> u64 {
        Self::storage_config(state).await.min_free_bytes.max(MIN_FREE_FLOOR)
    }

    async fn storage_config(state: &AppState) -> StorageConfig {
        ConfigRepository::get_active_user_config(&state.pool).await.map(|c| c.storage).unwrap_or_default()
    }

    pub(super) fn low_disk(state: &AppState, min_free: u64) -> bool {
        disk::free_space(&state.paths.downloads).is_ok_and(|free| free < min_free)
    }

    /// Any answer counts, even an error page: it only has to come from the internet.
    pub(super) async fn is_online(state: &AppState) -> bool {
        let probes = PROBE_URLS.map(|url| {
            state.http_client.head(url).timeout(Duration::from_secs(8)).send().boxed()
        });
        select_ok(probes).await.is_ok()
    }
}
