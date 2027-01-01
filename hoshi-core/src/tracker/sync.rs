use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use tracing::{error, info, warn};
use crate::config::repository::ConfigRepository;
use crate::error::CoreResult;
use crate::list::repository::ListRepository;
use crate::list::sync_queue::SyncQueue;
use crate::state::AppState;
use crate::tracker::repository::TrackerRepository;
use crate::users::repository::UserRepository;
use crate::list::merge::{MergeOutcome, MergeService, Pull};
use crate::tracker::types::TrackerIntegration;
use crate::tracker::service::TrackerService;

const STARTUP_DELAY: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_secs(60);
const MIN_INTERVAL: Duration = Duration::from_secs(300);

fn changes() -> &'static broadcast::Sender<i32> {
    static C: OnceLock<broadcast::Sender<i32>> = OnceLock::new();
    C.get_or_init(|| broadcast::channel(16).0)
}

/// An entry a pull changed, and where the change came from.
struct Pulled {
    tracker: String,
    added: bool,
    /// The tracker was never synced before: everything on it looks new.
    first_sync: bool,
}

pub struct StartupSyncService;

impl StartupSyncService {
    /// Pulls every user's trackers shortly after startup, then every `sync_interval_seconds`.
    pub fn run(state: Arc<AppState>) {
        tokio::spawn(async move {
            tokio::time::sleep(STARTUP_DELAY).await;
            let mut last_run: HashMap<i32, Instant> = HashMap::new();

            loop {
                match UserRepository::get_all_users(&state.pool).await {
                    Ok(users) => for user in users {
                        if Self::is_due(&state, user.id, last_run.get(&user.id)).await {
                            Self::sync_user(&state, user.id).await;
                            last_run.insert(user.id, Instant::now());
                        }
                    },
                    Err(e) => error!(error = ?e, "Tracker sync: failed to fetch users"),
                }
                tokio::time::sleep(TICK).await;
            }
        });
    }

    /// Ids of users whose list was just changed by a background pull.
    pub fn subscribe() -> broadcast::Receiver<i32> {
        changes().subscribe()
    }

    async fn is_due(state: &Arc<AppState>, user_id: i32, last_run: Option<&Instant>) -> bool {
        let list = match ConfigRepository::get_config(&state.pool, user_id).await {
            Ok(c) => c.list,
            Err(e) => { warn!(error = ?e, user_id, "Failed to fetch config, skipping"); return false; }
        };
        if !list.sync_on_startup {
            return false;
        }
        match last_run {
            None => true,
            Some(_) if list.sync_interval_seconds == 0 => false,
            Some(at) => at.elapsed() >= MIN_INTERVAL.max(Duration::from_secs(list.sync_interval_seconds as u64)),
        }
    }

    async fn sync_user(state: &Arc<AppState>, user_id: i32) {
        let integrations = match TrackerRepository::get_user_integrations(&state.pool, user_id).await {
            Ok(i) => i,
            Err(e) => { warn!(error = ?e, user_id, "Failed to fetch integrations"); return; }
        };

        // One at a time: two pulls merging the same entry would overwrite each other.
        let mut pulled: HashMap<String, Vec<Pulled>> = HashMap::new();
        for integration in integrations.into_iter().filter(|i| i.sync_enabled) {
            Self::sync_integration(state, integration, &mut pulled).await;
        }

        if let Err(e) = Self::forward(state, user_id, &pulled).await {
            warn!(error = ?e, user_id, "Failed to forward pulled changes to the other trackers");
        }
        if !pulled.is_empty() {
            let _ = changes().send(user_id);
        }
    }

    /// Queues what the pulls changed for the trackers that don't have it yet.
    async fn forward(
        state: &Arc<AppState>,
        user_id: i32,
        pulled: &HashMap<String, Vec<Pulled>>,
    ) -> CoreResult<()> {
        let targets: Vec<TrackerIntegration> = TrackerRepository::get_user_integrations(&state.pool, user_id)
            .await?
            .into_iter()
            .filter(|i| i.sync_enabled)
            .collect();
        if targets.len() < 2 || pulled.is_empty() {
            return Ok(());
        }

        let mut queue: HashMap<&str, Vec<String>> = HashMap::new();
        for (cid, sources) in pulled {
            let Some(entry) = ListRepository::get_entry(&state.pool, user_id, cid).await? else { continue };
            let Some(entry_id) = entry.id else { continue };
            let mappings = TrackerRepository::get_mappings_by_cid(&state.pool, cid).await?;
            // Connecting a tracker shouldn't copy its whole list onto the others.
            let only_known = sources.iter().all(|s| s.added && s.first_sync);

            for target in &targets {
                let name = target.tracker_name.as_str();
                if sources.iter().all(|s| s.tracker == name) || !mappings.iter().any(|m| m.tracker_name == name) {
                    continue;
                }
                let Some(provider) = state.tracker_registry.get(name) else { continue };
                let snapshot = ListRepository::get_entry_source_snapshot(&state.pool, entry_id, name).await?;
                if snapshot.is_none() && only_known {
                    continue;
                }
                if MergeService::may_push(provider.as_ref(), &entry, snapshot.as_ref()) && MergeService::needs_push(
                    provider.as_ref(), target.score_format.as_deref(), &entry, snapshot.as_ref(),
                ) {
                    queue.entry(name).or_default().push(cid.clone());
                }
            }
        }

        for (tracker, cids) in queue {
            info!(user_id, tracker, entries = cids.len(), "Forwarding pulled changes");
            SyncQueue::enqueue_entries(&state.pool, user_id, &cids, None, Some(tracker)).await?;
        }
        Ok(())
    }

    async fn sync_integration(
        state: &Arc<AppState>,
        integration: TrackerIntegration,
        pulled: &mut HashMap<String, Vec<Pulled>>,
    ) {
        let provider = match state.tracker_registry.get(&integration.tracker_name) {
            Some(p) => p,
            None => { warn!(tracker = %integration.tracker_name, "Not in registry, skipping"); return; }
        };

        // Stored tokens may have expired since last launch (Shikimori: ~1 day,
        // MAL/Kitsu: ~1 month). Refresh first, like the sync queue does.
        let access_token = match TrackerService::ensure_fresh_token(
            state, integration.user_id, &integration.tracker_name, &provider,
        ).await {
            Ok(t) => t,
            Err(e) => {
                warn!(error = ?e, tracker = %integration.tracker_name, user_id = integration.user_id, "Token refresh failed, skipping sync");
                return;
            }
        };
        let integration = TrackerIntegration { access_token, ..integration };

        let score_format = Self::refresh_score_format(state, &provider, &integration).await;

        let fetched_at = chrono::Utc::now().timestamp();
        let entries = match provider.get_user_list(
            &integration.access_token,
            &integration.tracker_user_id,
            score_format.as_deref(),
        ).await {
            Ok(e) => e,
            Err(e) => {
                warn!(error = ?e, tracker = %integration.tracker_name, user_id = integration.user_id, "Failed to fetch remote list");
                return;
            }
        };

        let pull = Pull {
            user_id: integration.user_id,
            tracker: &integration.tracker_name,
            score_format: score_format.as_deref(),
            fetched_at,
            listed: entries.iter().map(|e| e.tracker_media_id.clone()).collect(),
        };
        let total = entries.len() as i64;
        let first_sync = integration.last_synced_at.is_none();
        let mut changed = 0usize;

        for entry in entries {
            let (cid, added) = match MergeService::merge_entry(state, &pull, &entry).await {
                Ok(MergeOutcome::Unchanged) => continue,
                Ok(MergeOutcome::Updated(cid)) => (cid, false),
                Ok(MergeOutcome::Added(cid)) => (cid, true),
                Err(e) => {
                    warn!(error = ?e, tracker_id = %entry.tracker_media_id, "Failed to merge entry");
                    continue;
                }
            };
            changed += 1;
            pulled.entry(cid).or_default().push(Pulled {
                tracker: integration.tracker_name.clone(), added, first_sync,
            });
        }

        if let Err(e) = TrackerRepository::update_sync_stats(
            &state.pool, integration.user_id, &integration.tracker_name, total,
        ).await {
            warn!(error = ?e, "Failed to update sync stats");
        }

        info!(
            tracker = %integration.tracker_name,
            user_id = integration.user_id,
            total, changed,
            "Tracker sync complete"
        );
    }

    async fn refresh_score_format(
        state: &Arc<AppState>,
        provider: &Arc<dyn crate::tracker::provider::TrackerProvider>,
        integration: &TrackerIntegration,
    ) -> Option<String> {
        match provider.refresh_score_format(&integration.access_token).await {
            Ok(fmt) => {
                if fmt.is_some() {
                    if let Err(e) = TrackerRepository::update_score_format(
                        &state.pool, integration.user_id, &integration.tracker_name, fmt.as_deref(),
                    ).await {
                        warn!(error = ?e, "Failed to update score_format");
                    }
                }
                fmt.or(integration.score_format.clone())
            }
            Err(e) => {
                warn!(error = ?e, "Failed to refresh score_format, using stored");
                integration.score_format.clone()
            }
        }
    }
}