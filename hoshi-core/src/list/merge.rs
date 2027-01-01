use std::collections::HashSet;
use std::sync::Arc;
use serde_json::{json, Value};
use tracing::{debug, info, warn};
use crate::config::types::MergeStrategy;
use crate::config::repository::ConfigRepository;
use crate::content::models::ContentType;
use crate::content::services::enrichment::EnrichmentService;
use crate::diff_field;
use crate::error::CoreResult;
use crate::list::repository::ListRepository;
use crate::list::service::diff_optional;
use crate::list::types::{FinalFields, ListEntry};
use crate::state::AppState;
use crate::tracker::provider::{TrackerProvider, UpdateEntryParams, UserListEntry};
use crate::tracker::repository::TrackerRepository;

const ENRICH_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

pub struct MergeService;

/// One pull of a tracker's list, shared by all the entries merged from it.
pub struct Pull<'a> {
    pub user_id: i32,
    pub tracker: &'a str,
    pub score_format: Option<&'a str>,
    /// Unix time just before the list was requested.
    pub fetched_at: i64,
    /// Ids of every title in it.
    pub listed: HashSet<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum MergeOutcome {
    Unchanged,
    /// The local entry changed.
    Updated(String),
    /// The entry wasn't on the local list.
    Added(String),
}

#[derive(Clone, Copy)]
enum Side {
    Local,
    Remote,
    Highest,
}

impl MergeService {
    pub fn diff_entry(
        prev: Option<&ListEntry>,
        next: &ListEntry,
    ) -> Vec<(&'static str, Option<String>, String)> {
        let mut changes = vec![];
        let prev_is_none = prev.is_none();

        diff_field!(changes, prev_is_none, "status",
            prev.map(|e| e.status.clone()), next.status.clone());

        diff_field!(changes, prev_is_none, "progress",
            prev.map(|e| e.progress.to_string()), next.progress.to_string());

        diff_optional(&mut changes, "score",
            prev.and_then(|e| e.score).map(|s| s.to_string()), next.score.map(|s| s.to_string()));

        diff_field!(changes, prev_is_none, "repeat_count",
            prev.map(|e| e.repeat_count.to_string()), next.repeat_count.to_string());

        diff_optional(&mut changes, "start_date",
            prev.and_then(|e| e.start_date.clone()), next.start_date.clone());

        diff_optional(&mut changes, "end_date",
            prev.and_then(|e| e.end_date.clone()), next.end_date.clone());

        diff_optional(&mut changes, "notes",
            prev.and_then(|e| e.notes.clone()), next.notes.clone());

        diff_field!(changes, prev_is_none, "is_private",
            prev.map(|e| (e.is_private as i32).to_string()), (next.is_private as i32).to_string());

        changes
    }

    pub fn status_priority(status: &str) -> u8 {
        match status.to_uppercase().as_str() {
            "REPEATING"  => 6,
            "COMPLETED"  => 5,
            "CURRENT"    => 4,
            "PAUSED"     => 3,
            "DROPPED"    => 2,
            "PLANNING"   => 1,
            _            => 0,
        }
    }

    pub fn normalize_tracker_status(status: &str) -> String {
        let key = status.trim().to_lowercase().replace([' ', '-'], "_");
        match key.as_str() {
            "current" | "watching" | "reading" | "airing" | "in_progress"
            => "CURRENT",
            "planning" | "plan_to_watch" | "plan_to_read" | "ptw" | "ptr"
            | "want_to_watch" | "want_to_read"      => "PLANNING",
            "completed" | "finished" | "watched" | "read"
            => "COMPLETED",
            "paused" | "on_hold" | "hold"           => "PAUSED",
            "dropped" | "abandoned"                 => "DROPPED",
            "repeating" | "rewatching" | "rereading"
            => "REPEATING",
            other => {
                warn!(status = %other, "Unknown tracker status, falling back to PLANNING");
                "PLANNING"
            }
        }.to_string()
    }

    /// The tracker a "<tracker> first" strategy follows.
    fn preferred_tracker(strategy: &MergeStrategy) -> Option<&'static str> {
        Some(match strategy {
            MergeStrategy::AnilistFirst => "anilist",
            MergeStrategy::MalFirst => "mal",
            MergeStrategy::KitsuFirst => "kitsu",
            MergeStrategy::SimklFirst => "simkl",
            MergeStrategy::MangabakaFirst => "mangabaka",
            MergeStrategy::ShikimoriFirst => "shikimori",
            MergeStrategy::MangaupdatesFirst => "mangaupdates",
            _ => return None,
        })
    }

    /// The remote entry in the app's terms. Unscored is 0 on some trackers, None here.
    fn remote_fields(entry: &UserListEntry) -> FinalFields {
        let date = |d: &Option<String>| d.as_deref()
            .map(|d| d.get(..10).unwrap_or(d).to_string())
            .filter(|d| !d.is_empty());
        FinalFields {
            status: Self::normalize_tracker_status(entry.status.as_deref().unwrap_or("PLANNING")),
            progress: entry.progress.max(0),
            score: entry.score.filter(|s| *s > 0.0),
            start_date: date(&entry.start_date),
            end_date: date(&entry.end_date),
            repeat_count: entry.repeat_count.max(0),
            notes: entry.notes.clone().filter(|n| !n.trim().is_empty()),
            is_private: entry.is_private,
        }
    }

    /// The tracker keeps a title as completed while it's being watched again here, so its
    /// progress is the one from the first time.
    fn hides_rewatch(provider: &dyn TrackerProvider, status: &str) -> bool {
        status == "REPEATING" && provider.stored_status(status) == "COMPLETED"
    }

    /// Merges field by field, so a change to one never overwrites the others.
    /// `snapshot` is what this tracker had at the last sync.
    fn merge_fields(
        strategy: &MergeStrategy,
        provider: &dyn TrackerProvider,
        score_format: Option<&str>,
        local: &ListEntry,
        entry: &UserListEntry,
        snapshot: Option<&Value>,
    ) -> FinalFields {
        let remote = Self::remote_fields(entry);
        let current = Self::remote_snapshot(entry);
        let kept = provider.list_fields();

        let changed = |key: &str| -> Option<bool> {
            let before = snapshot?.get(key)?;
            Some(Self::comparable(key, before) != Self::comparable(key, &current[key]))
        };
        let side = |key: &str| match strategy {
            MergeStrategy::KeepLocal => Side::Local,
            MergeStrategy::KeepRemote => Side::Remote,
            // Not changed there since the last sync: nothing new, a local edit stays.
            MergeStrategy::KeepLatest | MergeStrategy::KeepHighest => match changed(key) {
                Some(false) => Side::Local,
                Some(true) if matches!(strategy, MergeStrategy::KeepLatest) => Side::Remote,
                _ => Side::Highest,
            },
            _ if Self::preferred_tracker(strategy) == Some(provider.name()) => Side::Remote,
            _ => Side::Local,
        };

        let date = |key: &str, remote: Option<String>, local: &Option<String>| match side(key) {
            Side::Remote if remote.is_some() || kept.dates => remote,
            Side::Highest => local.clone().or(remote),
            _ => local.clone(),
        };

        // The tracker only rounded our own score (7.5 -> 8): not a change.
        let rounded = |s: f64| (s * 10.0).round();
        let same_score = local.score.filter(|s| *s > 0.0).map(|s| rounded(provider.stored_score(s, score_format)))
            == remote.score.map(rounded);

        // Same with the status: some have no "repeating".
        let stored_status = provider.stored_status(&local.status);
        let same_status = stored_status == remote.status;
        // Still what the tracker had at the last sync, so only the tracker changed it.
        let status_untouched = snapshot.and_then(|s| s.get("status")).and_then(Value::as_str)
            .is_some_and(|s| Self::normalize_tracker_status(s) == stored_status);

        // A 0 may just mean the tracker's count wasn't read (MAL's before 1.4): take it, or the
        // next push would reset it there.
        let unknown_repeats = matches!(strategy, MergeStrategy::KeepLocal)
            && local.repeat_count == 0
            && changed("repeatCount") != Some(false);

        FinalFields {
            status: match side("status") {
                _ if entry.status.is_none() || same_status => local.status.clone(),
                Side::Remote => remote.status,
                Side::Highest if status_untouched
                    || Self::status_priority(&remote.status) >= Self::status_priority(&local.status) => remote.status,
                _ => local.status.clone(),
            },
            progress: match side("progress") {
                _ if same_status && Self::hides_rewatch(provider, &local.status) => local.progress,
                Side::Local => local.progress,
                Side::Remote => remote.progress,
                Side::Highest => remote.progress.max(local.progress),
            },
            score: match side("score") {
                _ if same_score => local.score,
                Side::Local => local.score,
                Side::Remote => remote.score,
                Side::Highest => remote.score.or(local.score),
            },
            start_date: date("startDate", remote.start_date, &local.start_date),
            end_date: date("endDate", remote.end_date, &local.end_date),
            repeat_count: match side("repeatCount") {
                Side::Remote if remote.repeat_count > 0 || kept.repeat_count => remote.repeat_count,
                Side::Highest => remote.repeat_count.max(local.repeat_count),
                _ if unknown_repeats => remote.repeat_count,
                _ => local.repeat_count,
            },
            notes: match side("notes") {
                Side::Remote if remote.notes.is_some() || kept.notes => remote.notes,
                Side::Highest if changed("notes") == Some(true) => remote.notes.or_else(|| local.notes.clone()),
                Side::Highest => local.notes.clone().filter(|n| !n.trim().is_empty()).or(remote.notes),
                _ => local.notes.clone(),
            },
            // Hidden on either side means hidden, unless it was made public there since the last sync.
            is_private: match changed("isPrivate") {
                Some(false) => local.is_private,
                Some(true) if kept.private && !matches!(side("isPrivate"), Side::Local) => entry.is_private,
                _ => local.is_private || entry.is_private,
            },
        }
    }

    fn remote_snapshot(entry: &UserListEntry) -> Value {
        json!({
            "status": entry.status,
            "progress": entry.progress,
            "score": entry.score,
            "startDate": entry.start_date,
            "endDate": entry.end_date,
            "repeatCount": entry.repeat_count,
            "notes": entry.notes,
            "isPrivate": entry.is_private,
        })
    }

    /// What the tracker holds after pushing `entry` to it. Fields it doesn't take, and empty
    /// ones (most trackers keep the old value), stay as in the `previous` snapshot.
    pub fn pushed_snapshot(
        provider: &dyn TrackerProvider,
        score_format: Option<&str>,
        entry: &ListEntry,
        previous: Option<&Value>,
    ) -> Value {
        let kept = provider.list_fields();
        let mut snap = previous.and_then(Value::as_object).cloned().unwrap_or_default();

        snap.insert("status".into(), json!(provider.stored_status(&entry.status)));
        if !Self::hides_rewatch(provider, &entry.status) {
            snap.insert("progress".into(), json!(entry.progress));
        }
        if let Some(s) = entry.score {
            snap.insert("score".into(), json!(provider.stored_score(s, score_format)));
        }
        if kept.dates {
            for (key, date) in [("startDate", &entry.start_date), ("endDate", &entry.end_date)] {
                if date.is_some() {
                    snap.insert(key.into(), json!(date));
                }
            }
        }
        if kept.repeat_count {
            snap.insert("repeatCount".into(), json!(entry.repeat_count));
        }
        if kept.notes && entry.notes.is_some() {
            snap.insert("notes".into(), json!(entry.notes));
        }
        if kept.private {
            snap.insert("isPrivate".into(), json!(entry.is_private));
        }
        Value::Object(snap)
    }

    /// What to send a tracker last seen as `previous` so it ends up with `entry`.
    pub fn push_params(
        entry: &ListEntry,
        media_id: &str,
        score_format: Option<&str>,
        previous: Option<&Value>,
    ) -> UpdateEntryParams {
        let had = |key: &str| previous.and_then(|p| p.get(key)).and_then(Value::as_i64);
        UpdateEntryParams {
            media_id:     media_id.to_string(),
            status:       Some(entry.status.clone()),
            progress:     Some(entry.progress),
            previous_progress: had("progress").map(|p| p as i32),
            score:        entry.score,
            start_date:   entry.start_date.clone(),
            end_date:     entry.end_date.clone(),
            // A 0 only goes out to reset a count we know about, never over one we haven't seen.
            repeat_count: (entry.repeat_count > 0 || had("repeatCount").unwrap_or(0) > 0)
                .then_some(entry.repeat_count),
            notes:        entry.notes.clone(),
            is_private:   Some(entry.is_private),
            score_format: score_format.map(str::to_string),
        }
    }

    /// Private entries aren't added to a tracker that would show them to everyone. The ones
    /// already there (`previous`) keep syncing.
    pub fn may_push(provider: &dyn TrackerProvider, entry: &ListEntry, previous: Option<&Value>) -> bool {
        !entry.is_private || provider.list_fields().private || previous.is_some()
    }

    /// Whether pushing `entry` would change anything on a tracker last seen as `snapshot`.
    pub fn needs_push(
        provider: &dyn TrackerProvider,
        score_format: Option<&str>,
        entry: &ListEntry,
        snapshot: Option<&Value>,
    ) -> bool {
        let Some(before) = snapshot.and_then(Value::as_object) else { return true };
        let after = Self::pushed_snapshot(provider, score_format, entry, snapshot);
        after.as_object().is_some_and(|after| after.iter().any(|(k, v)| {
            Self::comparable(k, v) != Self::comparable(k, before.get(k).unwrap_or(&Value::Null))
        }))
    }

    /// Snapshots hold raw remote values (MAL "watching") or, after a push, local ones ("CURRENT").
    fn comparable(key: &str, v: &Value) -> Value {
        match key {
            "status" => Value::String(Self::normalize_tracker_status(v.as_str().unwrap_or("PLANNING"))),
            // Unscored is 0 on some trackers and null on others; compare at 1 decimal.
            "score" => match v.as_f64() {
                Some(s) if s != 0.0 => json!((s * 10.0).round() / 10.0),
                _ => Value::Null,
            },
            "progress" | "repeatCount" => json!(v.as_i64().unwrap_or(0)),
            // Dates may come as "YYYY-MM-DD" or with a time part.
            "startDate" | "endDate" | "notes" => match v.as_str().map(str::trim) {
                Some(s) if !s.is_empty() => {
                    let s = if key == "notes" { s } else { s.get(..10).unwrap_or(s) };
                    Value::String(s.to_string())
                }
                _ => Value::Null,
            },
            "isPrivate" => Value::Bool(v.as_bool().unwrap_or(false)),
            _ => v.clone(),
        }
    }

    pub async fn merge_entry(
        state: &Arc<AppState>,
        pull: &Pull<'_>,
        entry: &UserListEntry,
    ) -> CoreResult<MergeOutcome> {
        let Pull { user_id, tracker: tracker_name, .. } = *pull;
        let provider = state.tracker_registry.get(tracker_name).ok_or_else(|| {
            crate::error::CoreError::Internal("error.tracker.not_in_registry".into())
        })?;
        let cid = match TrackerRepository::find_cid_by_tracker_of_kind(
            &state.pool, tracker_name, &entry.tracker_media_id, &entry.content_type,
        ).await? {
            Some(cid) => cid,
            None => {
                let owned_media;
                let media = match &entry.media {
                    Some(m) => m,
                    None => {
                        match provider.get_by_id(&entry.tracker_media_id).await {
                            Ok(Some(m)) => { owned_media = m; &owned_media }
                            Ok(None) => {
                                warn!(tracker = %tracker_name, id = %entry.tracker_media_id, "No inline media and get_by_id returned nothing, skipping entry");
                                return Ok(MergeOutcome::Unchanged);
                            }
                            Err(e) => {
                                warn!(error = ?e, tracker = %tracker_name, id = %entry.tracker_media_id, "No inline media and get_by_id failed, skipping entry");
                                return Ok(MergeOutcome::Unchanged);
                            }
                        }
                    }
                };
                if matches!(entry.content_type, ContentType::Manga | ContentType::Novel) {
                    tokio::time::sleep(ENRICH_INTERVAL).await;
                }
                let full = EnrichmentService::create_enriched_content(
                    state, &entry.content_type, media,
                    &entry.tracker_media_id, tracker_name, None,
                ).await?;
                full.content.cid
            }
        };

        // Two ids of the tracker that are one title here: with both on the list only the one it's
        // linked to is followed, else the one that's there.
        let linked = TrackerRepository::find_tracker_id_by_cid(&state.pool, &cid, tracker_name).await?;
        if let Some(linked) = linked.filter(|id| *id != entry.tracker_media_id) {
            if pull.listed.contains(&linked) {
                debug!(cid = %cid, tracker = %tracker_name, id = %entry.tracker_media_id, "Merged into another title, skipping entry");
                return Ok(MergeOutcome::Unchanged);
            }
            info!(cid = %cid, tracker = %tracker_name, from = %linked, to = %entry.tracker_media_id, "Following the title's other id");
            TrackerRepository::follow_id(&state.pool, &cid, tracker_name, &entry.tracker_media_id).await?;
        }

        // Edited or deleted here since the list was requested: what we got is older than that.
        if ListRepository::has_sync_job_since(&state.pool, user_id, &cid, tracker_name, pull.fetched_at).await? {
            info!(cid = %cid, tracker = %tracker_name, "Entry changed locally during the pull, skipping it this time");
            return Ok(MergeOutcome::Unchanged);
        }

        let config = ConfigRepository::get_config(&state.pool, user_id).await?;
        let local = ListRepository::get_entry(&state.pool, user_id, &cid).await?;

        let fields = match &local {
            Some(l) => {
                let snapshot = match l.id {
                    Some(id) => ListRepository::get_entry_source_snapshot(&state.pool, id, tracker_name).await?,
                    None => None,
                };
                Self::merge_fields(
                    &config.list.merge_strategy, provider.as_ref(), pull.score_format, l, entry, snapshot.as_ref(),
                )
            }
            None => {
                let mut fields = Self::remote_fields(entry);
                fields.is_private |= config.list.private_by_default;
                fields
            }
        };

        let needs_update = local.as_ref().is_none_or(|l| {
            l.progress != fields.progress
                || l.status != fields.status
                || l.score != fields.score
                || l.start_date != fields.start_date
                || l.end_date != fields.end_date
                || l.notes != fields.notes
                || l.repeat_count != fields.repeat_count
                || l.is_private != fields.is_private
        });

        let pool = &state.pool;
        if needs_update {
            ListRepository::upsert_entry(pool, user_id, &cid, &fields).await?;
        }

        Self::record_sync_side_effects(pool, user_id, &cid, tracker_name, entry, local.as_ref(), needs_update).await;

        Ok(match (needs_update, local) {
            (false, _) => MergeOutcome::Unchanged,
            (true, Some(_)) => MergeOutcome::Updated(cid),
            (true, None) => MergeOutcome::Added(cid),
        })
    }

    async fn record_sync_side_effects(
        pool: &sqlx::SqlitePool,
        user_id: i32,
        cid: &str,
        tracker_name: &str,
        entry: &UserListEntry,
        local: Option<&ListEntry>,
        needs_update: bool,
    ) {
        match ListRepository::get_entry(pool, user_id, cid).await {
            Ok(Some(saved)) => {
                if let Some(entry_id) = saved.id {
                    if needs_update {
                        let changes = Self::diff_entry(local, &saved);
                        if !changes.is_empty() {
                            if let Err(e) = ListRepository::insert_changes(
                                pool, entry_id, user_id,
                                "REMOTE_SYNC", Some(tracker_name), &changes,
                            ).await {
                                warn!(error = ?e, "Failed to write sync changelog");
                            }
                        }
                    }

                    let snapshot = Self::remote_snapshot(entry);

                    if let Err(e) = ListRepository::upsert_entry_source(
                        pool, entry_id, user_id, tracker_name, &entry.tracker_media_id, &snapshot,
                    ).await {
                        warn!(error = ?e, "Failed to write entry source on sync");
                    }
                }
            }
            Ok(None) => {
                warn!(cid = %cid, user_id, "Entry vanished immediately after upsert -- changelog and entry-source snapshot were skipped");
            }
            Err(e) => {
                warn!(error = ?e, cid = %cid, user_id, "Failed to re-fetch entry after upsert -- changelog and entry-source snapshot were skipped");
            }
        }
    }
}