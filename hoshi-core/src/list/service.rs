use std::sync::Arc;
use serde_json::{json, Value};
use chrono::Utc;
use sqlx::{SqliteConnection, SqlitePool};
use tracing::{error, info, instrument, warn};
use crate::content::models::EpisodeData;
use crate::content::repositories::content::{ContentRepository, FullContentParts};
use crate::diff_field;
use crate::error::{CoreError, CoreResult};
use crate::list::repository::ListRepository;
use crate::list::sync_queue::SyncQueue;
use crate::list::types::{BatchItemError, BatchWriteResponse, ChangeSource, EnrichedListEntry, EntryHistoryResponse, FilterQuery, FinalFields, ListEntry, ListResponse, SingleEntryResponse, SuccessResponse, UpsertEntryBody, UpsertEntryResponse, UserStats};
use crate::state::AppState;

pub struct ListService;

struct UpsertOutcome {
    changes: usize,
    is_new: bool,
    written: bool,
}

impl ListService {

    #[instrument(skip(state))]
    pub async fn get_list(
        state: &AppState,
        user_id: i32,
        filter: FilterQuery,
    ) -> CoreResult<ListResponse> {
        let entries = ListRepository::get_entries(&state.pool, user_id, filter.status.as_deref()).await?;

        let mut enriched = Self::enrich_entries(&state.pool, entries).await?;

        if let Some(ct) = filter.content_type {
            enriched.retain(|e| e.content_type == ct.to_lowercase());
        }

        Ok(ListResponse { results: enriched })
    }

    #[instrument(skip(state))]
    pub async fn get_single_entry(
        state: &AppState,
        user_id: i32,
        cid: String,
    ) -> CoreResult<SingleEntryResponse> {
        let cid = ContentRepository::current_cid(&state.pool, &cid).await?;
        let entry = ListRepository::get_entry(&state.pool, user_id, &cid).await?;

        if let Some(e) = entry {
            let enriched = Self::enrich_entries(&state.pool, vec![e]).await?;
            Ok(SingleEntryResponse {
                found: true,
                entry: enriched.into_iter().next(),
            })
        } else {
            Ok(SingleEntryResponse { found: false, entry: None })
        }
    }

    #[instrument(skip(state))]
    pub async fn get_user_stats(
        state: &AppState,
        user_id: i32,
    ) -> CoreResult<UserStats> {
        ListRepository::get_user_stats(&state.pool, user_id).await
    }
    
    /// Fields left out of `body` keep the stored value; an explicit null clears it.
    fn compute_final_fields(
        prev: Option<&ListEntry>,
        body: &UpsertEntryBody,
        total_units: Option<i32>,
        new_progress: i32,
    ) -> FinalFields {
        let today = Utc::now().format("%Y-%m-%d").to_string();
        let mut status = body.status.clone();
        let raised = new_progress > prev.map_or(0, |p| p.progress);

        let mut start_date = match &body.start_date {
            Some(v) => v.clone(),
            None => prev.and_then(|p| p.start_date.clone()),
        };
        if body.start_date.is_none() && start_date.is_none() && raised && new_progress == 1 {
            start_date = Some(today.clone());
        }

        let mut end_date = match &body.end_date {
            Some(v) => v.clone(),
            None => prev.and_then(|p| p.end_date.clone()),
        };
        if let Some(total) = total_units.filter(|t| *t > 0) {
            // Already at the end: only "watching" is corrected, a chosen "dropped" or "paused" stays.
            if new_progress >= total && (raised || status == "CURRENT") {
                status = "COMPLETED".to_string();
                if body.end_date.is_none() && end_date.is_none() {
                    end_date = Some(today);
                }
            }
        }

        FinalFields {
            status,
            progress: new_progress,
            score: match body.score {
                Some(v) => v,
                None => prev.and_then(|p| p.score),
            },
            start_date,
            end_date,
            repeat_count: body.repeat_count.or(prev.map(|p| p.repeat_count)).unwrap_or(0),
            notes: match &body.notes {
                Some(v) => v.clone(),
                None => prev.and_then(|p| p.notes.clone()),
            },
            is_private: body.is_private.or(prev.map(|p| p.is_private)).unwrap_or(false),
        }
    }

    async fn resolve_total_units(pool: &SqlitePool, cid: &str) -> CoreResult<Option<i32>> {
        ContentRepository::get_content_by_cid(pool, cid).await?
            .ok_or_else(|| {
                warn!("Attempted to upsert entry for non-existent content");
                CoreError::NotFound("error.list.content_not_found".into())
            })?;

        Ok(ContentRepository::get_by_cid(pool, cid).await?
            .map(|m| match m.eps_or_chapters {
                EpisodeData::Count(n) => n,
                EpisodeData::List(ref l)  => l.len() as i32,
            }))
    }
    
    async fn apply_upsert(
        conn: &mut SqliteConnection,
        user_id: i32,
        body: &UpsertEntryBody,
        total_units: Option<i32>,
    ) -> CoreResult<UpsertOutcome> {
        let prev_entry = ListRepository::get_entry_conn(conn, user_id, &body.cid).await?;

        let is_new        = prev_entry.is_none();
        let prev_progress = prev_entry.as_ref().map(|e| e.progress).unwrap_or(0);
        // Progress never goes past the last episode/chapter (a "+1" on a finished entry).
        // One that isn't being changed stays as stored: the known total may be out of date.
        let cap = total_units.filter(|t| *t > 0);
        let new_progress = match body.progress.map(|p| p.max(0)) {
            Some(p) if is_new || p != prev_progress => cap.map_or(p, |t| p.min(t)),
            _ => prev_progress,
        };

        if body.raise_only && !is_new && new_progress <= prev_progress {
            info!(prev = prev_progress, new = new_progress, "Automatic progress is not ahead of the stored one, ignoring");
            return Ok(UpsertOutcome { changes: 0, is_new: false, written: false });
        }

        let fields = Self::compute_final_fields(prev_entry.as_ref(), body, total_units, new_progress);
        let changes = Self::persist_and_diff(conn, user_id, body, prev_entry.as_ref(), &fields).await?;

        Ok(UpsertOutcome { changes, is_new, written: true })
    }

    #[instrument(skip(state, body), fields(cid = %body.cid, status = %body.status))]
    pub async fn upsert_entry(
        state: Arc<AppState>,
        user_id: i32,
        mut body: UpsertEntryBody,
    ) -> CoreResult<UpsertEntryResponse> {
        body.cid = ContentRepository::current_cid(&state.pool, &body.cid).await?;
        let total_units = Self::resolve_total_units(&state.pool, &body.cid).await?;

        let outcome = {
            let mut conn = state.pool.acquire().await?;
            Self::apply_upsert(&mut conn, user_id, &body, total_units).await?
        };

        if outcome.written {
            info!(is_new = outcome.is_new, "List entry successfully saved");

            // Tracker sync is eventual: record the intent, the worker does the rest.
            // A queue failure must not fail the (already committed) local save.
            if let Err(e) = SyncQueue::enqueue_entries(
                &state.pool, user_id, std::slice::from_ref(&body.cid), None, None,
            ).await {
                error!(error = ?e, cid = %body.cid, "Failed to enqueue tracker sync");
            }
        }

        Ok(UpsertEntryResponse { success: true, changes: outcome.changes, is_new: outcome.is_new })
    }
    
    #[instrument(skip(state, bodies), fields(count = bodies.len()))]
    pub async fn batch_upsert_entries(
        state: Arc<AppState>,
        user_id: i32,
        bodies: Vec<UpsertEntryBody>,
    ) -> CoreResult<BatchWriteResponse> {
        let batch_id = SyncQueue::new_batch_id(user_id);
        let mut errors: Vec<BatchItemError> = vec![];

        // Reads first, outside the write transaction.
        let mut prepared = Vec::with_capacity(bodies.len());
        for body in bodies {
            match Self::resolve_total_units(&state.pool, &body.cid).await {
                Ok(total) => prepared.push((body, total)),
                Err(e) => errors.push(BatchItemError { cid: body.cid, error: e.to_string() }),
            }
        }

        let mut written: Vec<String> = vec![];
        let mut tx = state.pool.begin().await?;
        for (body, total) in &prepared {
            match Self::apply_upsert(&mut *tx, user_id, body, *total).await {
                Ok(o) if o.written => written.push(body.cid.clone()),
                Ok(_) => {}
                Err(e) => errors.push(BatchItemError { cid: body.cid.clone(), error: e.to_string() }),
            }
        }
        tx.commit().await?;

        written.sort();
        written.dedup();

        let enqueued = SyncQueue::enqueue_entries(&state.pool, user_id, &written, Some(&batch_id), None)
            .await
            .unwrap_or_else(|e| {
                error!(error = ?e, "Failed to enqueue batch sync");
                0
            });

        info!(applied = written.len(), enqueued, failed = errors.len(), "Batch upsert finished");
        Ok(BatchWriteResponse { batch_id, applied: written.len(), enqueued, errors })
    }

    async fn persist_and_diff(
        conn: &mut SqliteConnection,
        user_id: i32,
        body: &UpsertEntryBody,
        prev_entry: Option<&ListEntry>,
        fields: &FinalFields,
    ) -> CoreResult<usize> {
        let changes = ListRepository::upsert_entry_conn(conn, user_id, &body.cid, fields).await?;
        let changes_rows = Self::diff_entry(prev_entry, fields);

        if !changes_rows.is_empty() {
            if let Ok(Some(saved)) = ListRepository::get_entry_conn(conn, user_id, &body.cid).await {
                if let Some(entry_id) = saved.id {
                    if let Err(e) = ListRepository::insert_changes_conn(
                        conn,
                        entry_id,
                        user_id,
                        ChangeSource::Local.as_str(),
                        None,
                        &changes_rows,
                    ).await {
                        error!(error = ?e, "Failed to write changelog");
                    }
                }
            }
        }

        Ok(changes)
    }

    #[instrument(skip(state))]
    pub async fn delete_entry(
        state: Arc<AppState>,
        user_id: i32,
        cid: String,
    ) -> CoreResult<SuccessResponse> {
        let cid = ContentRepository::current_cid(&state.pool, &cid).await?;
        let targets = SyncQueue::capture_delete_targets(&state.pool, user_id, std::slice::from_ref(&cid))
            .await
            .unwrap_or_else(|e| {
                warn!(error = ?e, "Could not read tracker mappings; remote delete will not be queued");
                vec![]
            });

        let deleted = ListRepository::delete_entry(&state.pool, user_id, &cid).await?;

        if deleted {
            info!("Entry deleted successfully from local database");
            if let Err(e) = SyncQueue::enqueue_deletes(&state.pool, user_id, &targets, None).await {
                error!(error = ?e, "Failed to enqueue tracker deletes");
            }
            Ok(SuccessResponse { success: true })
        } else {
            Err(CoreError::NotFound("error.list.entry_not_found".into()))
        }
    }

    #[instrument(skip(state, cids), fields(count = cids.len()))]
    pub async fn batch_delete_entries(
        state: Arc<AppState>,
        user_id: i32,
        cids: Vec<String>,
    ) -> CoreResult<BatchWriteResponse> {
        let batch_id = SyncQueue::new_batch_id(user_id);

        let targets = SyncQueue::capture_delete_targets(&state.pool, user_id, &cids).await?;

        let mut deleted: Vec<String> = vec![];
        let mut tx = state.pool.begin().await?;
        for cid in &cids {
            if ListRepository::delete_entry_conn(&mut *tx, user_id, cid).await? {
                deleted.push(cid.clone());
            }
        }
        tx.commit().await?;

        let targets: Vec<_> = targets.into_iter().filter(|t| deleted.contains(&t.cid)).collect();
        let enqueued = SyncQueue::enqueue_deletes(&state.pool, user_id, &targets, Some(&batch_id))
            .await
            .unwrap_or_else(|e| {
                error!(error = ?e, "Failed to enqueue batch deletes");
                0
            });

        let errors = cids.iter()
            .filter(|c| !deleted.contains(c))
            .map(|c| BatchItemError { cid: c.clone(), error: "error.list.entry_not_found".into() })
            .collect();

        Ok(BatchWriteResponse { batch_id, applied: deleted.len(), enqueued, errors })
    }

    async fn enrich_entries(
        pool: &SqlitePool,
        entries: Vec<ListEntry>,
    ) -> CoreResult<Vec<EnrichedListEntry>> {
        let cids: Vec<&str> = entries.iter().map(|e| e.cid.as_str()).collect();
        let entry_ids: Vec<i64> = entries.iter().filter_map(|e| e.id).collect();

        let (mut contents, mut sources) = tokio::try_join!(
            ContentRepository::get_full_contents(pool, &cids, FullContentParts::SUMMARY),
            ListRepository::get_entry_sources_by_entry_ids(pool, &entry_ids),
        )?;

        Ok(entries
            .into_iter()
            .map(|entry| {
                let Some(full) = contents.remove(&entry.cid) else {
                    return EnrichedListEntry {
                        entry,
                        title: "Unknown Content".into(),
                        title_i18n: Default::default(),
                        cover_image: None,
                        content_type: "unknown".into(),
                        nsfw: false,
                        total_units: None,
                        rating: None,
                        tracker_ids: json!({}),
                        external_ids: json!({}),
                        has_extension_source: false,
                        sources: vec![],
                    };
                };

                let meta = full.primary_metadata();
                let title = meta.map(|m| m.title.clone()).unwrap_or_else(|| "Unknown".into());
                let title_i18n = meta.map(|m| m.title_i18n.clone()).unwrap_or_default();
                let cover_image = meta.and_then(|m| m.cover_image.clone());
                let external_ids = meta.map(|m| m.external_ids.clone()).unwrap_or(json!({}));
                let total = meta.map(|m| match &m.eps_or_chapters {
                    EpisodeData::Count(n) => *n,
                    EpisodeData::List(l)  => l.len() as i32,
                });

                let tracker_ids: serde_json::Map<String, Value> = full.tracker_mappings
                    .iter()
                    .map(|m| (m.tracker_name.clone(), Value::String(m.tracker_id.clone())))
                    .collect();

                let entry_sources = entry.id.and_then(|id| sources.remove(&id)).unwrap_or_default();

                EnrichedListEntry {
                    content_type: full.content.content_type.as_str().to_string(),
                    nsfw: full.content.nsfw,
                    title,
                    title_i18n,
                    cover_image,
                    total_units: total,
                    rating: meta.and_then(|m| m.rating),
                    tracker_ids: Value::Object(tracker_ids),
                    external_ids,
                    has_extension_source: !full.extension_sources.is_empty(),
                    sources: entry_sources,
                    entry,
                }
            })
            .collect())
    }

    pub fn diff_entry(
        prev: Option<&ListEntry>,
        next: &FinalFields,
    ) -> Vec<(&'static str, Option<String>, String)> {
        let mut changes = vec![];
        let prev_is_none = prev.is_none();

        diff_field!(changes, prev_is_none, "status",
            prev.map(|e| e.status.clone()), next.status.clone());
        diff_field!(changes, prev_is_none, "progress",
            prev.map(|e| e.progress.to_string()), next.progress.to_string());

        diff_optional(&mut changes, "score",
            prev.and_then(|e| e.score).map(|s| s.to_string()), next.score.map(|s| s.to_string()));
        diff_optional(&mut changes, "repeat_count",
            Some(prev.map_or(0, |e| e.repeat_count).to_string()), Some(next.repeat_count.to_string()));
        diff_optional(&mut changes, "start_date",
            prev.and_then(|e| e.start_date.clone()), next.start_date.clone());
        diff_optional(&mut changes, "end_date",
            prev.and_then(|e| e.end_date.clone()), next.end_date.clone());
        diff_optional(&mut changes, "notes",
            prev.and_then(|e| e.notes.clone()), next.notes.clone());
        diff_optional(&mut changes, "is_private",
            Some((prev.is_some_and(|e| e.is_private) as i32).to_string()), Some((next.is_private as i32).to_string()));

        changes
    }

    pub async fn get_entry_history(
        state: &AppState,
        user_id: i32,
        cid: String,
    ) -> CoreResult<EntryHistoryResponse> {
        let cid = ContentRepository::current_cid(&state.pool, &cid).await?;
        let entry = ListRepository::get_entry(&state.pool, user_id, &cid)
            .await?
            .ok_or_else(|| CoreError::NotFound("error.list.entry_not_found".into()))?;

        let entry_id = entry.id.ok_or_else(|| CoreError::Internal("error.list.missing_id".into()))?;

        let changes = ListRepository::get_entry_history(&state.pool, entry_id, user_id).await?;
        Ok(EntryHistoryResponse { changes })
    }

    pub async fn get_activity_feed(
        state: &AppState,
        user_id: i32,
        limit: i64,
    ) -> CoreResult<EntryHistoryResponse> {
        let changes = ListRepository::get_user_history(&state.pool, user_id, limit).await?;
        Ok(EntryHistoryResponse { changes })
    }
}

/// Records a nullable field only when it actually changed (unset → unset is no change).
pub(crate) fn diff_optional(
    changes: &mut Vec<(&'static str, Option<String>, String)>,
    field: &'static str,
    old: Option<String>,
    new: Option<String>,
) {
    if old != new {
        changes.push((field, old, new.unwrap_or_default()));
    }
}
