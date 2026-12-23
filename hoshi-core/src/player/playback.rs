//! Platform-agnostic playback core wrapping [`libmpv2::Mpv`].

use std::io::Write;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use libmpv2::{Mpv, MpvInitializer};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch, Notify, RwLock};
use tracing::{error, info, instrument, warn};

use crate::core_err;
use crate::error::CoreResult;

#[derive(Debug)]
pub enum RenderTarget {
    RenderApi,
    NativeWindow { wid: i64, gpu_context: &'static str },
}

#[derive(Debug, Clone, Serialize)]
pub struct Chapter {
    pub index: i64,
    pub title: Option<String>,
    pub time: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Track {
    pub id: i64,
    pub track_type: String, // "audio" | "video" | "sub"
    pub selected: bool,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    /// For video tracks in an HLS master playlist, the variant's nominal bitrate (bps).
    pub bitrate: Option<i64>,
    pub w: Option<i64>,
    pub h: Option<i64>,
}

#[derive(Debug)]
pub enum LoadMode {
    Replace,
    Append,
    AppendPlay,
}

impl LoadMode {
    fn as_str(&self) -> &'static str {
        match self {
            LoadMode::Replace => "replace",
            LoadMode::Append => "append",
            LoadMode::AppendPlay => "append-play",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct LoadSpec {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub subtitles: Vec<ExternalSubtitle>,
    pub chapters: Vec<EpisodeChapter>,
    pub start_position: Option<f64>,
    pub now_playing: Option<NowPlaying>,
}

#[derive(Debug, Clone)]
pub struct ExternalSubtitle {
    pub url: String,
    pub title: Option<String>,
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodeChapter {
    pub start: f64,
    pub end: f64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NowPlaying {
    pub cid: String,
    pub episode: i64,
    pub title: String,
    pub episode_title: String,
    pub cover_image: Option<String>,
    pub nsfw: bool,
    pub total_episodes: i64,
    pub user_id: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "data")]
pub enum PlaybackEvent {
    Position(f64),
    Buffered(f64),
    Eof,
    PauseChanged(bool),
    Error(String),
    /// External subtitles were added after the file loaded; the track list changed.
    SubtitlesAdded,
    /// mpv is waiting for data (opening, seeking or an empty buffer).
    Buffering(bool),
    /// The stream broke and mpv won't recover alone: no data for `STALL_TIMEOUT`, or
    /// it gave up on the rest of the file (sent instead of `Eof`). Load it again.
    Interrupted,
}

/// Short waits (most seeks) aren't worth a spinner.
const BUFFERING_DELAY: Duration = Duration::from_millis(500);
/// Longer than mpv's network-timeout, so its own reconnect gets a chance first.
const STALL_TIMEOUT: Duration = Duration::from_secs(20);

/// Tracks how long mpv has been waiting for data.
#[derive(Default)]
struct StallWatch {
    opening: bool,
    seeking: bool,
    cache_empty: bool,
    paused: bool,
    since: Option<Instant>,
    announced: bool,
    last_poll: Option<Instant>,
    /// Waiting time added up across short bursts of playback.
    waited: Duration,
    played: Duration,
    cache_mark: f64,
    reported: bool,
}

impl StallWatch {
    fn waiting(&self) -> bool {
        self.opening || self.seeking || self.cache_empty
    }

    fn recovered(&mut self) {
        self.waited = Duration::ZERO;
        self.reported = false;
    }

    /// Data still arriving means slow, not stuck.
    fn on_cache_time(&mut self, time: f64) {
        if (time - self.cache_mark).abs() >= 1.0 {
            self.cache_mark = time;
            self.recovered();
        }
    }

    /// (new buffering state to announce, stream just got stuck)
    fn poll(&mut self) -> (Option<bool>, bool) {
        let now = Instant::now();
        let elapsed = self.last_poll.replace(now).map_or(Duration::ZERO, |t| now - t);

        if !self.waiting() {
            self.since = None;
            self.played += elapsed;
            if self.played >= Duration::from_secs(5) { self.recovered(); }
            return (std::mem::take(&mut self.announced).then_some(false), false);
        }
        self.played = Duration::ZERO;
        // Opening is bounded by mpv's own timeouts and ends in an error.
        if !self.opening && !self.paused { self.waited += elapsed; }

        let since = *self.since.get_or_insert(now);
        let announce = !self.announced && now - since >= BUFFERING_DELAY;
        self.announced |= announce;
        let stuck = !self.reported && self.waited >= STALL_TIMEOUT;
        self.reported |= stuck;
        (announce.then_some(true), stuck)
    }
}

/// Only remote streams can be fixed by requesting them again.
fn is_remote(mpv: &Mpv) -> bool {
    mpv.get_property::<String>("path").is_ok_and(|p| p.starts_with("http"))
}

/// Failed segments are skipped, so a dead connection looks like the end of the video.
fn ended_early(mpv: &Mpv, position: f64) -> bool {
    let left = mpv.get_property::<f64>("duration").unwrap_or(0.0) - position;
    is_remote(mpv) && left > 30.0 && left > (left + position) * 0.05
}

// Opening subtitles together with the video can crash libmpv-android's mbedtls.
const DEFER_SUBTITLES: bool = cfg!(target_os = "android");

/// The last `Replace` load, and whether its video and subtitles finished opening.
#[derive(Default)]
struct OpenState {
    id: u64,
    url: String,
    opened: bool,
}

fn mark_opened(open_state: &watch::Sender<OpenState>, url: &str) {
    open_state.send_if_modified(|s| {
        let changed = !s.opened && s.url == url;
        s.opened |= changed;
        changed
    });
}

pub type ProtocolHook = Box<dyn Fn(&Mpv) -> libmpv2::Result<()> + Send + Sync>;

#[derive(Clone)]
pub struct PlaybackHandle {
    inner: Arc<RwLock<Option<Arc<Mpv>>>>,
    session: Arc<AtomicU64>,
    shutdown_notify: Arc<Notify>,
    chapters_files: Arc<Mutex<Vec<PathBuf>>>,
    load_counter: Arc<AtomicU64>,
    now_playing: Arc<Mutex<Option<NowPlaying>>>,
    queued_now_playing: Arc<Mutex<HashMap<String, NowPlaying>>>,
    /// External subtitles per file URL, added once mpv reports that file loaded.
    /// Adding them together with `loadfile` makes mpv open the video and the
    /// subtitles over HTTPS at the same time, which crashes inside the mbedtls
    /// bundled in libmpv-android's FFmpeg (its global setup is not thread-safe;
    /// constant on 32-bit TV boxes, rare on arm64 phones).
    pending_subtitles: Arc<Mutex<HashMap<String, Vec<ExternalSubtitle>>>>,
    open_state: Arc<watch::Sender<OpenState>>,
    events: broadcast::Sender<PlaybackEvent>,
    protocol_hooks: Arc<Mutex<Vec<ProtocolHook>>>,
    /// Whether the video surface should show mpv's output. Off after stop,
    /// EOF and playback errors, so surfaces that keep their last buffer
    /// (GtkGLArea) can clear it; back on when a file loads.
    surface_visible: Arc<watch::Sender<bool>>,
    paused: Arc<watch::Sender<bool>>,
}

impl PlaybackHandle {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(None)),
            session: Arc::new(AtomicU64::new(0)),
            shutdown_notify: Arc::new(Notify::new()),
            chapters_files: Arc::new(Mutex::new(Vec::new())),
            load_counter: Arc::new(AtomicU64::new(0)),
            now_playing: Arc::new(Mutex::new(None)),
            queued_now_playing: Arc::new(Mutex::new(HashMap::new())),
            pending_subtitles: Arc::new(Mutex::new(HashMap::new())),
            open_state: Arc::new(watch::channel(OpenState::default()).0),
            events: broadcast::channel(64).0,
            protocol_hooks: Arc::new(Mutex::new(vec![])),
            surface_visible: Arc::new(watch::channel(false).0),
            paused: Arc::new(watch::channel(false).0),
        }
    }

    pub fn add_protocol_hook(&self, hook: impl Fn(&Mpv) -> libmpv2::Result<()> + Send + Sync + 'static) {
        self.protocol_hooks.lock().unwrap().push(Box::new(hook));
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<PlaybackEvent> {
        self.events.subscribe()
    }

    pub fn now_playing(&self) -> Option<NowPlaying> {
        self.now_playing.lock().unwrap().clone()
    }

    pub fn subscribe_surface(&self) -> watch::Receiver<bool> {
        self.surface_visible.subscribe()
    }

    pub fn subscribe_paused(&self) -> watch::Receiver<bool> {
        self.paused.subscribe()
    }

    /// Waits until `url` and its subtitles are open, so another mpv can connect
    /// without racing them. False if it was stopped or replaced first.
    pub async fn wait_opened(&self, url: &str) -> bool {
        let mut rx = self.open_state.subscribe();
        let id = {
            let s = rx.borrow();
            if s.url != url { return false; }
            s.id
        };
        let result = match rx.wait_for(|s| s.id != id || s.opened).await {
            Ok(s) => s.id == id,
            Err(_) => false,
        };
        result
    }

    fn reset_open_state(&self, url: &str) {
        self.open_state.send_modify(|s| {
            *s = OpenState { id: s.id + 1, url: url.to_string(), opened: false };
        });
    }

    pub fn subscribe_shutdown(&self) -> Arc<Notify> {
        self.shutdown_notify.clone()
    }

    pub fn session(&self) -> u64 {
        self.session.load(Ordering::SeqCst)
    }

    /// Initializes the mpv core. Idempotent.
    ///
    /// `embed_wid`: native window handle mpv draws into (Windows); `None` uses the render API.
    /// It must be known before `mpv_initialize()`, since `wid` only applies to a new video output.
    #[instrument(skip(self))]
    pub async fn initialize(&self, target: RenderTarget) -> CoreResult<()> {
        let mut guard = self.inner.write().await;
        if guard.is_some() {
            warn!("playback core already initialized, ignoring duplicate initialize()");
            return Ok(());
        }

        let hooks = self.protocol_hooks.clone();
        let mpv = tokio::task::spawn_blocking(move || -> libmpv2::Result<Mpv> {
            let mpv = build_mpv(target)?;
            crate::diagnostics::log_mpv_once(&mpv);
            for hook in hooks.lock().unwrap().iter() {
                hook(&mpv)?;
            }
            Ok(mpv)
        })
            .await
            .map_err(|e| core_err!(Internal, "error.playback.init_failed", e))?
            .map_err(|e| core_err!(Internal, "error.playback.init_failed", e))?;

        let mpv = Arc::new(mpv);
        *guard = Some(mpv.clone());
        self.session.fetch_add(1, Ordering::SeqCst);

        spawn_event_loop(
            mpv,
            self.events.clone(),
            self.surface_visible.clone(),
            self.paused.clone(),
            self.now_playing.clone(),
            self.queued_now_playing.clone(),
            self.pending_subtitles.clone(),
            self.open_state.clone(),
        );

        info!("playback core initialized");
        Ok(())
    }

    #[instrument(skip(self))]
    pub async fn stop(&self) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;

        self.cleanup_chapters_files();
        *self.now_playing.lock().unwrap() = None;
        self.queued_now_playing.lock().unwrap().clear();
        self.pending_subtitles.lock().unwrap().clear();
        self.reset_open_state("");
        self.surface_visible.send_replace(false);

        self.run(move || -> libmpv2::Result<()> {
            mpv.command("stop", &[])?;
            mpv.set_property("vid", "no")
        })
            .await
    }

    #[instrument(skip(self))]
    pub async fn shutdown(&self) -> CoreResult<()> {
        let mut guard = self.inner.write().await;
        let Some(mpv) = guard.take() else {
            return Ok(());
        };
        drop(guard);

        self.shutdown_notify.notify_waiters();

        tokio::task::spawn_blocking(move || {
            if let Err(e) = mpv.command("quit", &[]) {
                warn!(?e, "failed to send quit to mpv during shutdown");
            }
            drop(mpv);
        })
            .await
            .map_err(|e| core_err!(Internal, "error.playback.shutdown_failed", e))?;

        self.cleanup_chapters_files();

        info!("playback core shut down");
        Ok(())
    }

    #[instrument(skip(self, spec))]
    pub async fn load(&self, spec: LoadSpec, mode: LoadMode) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;

        // Headers and user-agent go in as per-file loadfile options, not global
        // properties: a global would leak into whatever plays next and would be
        // overwritten for an already-queued entry by a later load.
        let mut other_headers = Vec::with_capacity(spec.headers.len());
        let mut user_agent: Option<String> = None;
        for (k, v) in &spec.headers {
            if k.eq_ignore_ascii_case("user-agent") {
                user_agent = Some(v.clone());
            } else {
                other_headers.push(mpv_list_escape(&format!("{k}: {v}")));
            }
        }

        // Replace clears the playlist, so older chapters files are dead. Append
        // modes leave earlier entries queued, which may still need theirs.
        if matches!(mode, LoadMode::Replace) {
            self.cleanup_chapters_files();
        }

        // Only a Replace changes what is playing right now. Appended entries are
        // remembered and promoted when mpv starts them (see spawn_event_loop).
        match (&mode, spec.now_playing.clone()) {
            (LoadMode::Replace, np) => {
                *self.now_playing.lock().unwrap() = np;
                self.queued_now_playing.lock().unwrap().clear();
            }
            (_, Some(np)) => {
                self.queued_now_playing.lock().unwrap().insert(spec.url.clone(), np);
            }
            (_, None) => {}
        }

        {
            let mut pending = self.pending_subtitles.lock().unwrap();
            if matches!(mode, LoadMode::Replace) {
                pending.clear();
                self.reset_open_state(&spec.url);
            }
            if DEFER_SUBTITLES && !spec.subtitles.is_empty() {
                pending.insert(spec.url.clone(), spec.subtitles.clone());
            }
        }

        let mut options: Vec<String> = Vec::new();

        // Always set both, even when empty, so a previous file's values never apply.
        options.push(format!("http-header-fields={}", mpv_list_escape(&other_headers.join(","))));
        options.push(format!("user-agent={}", mpv_list_escape(user_agent.as_deref().unwrap_or(""))));

        if let Some(start) = spec.start_position {
            if start > 0.0 {
                options.push(format!("start={start}"));
            }
        }

        let mut chapters_path: Option<PathBuf> = None;
        if !spec.chapters.is_empty() {
            let n = self.load_counter.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir()
                .join(format!("hoshi-chapters-{}-{}.ffmeta", self.session(), n));
            write_chapters_file(&spec.chapters, &path)
                .map_err(|e| core_err!(Internal, "error.playback.chapters_file_failed", e))?;
            options.push(format!("chapters-file={}", mpv_list_escape(&path.to_string_lossy())));
            self.chapters_files.lock().unwrap().push(path.clone());
            chapters_path = Some(path);
        }


        let options_str = options.join(",");
        let mode_str = mode.as_str();
        let url = spec.url;
        let pending_key = url.clone();
        let subtitles = if DEFER_SUBTITLES { Vec::new() } else { spec.subtitles };

        let result = self
            .run(move || -> libmpv2::Result<()> {
                mpv.set_property("vid", "auto")?;

                mpv.command("loadfile", &[&url, mode_str, "-1", &options_str])?;
                for sub in &subtitles {
                    let title = sub.title.as_deref().unwrap_or("");
                    let lang = sub.lang.as_deref().unwrap_or("");
                    let _ = mpv.command("sub-add", &[&sub.url, "auto", title, lang]);
                }
                Ok(())
            })
            .await;

        if result.is_err() {
            self.pending_subtitles.lock().unwrap().remove(&pending_key);
            if let Some(path) = chapters_path {
                self.chapters_files.lock().unwrap().retain(|p| p != &path);
                let _ = std::fs::remove_file(path);
            }
        }
        result
    }

    pub async fn load_stream(&self, url: String) -> CoreResult<()> {
        self.load(LoadSpec { url, ..Default::default() }, LoadMode::Replace).await
    }

    #[instrument(skip(self))]
    pub async fn set_lang_preferences(
        &self,
        slang: Option<String>,
        alang: Option<String>,
    ) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;
        self.run(move || -> libmpv2::Result<()> {
            mpv.set_property("slang", slang.unwrap_or_default())?;
            mpv.set_property("alang", alang.unwrap_or_default())?;
            Ok(())
        })
            .await
    }

    pub async fn set_options(&self, options: Vec<(String, String)>) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;
        self.run(move || -> libmpv2::Result<()> {
            for (key, value) in &options {
                mpv.set_property(key.as_str(), value.as_str())?;
            }
            Ok(())
        }).await
    }

    #[instrument(skip(self))]
    pub async fn toggle_pause(&self) -> CoreResult<bool> {
        let mpv = self.require_mpv().await?;
        self.run(move || -> libmpv2::Result<bool> {
            let paused: bool = mpv.get_property("pause").unwrap_or(false);
            mpv.set_property("pause", !paused)?;
            Ok(!paused)
        })
            .await
    }

    #[instrument(skip(self))]
    pub async fn set_paused(&self, paused: bool) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;
        self.run(move || mpv.set_property("pause", paused)).await
    }

    #[instrument(skip(self))]
    pub async fn set_volume(&self, volume: f64) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;
        self.run(move || mpv.set_property("volume", volume)).await
    }

    #[instrument(skip(self))]
    pub async fn volume(&self) -> CoreResult<f64> {
        let mpv = self.require_mpv().await?;
        self.run(move || mpv.get_property::<f64>("volume")).await
    }

    #[instrument(skip(self))]
    pub async fn set_muted(&self, muted: bool) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;
        self.run(move || mpv.set_property("mute", muted)).await
    }

    #[instrument(skip(self))]
    pub async fn muted(&self) -> CoreResult<bool> {
        let mpv = self.require_mpv().await?;
        self.run(move || mpv.get_property::<bool>("mute")).await
    }

    #[instrument(skip(self))]
    pub async fn seek(&self, target: f64, relative: bool) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;
        let mode = if relative { "relative" } else { "absolute" };
        let target_str = target.to_string();
        self.run(move || mpv.command("seek", &[&target_str, mode])).await
    }

    #[instrument(skip(self))]
    pub async fn position(&self) -> CoreResult<f64> {
        let mpv = self.require_mpv().await?;
        self.run(move || mpv.get_property::<f64>("time-pos")).await
    }

    #[instrument(skip(self))]
    pub async fn duration(&self) -> CoreResult<f64> {
        let mpv = self.require_mpv().await?;
        self.run(move || mpv.get_property::<f64>("duration")).await
    }

    #[instrument(skip(self))]
    pub async fn speed(&self) -> CoreResult<f64> {
        let mpv = self.require_mpv().await?;
        self.run(move || mpv.get_property::<f64>("speed")).await
    }

    #[instrument(skip(self))]
    pub async fn set_speed(&self, speed: f64) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;
        self.run(move || mpv.set_property("speed", speed)).await
    }

    #[instrument(skip(self))]
    pub async fn chapters(&self) -> CoreResult<Vec<Chapter>> {
        let mpv = self.require_mpv().await?;
        self.run(move || -> libmpv2::Result<Vec<Chapter>> {
            let count: i64 = mpv.get_property("chapter-list/count").unwrap_or(0);
            let mut chapters = Vec::with_capacity(count.max(0) as usize);
            for i in 0..count {
                let title: Option<String> =
                    mpv.get_property(&format!("chapter-list/{i}/title")).ok();
                let time: f64 = mpv
                    .get_property(&format!("chapter-list/{i}/time"))
                    .unwrap_or(0.0);
                chapters.push(Chapter { index: i, title, time });
            }
            Ok(chapters)
        })
            .await
    }

    #[instrument(skip(self))]
    pub async fn set_chapter(&self, index: i64) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;
        self.run(move || mpv.set_property("chapter", index)).await
    }

    #[instrument(skip(self))]
    pub async fn tracks(&self) -> CoreResult<Vec<Track>> {
        let mpv = self.require_mpv().await?;
        self.run(move || -> libmpv2::Result<Vec<Track>> {
            let count: i64 = mpv.get_property("track-list/count").unwrap_or(0);
            let mut tracks = Vec::with_capacity(count.max(0) as usize);
            for i in 0..count {
                let p = |suffix: &str| format!("track-list/{i}/{suffix}");
                let id: i64 = mpv.get_property(&p("id")).unwrap_or(-1);
                let track_type: String = mpv.get_property(&p("type")).unwrap_or_default();
                let selected: bool = mpv.get_property(&p("selected")).unwrap_or(false);
                let title: Option<String> = mpv.get_property(&p("title")).ok();
                let lang: Option<String> = mpv.get_property(&p("lang")).ok();
                let codec: Option<String> = mpv.get_property(&p("codec")).ok();
                let bitrate: Option<i64> = mpv.get_property(&p("demux-bitrate")).ok();
                let w: Option<i64> = mpv.get_property(&p("demux-w")).ok();
                let h: Option<i64> = mpv.get_property(&p("demux-h")).ok();
                tracks.push(Track { id, track_type, selected, title, lang, codec, bitrate, w, h });
            }
            Ok(tracks)
        })
            .await
    }

    /// `None` disables audio.
    pub async fn set_audio_track(&self, id: Option<i64>) -> CoreResult<()> {
        self.set_track_property("aid", id).await
    }

    pub async fn set_video_track(&self, id: Option<i64>) -> CoreResult<()> {
        self.set_track_property("vid", id).await
    }

    pub async fn set_subtitle_track(&self, id: Option<i64>) -> CoreResult<()> {
        self.set_track_property("sid", id).await
    }

    async fn set_track_property(&self, prop: &'static str, id: Option<i64>) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;
        self.run(move || match id {
            Some(id) => mpv.set_property(prop, id),
            None => mpv.set_property(prop, "no"),
        })
            .await
    }

    pub async fn mpv_handle(&self) -> CoreResult<Arc<Mpv>> {
        self.require_mpv().await
    }

    /// Like `mpv_handle`, without logging: for callers that expect mpv may not be up yet.
    pub async fn mpv_if_ready(&self) -> Option<Arc<Mpv>> {
        self.inner.read().await.clone()
    }

    /// Current frame as RGB; `with_subs` burns in the visible subtitles.
    pub async fn screenshot(&self, with_subs: bool) -> CoreResult<image::RgbImage> {
        let mpv = self.require_mpv().await?;
        let mode = if with_subs { "subtitles" } else { "video" };
        self.run(move || crate::player::frame::screenshot_raw(&mpv, mode).ok_or("screenshot-raw failed"))
            .await
    }

    async fn require_mpv(&self) -> CoreResult<Arc<Mpv>> {
        self.inner
            .read()
            .await
            .clone()
            .ok_or_else(|| core_err!(Internal, "error.playback.not_initialized"))
    }

    fn cleanup_chapters_files(&self) {
        for old in self.chapters_files.lock().unwrap().drain(..) {
            let _ = std::fs::remove_file(old);
        }
    }

    async fn run<F, T, E>(&self, f: F) -> CoreResult<T>
    where
        F: FnOnce() -> Result<T, E> + Send + 'static,
        T: Send + 'static,
        E: std::fmt::Debug + Send + 'static,
    {
        tokio::task::spawn_blocking(f)
            .await
            .map_err(|e| core_err!(Internal, "error.playback.command_failed", e))?
            .map_err(|e| core_err!(Internal, "error.playback.command_failed", e))
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    #[instrument(skip(self))]
    pub async fn attach_surface(&self, wid: i64) -> CoreResult<()> {
        #[cfg(target_os = "android")]
        let (gpu_context, vo) = ("android", "gpu");
        #[cfg(target_os = "ios")]
        let (gpu_context, vo) = ("moltenvk", "gpu-next");

        let mpv = self.require_mpv().await?;
        self.run(move || -> libmpv2::Result<()> {
            mpv.set_property("wid", wid)?;
            mpv.set_property("gpu-context", gpu_context)?;
            mpv.set_property("vo", vo)?;
            mpv.set_property("force-window", "yes")
        })
            .await
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    #[instrument(skip(self))]
    pub async fn detach_surface(&self) -> CoreResult<()> {
        let mpv = self.require_mpv().await?;
        self.run(move || -> libmpv2::Result<()> {
            mpv.set_property("vo", "null")?;
            mpv.set_property("force-window", "no")?;
            mpv.set_property("wid", 0i64)
        })
            .await
    }
}

impl Default for PlaybackHandle {
    fn default() -> Self {
        Self::new()
    }
}

fn spawn_event_loop(
    mpv: Arc<Mpv>,
    events: broadcast::Sender<PlaybackEvent>,
    surface_visible: Arc<watch::Sender<bool>>,
    paused_state: Arc<watch::Sender<bool>>,
    now_playing: Arc<Mutex<Option<NowPlaying>>>,
    queued_now_playing: Arc<Mutex<HashMap<String, NowPlaying>>>,
    pending_subtitles: Arc<Mutex<HashMap<String, Vec<ExternalSubtitle>>>>,
    open_state: Arc<watch::Sender<OpenState>>,
) {
    std::thread::spawn(move || {
        if let Err(e) = mpv.observe_property("time-pos", libmpv2::Format::Double, 1) {
            warn!(?e, "failed to observe time-pos, position events disabled");
        }
        if let Err(e) = mpv.observe_property("pause", libmpv2::Format::Flag, 2) {
            warn!(?e, "failed to observe pause, pause events disabled");
        }
        if let Err(e) = mpv.observe_property("demuxer-cache-time", libmpv2::Format::Double, 3) {
            warn!(?e, "failed to observe demuxer-cache-time, buffer events disabled");
        }

        if let Err(e) = mpv.observe_property("eof-reached", libmpv2::Format::Flag, 4) {
            warn!(?e, "failed to observe eof-reached, eof events disabled");
        }

        for (id, name) in [(20, "seeking"), (21, "paused-for-cache")] {
            let _ = mpv.observe_property(name, libmpv2::Format::Flag, id);
        }

        for (id, (name, format)) in [
            ("video-codec", libmpv2::Format::String),
            ("hwdec-current", libmpv2::Format::String),
            ("width", libmpv2::Format::Int64),
            ("height", libmpv2::Format::Int64),
        ].into_iter().enumerate() {
            let _ = mpv.observe_property(name, format, 5 + id as u64);
        }

        let mut video: HashMap<&str, String> = HashMap::new();
        let mut last_video = None;
        let mut stall = StallWatch::default();
        let mut position = 0.0;
        loop {
            let (buffering, stuck) = stall.poll();
            if let Some(on) = buffering {
                let _ = events.send(PlaybackEvent::Buffering(on));
            }
            if stuck && is_remote(&mpv) {
                warn!(position, "stream stalled");
                let _ = events.send(PlaybackEvent::Interrupted);
            }
            match mpv.wait_event(if stall.waiting() { 0.25 } else { 1.0 }) {
                Some(Ok(libmpv2::events::Event::PropertyChange { name: name @ ("seeking" | "paused-for-cache"), change, .. })) => {
                    let on = matches!(change, libmpv2::events::PropertyData::Flag(true));
                    if name == "seeking" { stall.seeking = on } else { stall.cache_empty = on }
                }
                Some(Ok(libmpv2::events::Event::StartFile)) => {
                    stall = StallWatch { opening: true, paused: stall.paused, announced: stall.announced, ..Default::default() };
                    position = 0.0;
                }
                Some(Ok(libmpv2::events::Event::EndFile(_))) => stall.opening = false,
                Some(Ok(libmpv2::events::Event::PropertyChange {
                            name: "time-pos",
                            change: libmpv2::events::PropertyData::Double(pos),
                            ..
                        })) => {
                    position = pos;
                    let _ = events.send(PlaybackEvent::Position(pos));
                }
                Some(Ok(libmpv2::events::Event::PropertyChange {
                            name: "pause",
                            change: libmpv2::events::PropertyData::Flag(paused),
                            ..
                        })) => {
                    stall.paused = paused;
                    paused_state.send_replace(paused);
                    let _ = events.send(PlaybackEvent::PauseChanged(paused));
                }
                Some(Ok(libmpv2::events::Event::PropertyChange {
                            name: "demuxer-cache-time",
                            change: libmpv2::events::PropertyData::Double(cache_time),
                            ..
                        })) => {
                    stall.on_cache_time(cache_time);
                    if cache_time >= 0.0 {
                        let _ = events.send(PlaybackEvent::Buffered(cache_time));
                    }
                }
                Some(Ok(libmpv2::events::Event::PropertyChange {
                            name: "eof-reached",
                            change: libmpv2::events::PropertyData::Flag(eof),
                            ..
                        })) => {
                    // keep-open leaves the last frame up; seeking back un-sets eof.
                    surface_visible.send_replace(!eof);
                    if eof && ended_early(&mpv, position) {
                        warn!(position, "stream ended early");
                        let _ = events.send(PlaybackEvent::Interrupted);
                    } else if eof {
                        let _ = events.send(PlaybackEvent::Eof);
                    }
                }
                // A queued (appended) entry just started: it is now what's playing.
                Some(Ok(libmpv2::events::Event::FileLoaded)) => {
                    stall.opening = false;
                    surface_visible.send_replace(true);
                    if let Ok(path) = mpv.get_property::<String>("path") {
                        if let Some(np) = queued_now_playing.lock().unwrap().remove(&path) {
                            *now_playing.lock().unwrap() = Some(np);
                        }
                        // The video is open now, so its HTTPS setup is done and the
                        // subtitles no longer race it (see PlaybackHandle::pending_subtitles).
                        let subs = pending_subtitles.lock().unwrap().remove(&path);
                        if let Some(subs) = subs {
                            add_subtitles(mpv.clone(), path, subs, events.clone(), open_state.clone());
                        } else {
                            mark_opened(&open_state, &path);
                        }
                    }
                }
                Some(Ok(libmpv2::events::Event::PropertyChange { name, change, .. }))
                    if matches!(name, "video-codec" | "hwdec-current" | "width" | "height") =>
                {
                    let value = match change {
                        libmpv2::events::PropertyData::Str(s) => s.to_string(),
                        libmpv2::events::PropertyData::Int64(n) => n.to_string(),
                        _ => continue,
                    };
                    video.insert(name, value);
                    let get = |k: &str| video.get(k).cloned();
                    let current = (get("video-codec"), get("hwdec-current"), get("width"), get("height"));
                    if let (Some(codec), Some(hwdec), Some(w), Some(h)) = &current {
                        if last_video.as_ref() != Some(&current) {
                            info!(%codec, resolution = %format!("{w}x{h}"), %hwdec, "Video decoding");
                            last_video = Some(current);
                        }
                    }
                }
                Some(Ok(libmpv2::events::Event::Shutdown)) => break,
                Some(Err(e)) => {
                    warn!(?e, "mpv event error");
                    stall.opening = false;
                    surface_visible.send_replace(false);
                    let _ = events.send(PlaybackEvent::Error(format!("{e:?}")));
                }
                _ => continue,
            }
        }
    });
}

fn add_subtitles(
    mpv: Arc<Mpv>,
    path: String,
    subs: Vec<ExternalSubtitle>,
    events: broadcast::Sender<PlaybackEvent>,
    open_state: Arc<watch::Sender<OpenState>>,
) {
    std::thread::spawn(move || {
        for sub in &subs {
            let title = sub.title.as_deref().unwrap_or("");
            let lang = sub.lang.as_deref().unwrap_or("");
            if let Err(e) = mpv.command("sub-add", &[&sub.url, "auto", title, lang]) {
                warn!(?e, lang, "failed to add external subtitle");
            }
        }
        mark_opened(&open_state, &path);
        let _ = events.send(PlaybackEvent::SubtitlesAdded);
    });
}

/// mpv only returns an error code, so name the rejected option in the log.
fn set_opt<T: libmpv2::SetData>(init: &MpvInitializer, name: &str, value: T) -> libmpv2::Result<()> {
    init.set_option(name, value).map_err(|e| {
        error!(option = name, ?e, "mpv rejected option");
        e
    })
}

fn build_mpv(target: RenderTarget) -> libmpv2::Result<Mpv> {
    unsafe {
        let c_locale = std::ffi::CString::new("C").expect("no interior nul");
        libc::setlocale(libc::LC_NUMERIC, c_locale.as_ptr());
    }

    Mpv::with_initializer(move |init: MpvInitializer| {
        match target {
            RenderTarget::RenderApi => {
                set_opt(&init, "vo", "libmpv")?;
            }
            RenderTarget::NativeWindow { wid, gpu_context } => {
                // MoltenVK (iOS) is a Vulkan context, which gpu-next handles best.
                if gpu_context == "moltenvk" {
                    set_opt(&init, "vo", "gpu-next")?;
                    set_opt(&init, "gpu-api", "vulkan")?;
                } else {
                    set_opt(&init, "vo", "gpu")?;
                }
                set_opt(&init, "gpu-context", gpu_context)?;
                set_opt(&init, "wid", wid)?;
            }
        }

        set_opt(&init, "hwdec", "auto-safe")?;
        set_opt(&init, "keep-open", "yes")?;
        set_opt(&init, "idle", "yes")?;
        set_opt(&init, "deband", "yes")?;
        // Only exists in mpv builds with Lua (MPVKit's iOS build has none).
        let _ = init.set_option("ytdl", "no");
        set_opt(&init, "demuxer-lavf-o", "multiple_requests=1,seg_max_retry=3")?;
        // The default minute reads as a frozen player when a phone switches networks.
        set_opt(&init, "network-timeout", 15i64)?;

        Ok(())
    })
}

fn mpv_list_escape(value: &str) -> String {
    format!("%{}%{}", value.len(), value)
}

fn write_chapters_file(chapters: &[EpisodeChapter], path: &Path) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    writeln!(f, ";FFMETADATA1")?;
    for c in chapters {
        let start_ms = (c.start * 1000.0).round() as i64;
        let end_ms = (c.end * 1000.0).round() as i64;
        writeln!(f, "[CHAPTER]")?;
        writeln!(f, "TIMEBASE=1/1000")?;
        writeln!(f, "START={start_ms}")?;
        writeln!(f, "END={end_ms}")?;
        writeln!(f, "title={}", escape_ffmetadata(&c.title))?;
    }
    Ok(())
}

fn escape_ffmetadata(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(ch, '=' | ';' | '#' | '\\' | '\n') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}