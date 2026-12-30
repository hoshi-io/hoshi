use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use dashmap::DashMap;
use librqbit::api::TorrentIdOrHash;
use librqbit::AddTorrentResponse;
use tokio::sync::{Mutex, Notify, RwLock};
use tracing::{info, warn};

use crate::config::types::{StorageConfig, TorrentConfig, UserConfig};
use crate::core_err;
use crate::error::{CoreError, CoreResult};
use crate::storage::cache::{self, CachedDir};
use crate::storage::disk;
use crate::storage::types::{CacheClearResult, CacheEntry, CacheEntryState, CacheFile, CacheStats};
use crate::torrent::parser::files::{is_pack, select_file, select_file_in_pack, TorrentFile};
use crate::torrent::parser::matcher::TargetDescriptor;
use crate::torrent::saving::ResolvedTorrent;
use crate::torrent::types::{Lingering, StreamSession, TorrentLiveStats};

pub(super) const METADATA_TIMEOUT: Duration = Duration::from_secs(45);
const INIT_TIMEOUT: Duration = Duration::from_secs(60);
const REAP_INTERVAL: Duration = Duration::from_secs(60);
/// How much of the next episode to fetch ahead: enough for mpv to open it and
/// play the first seconds, plus the tail where MKV/MP4 keep their index.
const PREFETCH_HEAD: u64 = 32 * 1024 * 1024;
const PREFETCH_TAIL: u64 = 4 * 1024 * 1024;
const PREFETCH_TIMEOUT: Duration = Duration::from_secs(180);

pub struct AddedStream {
    pub session_id: String,
    pub total_size: u64,
    pub is_pack: bool,
}

#[derive(Clone)]
pub struct TorrentHandle(pub(super) Arc<Inner>);

// libmpv2 wraps protocol callbacks in catch_unwind, but release builds use
// panic = "abort", so the callbacks in mpv_protocol.rs must never panic.
impl std::panic::RefUnwindSafe for TorrentHandle {}

pub(super) struct Inner {
    pub(super) data_dir: PathBuf,
    config: RwLock<TorrentConfig>,
    pub(super) limits: RwLock<StorageConfig>,
    /// False until a real user config has been pushed in. The reaper
    /// refuses to delete anything while this is false.
    config_synced: AtomicBool,
    pub(super) session: tokio::sync::OnceCell<Arc<librqbit::Session>>,
    rt: tokio::runtime::Handle,
    pub(super) streams: DashMap<String, StreamSession>,
    /// Torrents kept running after playback (stop_seeding_on_playback_end = false).
    pub(super) lingering: DashMap<usize, Lingering>,
    /// Episodes being saved, by download id. See `saving.rs`.
    pub(super) saving: DashMap<i64, StreamSession>,
    pub(super) kept: std::sync::RwLock<HashMap<String, HashSet<String>>>,
    pub(super) resolved: DashMap<String, ResolvedTorrent>,
    /// Held for the whole of add_magnet; the reaper try_locks it.
    pub(super) gate: Mutex<()>,
    shutdown: Notify,
}

impl TorrentHandle {

    pub fn new(data_dir: PathBuf) -> Self {
        Self(Arc::new(Inner {
            data_dir,
            config: RwLock::new(TorrentConfig::default()),
            limits: RwLock::new(StorageConfig::default()),
            config_synced: AtomicBool::new(false),
            session: tokio::sync::OnceCell::new(),
            rt: tokio::runtime::Handle::current(),
            streams: DashMap::new(),
            lingering: DashMap::new(),
            saving: DashMap::new(),
            kept: Default::default(),
            resolved: DashMap::new(),
            gate: Mutex::new(()),
            shutdown: Notify::new(),
        }))
    }

    pub fn stats(&self, session_id: &str) -> Option<TorrentLiveStats> {
        let torrent = self.0.streams.get(session_id)?.torrent.clone();
        let v = serde_json::to_value(torrent.stats()).ok()?;

        let u = |p: &str| v.pointer(p).and_then(|x| x.as_u64()).unwrap_or(0);
        // librqbit's "mbps" is MiB/s despite the name
        let bps = |p: &str| {
            (v.pointer(p).and_then(|x| x.as_f64()).unwrap_or(0.0) * 1024.0 * 1024.0) as u64
        };

        Some(TorrentLiveStats {
            state: v.pointer("/state").and_then(|s| s.as_str()).unwrap_or("unknown").to_owned(),
            progress_bytes: u("/progress_bytes"),
            total_bytes: u("/total_bytes"),
            download_bps: bps("/live/download_speed/mbps"),
            upload_bps: bps("/live/upload_speed/mbps"),
            peers: u("/live/snapshot/peer_stats/live"),
        })
    }

    pub async fn update_config(&self, config: &UserConfig) {
        if let Some(session) = self.0.session.get() {
            Self::apply_rate_limits(session, &config.torrent);
        }
        *self.0.config.write().await = config.torrent.clone();
        *self.0.limits.write().await = config.storage.clone();
        self.0.config_synced.store(true, Ordering::Release);
    }

    fn apply_rate_limits(session: &librqbit::Session, config: &TorrentConfig) {
        let to_bps = |kib: Option<u32>| kib.and_then(|k| NonZeroU32::new(k.saturating_mul(1024)));
        session.ratelimits.set_download_bps(to_bps(config.download_rate_limit_kbps));
        session.ratelimits.set_upload_bps(to_bps(config.upload_rate_limit_kbps));
    }

    pub(super) async fn ensure_session(&self) -> CoreResult<&Arc<librqbit::Session>> {
        self.0.session.get_or_try_init(|| async {
            // librqbit's default DHT state path needs an OS config dir, which Android doesn't have.
            let dht_file = self.0.data_dir.parent().unwrap_or(&self.0.data_dir).join("dht.json");
            let opts = librqbit::SessionOptions {
                dht: Some(librqbit::DhtSessionConfig {
                    persistence: Some(librqbit::dht::DhtPersistenceConfig {
                        config_filename: Some(dht_file),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let session = librqbit::Session::new_with_opts(self.0.data_dir.clone(), opts)
                .await
                .map_err(|e| core_err!(Internal, "error.torrent.session_init_failed", e))?;
            Self::apply_rate_limits(&session, &*self.0.config.read().await);
            Ok::<_, CoreError>(session)
        }).await
    }

    pub async fn add_magnet(
        &self,
        magnet: &str,
        target: Option<&TargetDescriptor>,
        pack_only: bool,
    ) -> CoreResult<AddedStream> {
        let dir = magnet_key(magnet)
            .ok_or_else(|| core_err!(BadRequest, "error.torrent.invalid_magnet"))?;

        let _gate = self.0.gate.lock().await;

        let config = self.0.config.read().await.clone();

        // During an episode switch the old and new sessions briefly coexist
        // (the old one is stopped after mpv moves on), so a cap below 2
        // would reject every switch.
        if self.0.streams.len() >= config.max_concurrent_torrents.max(2) {
            return Err(core_err!(BadRequest, "error.torrent.concurrency_limit_reached"));
        }

        self.reap_inner(Some(&dir)).await;

        if disk::free_space(&self.0.data_dir)? < self.0.limits.read().await.min_free_bytes {
            return Err(core_err!(BadRequest, "error.torrent.insufficient_disk_space"));
        }

        let session = self.ensure_session().await?;

        // add_torrent resolves magnet metadata from peers/DHT and has no
        // timeout of its own. Dropping the future on timeout cancels it.
        let response = tokio::time::timeout(
            METADATA_TIMEOUT,
            session.add_torrent(
                librqbit::AddTorrent::from_url(magnet),
                Some(librqbit::AddTorrentOptions {
                    output_folder: Some(self.0.data_dir.join(&dir).to_string_lossy().into_owned()),
                    overwrite: true, // re-adding a cached torrent must reuse its files
                    // Start paused: otherwise librqbit begins downloading every
                    // file of a batch before we know which one we want.
                    paused: true,
                    ..Default::default()
                }),
            ),
        )
            .await
            .map_err(|_| core_err!(BadRequest, "error.torrent.metadata_timeout"))?
            .map_err(|e| core_err!(Internal, "error.torrent.add_failed", e))?;

        let (torrent_id, torrent) = match response {
            AddTorrentResponse::Added(id, h) | AddTorrentResponse::AlreadyManaged(id, h) => (id, h),
            _ => return Err(core_err!(Internal, "error.torrent.add_failed_no_handle")),
        };

        self.0.lingering.remove(&torrent_id);

        let (file_index, file_len, pack) = match self
            .prepare_torrent(session, &torrent, torrent_id, target, pack_only)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                if !self.in_use(torrent_id) {
                    let kept = self.0.kept.read().unwrap().contains_key(&dir);
                    self.release_torrent(torrent_id, !kept).await;
                }
                return Err(e);
            }
        };

        let session_id = uuid::Uuid::new_v4().to_string();
        self.0.streams.insert(
            session_id.clone(),
            StreamSession { torrent, torrent_id, dir, file_index, file_len },
        );

        Ok(AddedStream { session_id, total_size: file_len, is_pack: pack })
    }

    async fn prepare_torrent(
        &self,
        session: &Arc<librqbit::Session>,
        torrent: &Arc<librqbit::ManagedTorrent>,
        torrent_id: usize,
        target: Option<&TargetDescriptor>,
        pack_only: bool,
    ) -> CoreResult<(usize, u64, bool)> {
        // Also returns for a torrent that is merely paused.
        tokio::time::timeout(INIT_TIMEOUT, torrent.wait_until_initialized())
            .await
            .map_err(|_| core_err!(BadRequest, "error.torrent.init_timeout"))?
            .map_err(|e| core_err!(Internal, "error.torrent.metadata_resolve_failed", e))?;

        let files = torrent_files(torrent)?;

        let picked = match (pack_only, target) {
            (true, Some(t)) => select_file_in_pack(&files, t),
            _ => select_file(&files, target),
        };
        let file_index = picked
            .ok_or_else(|| core_err!(BadRequest, "error.torrent.episode_not_in_torrent"))?;
        let file_len = files[file_index].len;
        info!(file = %files[file_index].path, "torrent file selected");

        // Only this file, plus whatever other live sessions on the same torrent
        // still read (the old episode while switching) or save.
        let mut selected = self.selected_files(torrent_id);
        selected.insert(file_index);
        session
            .update_only_files(torrent, &selected)
            .await
            .map_err(|e| core_err!(Internal, "error.torrent.add_failed", e))?;

        if torrent.is_paused() {
            session
                .unpause(torrent)
                .await
                .map_err(|e| core_err!(Internal, "error.torrent.add_failed", e))?;
        }
        Ok((file_index, file_len, is_pack(&files)))
    }

    /// Fetches the start and end of `target`'s file so the next episode opens without waiting.
    /// Returns false when the torrent isn't a pack containing that episode.
    pub fn prefetch_episode(&self, session_id: &str, target: &TargetDescriptor) -> CoreResult<bool> {
        let Some((torrent, current)) = self.0.streams.get(session_id).map(|s| (s.torrent.clone(), s.file_index)) else {
            return Ok(false);
        };
        let files = torrent_files(&torrent)?;
        let Some(index) = select_file_in_pack(&files, target).filter(|i| *i != current) else {
            return Ok(false);
        };
        let len = files[index].len;
        info!(file = %files[index].path, "prefetching next episode");

        self.0.rt.spawn(async move {
            match tokio::time::timeout(PREFETCH_TIMEOUT, prefetch_spans(torrent, index, len)).await {
                Ok(Ok(())) => info!(index, "next episode prefetched"),
                Ok(Err(e)) => warn!(index, error = %e, "next episode prefetch failed"),
                Err(_) => warn!(index, "next episode prefetch timed out"),
            }
        });
        Ok(true)
    }

    pub(super) fn selected_files(&self, torrent_id: usize) -> HashSet<usize> {
        let streamed = self.0.streams.iter().filter(|s| s.torrent_id == torrent_id).map(|s| s.file_index);
        let saved = self.0.saving.iter().filter(|s| s.torrent_id == torrent_id).map(|s| s.file_index);
        streamed.chain(saved).collect()
    }

    pub fn runtime(&self) -> tokio::runtime::Handle {
        self.0.rt.clone()
    }

    /// Sync lookup, called from mpv's demuxer thread (not an async context).
    pub fn lookup_session(
        &self,
        session_id: &str,
    ) -> Option<(Arc<librqbit::ManagedTorrent>, usize, u64, tokio::runtime::Handle)> {
        self.0.streams.get(session_id).map(|s| {
            (s.torrent.clone(), s.file_index, s.file_len, self.0.rt.clone())
        })
    }

    pub(super) fn in_use(&self, torrent_id: usize) -> bool {
        self.0.streams.iter().any(|s| s.torrent_id == torrent_id)
            || self.0.saving.iter().any(|s| s.torrent_id == torrent_id)
    }

    /// `delete_files = false` keeps the data on disk as a cache for rewatches.
    pub(super) async fn release_torrent(&self, torrent_id: usize, delete_files: bool) {
        self.0.lingering.remove(&torrent_id);
        let Some(session) = self.0.session.get() else { return };
        if let Err(e) = session.delete(TorrentIdOrHash::Id(torrent_id), delete_files).await {
            warn!(torrent_id, error = ?e, "failed to release torrent from session");
        }
    }

    pub async fn remove_session(&self, session_id: &str) -> CoreResult<()> {
        let Some((_, s)) = self.0.streams.remove(session_id) else {
            return Ok(());
        };

        // Another live session (episode switch, the same magnet loaded twice,
        // or an episode to save) still needs it. Stop fetching the file this session read.
        let kept = self.is_kept(&s.dir);
        if self.in_use(s.torrent_id) || kept {
            if let Some(session) = self.0.session.get() {
                // Wait out an in-flight add_magnet so its new session is counted.
                let _gate = self.0.gate.lock().await;
                let selected = self.selected_files(s.torrent_id);
                if !selected.is_empty() {
                    if let Err(e) = session.update_only_files(&s.torrent, &selected).await {
                        warn!(torrent_id = s.torrent_id, error = ?e, "failed to narrow file selection");
                    }
                } else if kept {
                    // Paused, not released: adding it again checks everything it has on disk.
                    let _ = session.pause(&s.torrent).await;
                    cache::mark_used(&self.0.data_dir.join(&s.dir)).await;
                }
            }
            return Ok(());
        }

        let stop_seeding = self.0.config.read().await.stop_seeding_on_playback_end;
        let delete_files = self.0.limits.read().await.cache_ttl_seconds == 0;

        if !delete_files {
            cache::mark_used(&self.0.data_dir.join(&s.dir)).await;
        }

        // Saved while it was watched: its file isn't here anymore, so there's nothing to share.
        let moved = torrent_files(&s.torrent).is_ok_and(|files| {
            files.get(s.file_index).is_some_and(|f| !self.0.data_dir.join(&s.dir).join(&f.path).exists())
        });
        if moved {
            self.clean_after_saving(&s.dir).await;
            return Ok(());
        }

        if stop_seeding || delete_files {
            self.release_torrent(s.torrent_id, delete_files).await;
        } else {
            self.0.lingering.insert(
                s.torrent_id,
                Lingering { since: Instant::now(), dir: s.dir },
            );
        }
        Ok(())
    }

    pub fn spawn_reaper(&self) {
        let this = self.clone();
        self.0.rt.spawn(async move {
            let mut tick = tokio::time::interval(REAP_INTERVAL);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            tick.tick().await; // first tick is immediate; skip it
            loop {
                tokio::select! {
                    _ = tick.tick() => this.reap_once().await,
                    _ = this.0.shutdown.notified() => break,
                }
            }
        });
    }

    async fn reap_once(&self) {
        let Ok(_gate) = self.0.gate.try_lock() else { return };
        self.reap_inner(None).await;
    }

    /// Caller must hold `gate` (or be `reap_once`, which takes it).
    async fn reap_inner(&self, extra_protected: Option<&str>) {
        if !self.0.config_synced.load(Ordering::Acquire) {
            return; // never delete user data based on default settings
        }
        let limits = self.0.limits.read().await.clone();
        let ttl = Duration::from_secs(limits.cache_ttl_seconds);

        let expired: Vec<usize> = self.0.lingering.iter()
            .filter(|l| l.value().since.elapsed() >= ttl)
            .map(|l| *l.key())
            .collect();
        for id in expired {
            if !self.in_use(id) {
                self.release_torrent(id, false).await;
            }
        }

        let mut protected = self.active_dirs();
        protected.extend(self.lingering_dirs());
        protected.extend(extra_protected.map(str::to_owned));

        let scan = self.scanner(false);
        let evict = move || {
            let entries = scan();
            cache::evict(entries, &protected, ttl, limits.max_cache_bytes);
        };
        if let Err(e) = tokio::task::spawn_blocking(evict).await {
            warn!(error = ?e, "torrent cache eviction task failed");
        }
    }

    pub async fn shutdown(&self) -> CoreResult<()> {
        self.0.shutdown.notify_one();
        if let Some(session) = self.0.session.get() {
            session.stop().await;
        }
        Ok(())
    }

    pub fn cache_dir(&self) -> &Path {
        &self.0.data_dir
    }

    fn active_dirs(&self) -> HashSet<String> {
        let mut dirs: HashSet<String> = self.0.streams.iter().map(|s| s.dir.clone()).collect();
        dirs.extend(self.0.saving.iter().map(|s| s.dir.clone()));
        dirs.extend(self.0.kept.read().unwrap().keys().cloned());
        dirs
    }

    fn lingering_dirs(&self) -> HashSet<String> {
        self.0.lingering.iter().map(|l| l.value().dir.clone()).collect()
    }

    fn state_of(key: &str, active: &HashSet<String>, seeding: &HashSet<String>) -> CacheEntryState {
        if active.contains(key) {
            CacheEntryState::Active
        } else if seeding.contains(key) {
            CacheEntryState::Seeding
        } else {
            CacheEntryState::Cached
        }
    }

    /// Lists the cache, leaving out the files of episodes being saved.
    fn scanner(&self, with_files: bool) -> impl FnOnce() -> Vec<CachedDir> + Send + 'static {
        let root = self.0.data_dir.clone();
        let kept = self.0.kept.read().unwrap().clone();
        let streaming: HashSet<String> = self.0.streams.iter().map(|s| s.dir.clone()).collect();
        move || {
            let mut entries = cache::scan(&root, with_files || !kept.is_empty(), is_cache_dir_name);
            entries.retain_mut(|e| {
                let Some(saving) = kept.get(&e.key) else { return true };
                e.files.retain(|f| !saving.contains(&f.path));
                e.size = e.files.iter().map(|f| f.size).sum();
                streaming.contains(&e.key) || cache::was_used(&e.path)
            });
            entries
        }
    }

    async fn scan(&self, with_files: bool) -> CoreResult<Vec<CachedDir>> {
        tokio::task::spawn_blocking(self.scanner(with_files))
            .await
            .map_err(|e| core_err!(Internal, "error.storage.cache_scan_failed", e))
    }

    pub async fn cache_stats(&self) -> CoreResult<CacheStats> {
        let scanned = self.scan(false).await?;
        Ok(CacheStats {
            used_bytes: scanned.iter().map(|e| e.size).sum(),
            entry_count: scanned.len(),
        })
    }

    pub async fn list_cache(&self) -> CoreResult<Vec<CacheEntry>> {
        let scanned = self.scan(true).await?;
        let active = self.active_dirs();
        let seeding = self.lingering_dirs();

        Ok(scanned
            .into_iter()
            .map(|e| CacheEntry {
                state: Self::state_of(&e.key, &active, &seeding),
                name: display_name(&e.key, &e.files),
                size_bytes: e.size,
                last_used_ms: e
                    .last_used
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0),
                key: e.key,
                files: e.files,
                used_by: Vec::new(),
            })
            .collect())
    }

    pub async fn delete_cache_entry(&self, key: &str) -> CoreResult<u64> {
        // `key` becomes a path component, so it must be a bare info-hash.
        let key = key.to_ascii_lowercase();
        if !is_cache_dir_name(&key) {
            return Err(core_err!(BadRequest, "error.storage.invalid_cache_key"));
        }

        let _gate = self.0.gate.lock().await;

        if self.active_dirs().contains(&key) {
            return Err(core_err!(BadRequest, "error.storage.cache_entry_in_use"));
        }

        let path = self.0.data_dir.join(&key);
        if !path.is_dir() {
            return Err(core_err!(BadRequest, "error.storage.cache_entry_not_found"));
        }

        // Measure first: releasing a seeding torrent may already remove files.
        let size = {
            let p = path.clone();
            tokio::task::spawn_blocking(move || disk::dir_stats(&p).0)
                .await
                .map_err(|e| core_err!(Internal, "error.storage.cache_scan_failed", e))?
        };

        let seeding_ids: Vec<usize> = self.0.lingering.iter()
            .filter(|l| l.value().dir == key)
            .map(|l| *l.key())
            .collect();
        for id in seeding_ids {
            self.release_torrent(id, true).await;
        }

        tokio::task::spawn_blocking(move || disk::remove_dir(&path))
            .await
            .map_err(|e| core_err!(Internal, "error.storage.cache_delete_failed", e))?
            .map_err(|e| core_err!(Internal, "error.storage.cache_delete_failed", e))?;

        info!(dir = %key, bytes = size, "deleted torrent cache entry");
        Ok(size)
    }

    pub async fn clear_cache(&self) -> CoreResult<CacheClearResult> {
        let _gate = self.0.gate.lock().await;

        let active = self.active_dirs();
        let scanned = self.scan(false).await?; // sizes before anything is released

        let seeding: Vec<(usize, String)> = self.0.lingering.iter()
            .map(|l| (*l.key(), l.value().dir.clone()))
            .collect();
        for (id, dir) in seeding {
            if !active.contains(&dir) {
                self.release_torrent(id, true).await;
            }
        }

        tokio::task::spawn_blocking(move || cache::clear(scanned, &active))
            .await
            .map_err(|e| core_err!(Internal, "error.storage.cache_delete_failed", e))
    }
}


/// The info-hash of a magnet, lowercased and [a-z0-9] only: also the torrent's cache folder name.
pub fn magnet_key(magnet: &str) -> Option<String> {
    let query = magnet.strip_prefix("magnet:?")?;
    query
        .split('&')
        .find_map(|kv| {
            kv.strip_prefix("xt=urn:btih:")
                .or_else(|| kv.strip_prefix("xt=urn%3Abtih%3A"))
        })
        .map(|h| h.to_ascii_lowercase())
        .filter(|h| is_cache_dir_name(h))
}

fn is_cache_dir_name(name: &str) -> bool {
    (name.len() == 40 || name.len() == 32) && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Batch torrents: their shared top folder. Otherwise: the largest file's name.
fn display_name(key: &str, files: &[CacheFile]) -> String {
    let top = |f: &CacheFile| f.path.split_once('/').map(|(d, _)| d.to_owned());

    if files.len() > 1 {
        if let Some(root) = files.first().and_then(top) {
            if files.iter().all(|f| top(f).as_deref() == Some(root.as_str())) {
                return root;
            }
        }
    }

    files
        .iter()
        .max_by_key(|f| f.size)
        .map(|f| f.path.rsplit('/').next().unwrap_or(&f.path).to_owned())
        .unwrap_or_else(|| key.to_owned())
}

pub(super) fn torrent_files(torrent: &librqbit::ManagedTorrent) -> CoreResult<Vec<TorrentFile>> {
    torrent
        .with_metadata(|m| {
            m.file_infos
                .iter()
                .enumerate()
                .map(|(i, f)| TorrentFile::new(i, &f.relative_filename, f.len))
                .collect()
        })
        .map_err(|e| core_err!(Internal, "error.torrent.metadata_resolve_failed", e))
}

async fn prefetch_spans(torrent: Arc<librqbit::ManagedTorrent>, index: usize, len: u64) -> Result<(), String> {
    use tokio::io::AsyncSeekExt;
    let mut stream = torrent.stream(index).await.map_err(|e| e.to_string())?;
    read_span(&mut stream, PREFETCH_HEAD.min(len)).await?;
    if len > PREFETCH_HEAD + PREFETCH_TAIL {
        stream.seek(std::io::SeekFrom::Start(len - PREFETCH_TAIL)).await.map_err(|e| e.to_string())?;
        read_span(&mut stream, PREFETCH_TAIL).await?;
    }
    Ok(())
}

/// Reads and discards `left` bytes; the point is making librqbit fetch them.
async fn read_span(stream: &mut (impl tokio::io::AsyncRead + Unpin), mut left: u64) -> Result<(), String> {
    use tokio::io::AsyncReadExt;
    let mut buf = vec![0u8; 256 * 1024];
    while left > 0 {
        let want = left.min(buf.len() as u64) as usize;
        let n = stream.read(&mut buf[..want]).await.map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        left -= n as u64;
    }
    Ok(())
}
