use std::collections::HashMap;

use sqlx::{SqliteConnection, SqlitePool};
use crate::content::repositories::{placeholders, IN_CHUNK};
use crate::error::CoreResult;
use crate::list::types::{EntrySource, EntrySourceRow, ListEntry, ListEntryChange, FinalFields, ScoreDistribution, UserStats};

pub struct ListRepository;

pub type SyncJobRow = (i64, i32, String, String, String, Option<String>, i32, Option<String>);

impl ListRepository {
    pub async fn get_entry(pool: &SqlitePool, user_id: i32, cid: &str) -> CoreResult<Option<ListEntry>> {
        let mut conn = pool.acquire().await?;
        Self::get_entry_conn(&mut conn, user_id, cid).await
    }

    pub async fn get_entry_conn(conn: &mut SqliteConnection, user_id: i32, cid: &str) -> CoreResult<Option<ListEntry>> {
        let row = sqlx::query_as::<_, ListEntry>(
            "SELECT * FROM ListEntry WHERE user_id = ? AND cid = ?",
        )
            .bind(user_id)
            .bind(cid)
            .fetch_optional(&mut *conn)
            .await?;
        Ok(row)
    }

    pub async fn get_entries(
        pool: &SqlitePool,
        user_id: i32,
        status: Option<&str>,
    ) -> CoreResult<Vec<ListEntry>> {
        let rows = match status {
            Some(s) => sqlx::query_as::<_, ListEntry>(
                "SELECT * FROM ListEntry WHERE user_id = ? AND status = ? ORDER BY updated_at DESC",
            )
                .bind(user_id)
                .bind(s)
                .fetch_all(pool)
                .await?,
            None => sqlx::query_as::<_, ListEntry>(
                "SELECT * FROM ListEntry WHERE user_id = ? ORDER BY updated_at DESC",
            )
                .bind(user_id)
                .fetch_all(pool)
                .await?,
        };
        Ok(rows)
    }

    pub async fn upsert_entry(
        pool: &SqlitePool,
        user_id: i32,
        cid: &str,
        fields: &FinalFields,
    ) -> CoreResult<usize> {
        let mut conn = pool.acquire().await?;
        Self::upsert_entry_conn(&mut conn, user_id, cid, fields).await
    }

    pub async fn upsert_entry_conn(
        conn: &mut SqliteConnection,
        user_id: i32,
        cid: &str,
        fields: &FinalFields,
    ) -> CoreResult<usize> {
        let rows = sqlx::query(
            r#"
            INSERT INTO ListEntry
                (user_id, cid, status, progress, score, start_date, end_date,
                 repeat_count, notes, is_private, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
            ON CONFLICT(user_id, cid) DO UPDATE SET
                status       = excluded.status,
                progress     = excluded.progress,
                score        = excluded.score,
                start_date   = excluded.start_date,
                end_date     = excluded.end_date,
                repeat_count = excluded.repeat_count,
                notes        = excluded.notes,
                is_private   = excluded.is_private,
                updated_at   = CURRENT_TIMESTAMP
            "#,
        )
            .bind(user_id)
            .bind(cid)
            .bind(&fields.status)
            .bind(fields.progress)
            .bind(fields.score)
            .bind(&fields.start_date)
            .bind(&fields.end_date)
            .bind(fields.repeat_count)
            .bind(&fields.notes)
            .bind(fields.is_private)
            .execute(&mut *conn)
            .await?
            .rows_affected() as usize;
        Ok(rows)
    }

    pub async fn delete_entry(pool: &SqlitePool, user_id: i32, cid: &str) -> CoreResult<bool> {
        let mut conn = pool.acquire().await?;
        Self::delete_entry_conn(&mut conn, user_id, cid).await
    }

    pub async fn delete_entry_conn(conn: &mut SqliteConnection, user_id: i32, cid: &str) -> CoreResult<bool> {
        let rows = sqlx::query(
            "DELETE FROM ListEntry WHERE user_id = ? AND cid = ?",
        )
            .bind(user_id)
            .bind(cid)
            .execute(&mut *conn)
            .await?
            .rows_affected();
        Ok(rows > 0)
    }

    pub async fn get_user_stats(pool: &SqlitePool, user_id: i32) -> CoreResult<UserStats> {
        type StatsRow = (i32, i32, i32, i32, i32, i32, i32, Option<f64>, Option<i64>, i32, i32, i32, i32, i32);
        let (
            total_entries, watching, completed, planning, paused, dropped, repeating,
            mean_score, days_since_last_activity, total_rewatches, entries_with_notes,
            private_entries, total_episodes, total_chapters,
        ): StatsRow = sqlx::query_as(
            "SELECT
                COUNT(*),
                COALESCE(SUM(le.status = 'CURRENT'), 0),
                COALESCE(SUM(le.status = 'COMPLETED'), 0),
                COALESCE(SUM(le.status = 'PLANNING'), 0),
                COALESCE(SUM(le.status = 'PAUSED'), 0),
                COALESCE(SUM(le.status = 'DROPPED'), 0),
                COALESCE(SUM(le.status = 'REPEATING'), 0),
                AVG(le.score),
                CAST(julianday('now') - julianday(MAX(le.updated_at)) AS INTEGER),
                COALESCE(SUM(le.repeat_count), 0),
                COALESCE(SUM(le.notes IS NOT NULL AND le.notes != ''), 0),
                COALESCE(SUM(le.is_private = 1), 0),
                COALESCE(SUM(CASE WHEN le.status = 'COMPLETED' AND c.type = 'anime' THEN le.progress END), 0),
                COALESCE(SUM(CASE WHEN le.status = 'COMPLETED' AND c.type IN ('manga', 'novel') THEN le.progress END), 0)
             FROM ListEntry le
             LEFT JOIN content c ON c.cid = le.cid
             WHERE le.user_id = ?",
        )
            .bind(user_id)
            .fetch_one(pool)
            .await?;

        let score_distribution: Vec<ScoreDistribution> = sqlx::query_as(
            // By position: a plain `score` would be the column, before rounding.
            "SELECT CAST(ROUND(score) AS INTEGER) AS score, COUNT(*) AS count
             FROM ListEntry
             WHERE user_id = ? AND score IS NOT NULL AND score >= 1 AND score <= 10
             GROUP BY 1 ORDER BY 1 ASC",
        )
            .bind(user_id)
            .fetch_all(pool)
            .await?;

        let started = total_entries - planning;
        let completion_rate = (started > 0).then(|| completed as f64 / started as f64);

        Ok(UserStats {
            total_entries,
            watching,
            completed,
            planning,
            paused,
            dropped,
            repeating,
            total_episodes,
            total_chapters,
            mean_score,
            score_distribution,
            days_since_last_activity,
            completion_rate,
            total_rewatches,
            entries_with_notes,
            private_entries,
        })
    }

    pub async fn get_entries_by_cids(
        pool: &SqlitePool,
        user_id: i32,
        cids: &[String],
    ) -> CoreResult<Vec<ListEntry>> {
        if cids.is_empty() {
            return Ok(vec![]);
        }
        let placeholders = cids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "SELECT * FROM ListEntry WHERE user_id = ? AND cid IN ({})",
            placeholders
        );
        let mut query = sqlx::query_as::<_, ListEntry>(&sql).bind(user_id);
        for cid in cids {
            query = query.bind(cid);
        }
        Ok(query.fetch_all(pool).await?)
    }

    pub async fn insert_changes(
        pool: &SqlitePool,
        entry_id: i64,
        user_id: i32,
        source: &str,
        tracker: Option<&str>,
        changes: &[(&str, Option<String>, String)], // (field, old, new)
    ) -> CoreResult<()> {
        let mut conn = pool.acquire().await?;
        Self::insert_changes_conn(&mut conn, entry_id, user_id, source, tracker, changes).await
    }

    pub async fn insert_changes_conn(
        conn: &mut SqliteConnection,
        entry_id: i64,
        user_id: i32,
        source: &str,
        tracker: Option<&str>,
        changes: &[(&str, Option<String>, String)], // (field, old, new)
    ) -> CoreResult<()> {
        for (field, old_value, new_value) in changes {
            sqlx::query(
                r#"INSERT INTO ListEntryChange
               (entry_id, user_id, source, tracker, field, old_value, new_value)
               VALUES (?, ?, ?, ?, ?, ?, ?)"#,
            )
                .bind(entry_id)
                .bind(user_id)
                .bind(source)
                .bind(tracker)
                .bind(field)
                .bind(old_value.as_deref())
                .bind(new_value)
                .execute(&mut *conn)
                .await?;
        }
        Ok(())
    }

    pub async fn insert_deletion_change(
        pool: &SqlitePool,
        entry_id: i64,
        user_id: i32,
        source: &str,
    ) -> CoreResult<()> {
        sqlx::query(
            r#"INSERT INTO ListEntryChange
           (entry_id, user_id, source, field, old_value, new_value)
           VALUES (?, ?, ?, 'deleted', NULL, 'true')"#,
        )
            .bind(entry_id)
            .bind(user_id)
            .bind(source)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn get_entry_history(
        pool: &SqlitePool,
        entry_id: i64,
        user_id: i32,
    ) -> CoreResult<Vec<ListEntryChange>> {
        let rows = sqlx::query_as::<_, ListEntryChange>(
            "SELECT * FROM ListEntryChange
         WHERE entry_id = ? AND user_id = ?
         ORDER BY changed_at DESC",
        )
            .bind(entry_id)
            .bind(user_id)
            .fetch_all(pool)
            .await?;
        Ok(rows)
    }

    pub async fn get_user_history(
        pool: &SqlitePool,
        user_id: i32,
        limit: i64,
    ) -> CoreResult<Vec<ListEntryChange>> {
        let rows = sqlx::query_as::<_, ListEntryChange>(
            "SELECT * FROM ListEntryChange
         WHERE user_id = ?
         ORDER BY changed_at DESC
         LIMIT ?",
        )
            .bind(user_id)
            .bind(limit)
            .fetch_all(pool)
            .await?;
        Ok(rows)
    }

    pub async fn upsert_entry_source(
        pool: &SqlitePool,
        entry_id: i64,
        user_id: i32,
        tracker: &str,
        remote_id: &str,
        snapshot: &serde_json::Value,
    ) -> CoreResult<()> {
        sqlx::query(
            r#"INSERT INTO ListEntrySource (entry_id, user_id, tracker, remote_id, remote_snapshot, synced_at)
           VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
           ON CONFLICT(entry_id, tracker) DO UPDATE SET
               remote_id       = excluded.remote_id,
               remote_snapshot = excluded.remote_snapshot,
               synced_at       = CURRENT_TIMESTAMP"#,
        )
            .bind(entry_id)
            .bind(user_id)
            .bind(tracker)
            .bind(remote_id)
            .bind(snapshot.to_string())
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn get_entry_sources_by_entry_ids(
        pool: &SqlitePool,
        entry_ids: &[i64],
    ) -> CoreResult<HashMap<i64, Vec<EntrySource>>> {
        let mut out: HashMap<i64, Vec<EntrySource>> = HashMap::new();
        for chunk in entry_ids.chunks(IN_CHUNK) {
            let sql = format!(
                "SELECT entry_id, tracker, remote_id, synced_at, remote_snapshot \
                 FROM ListEntrySource WHERE entry_id IN ({})",
                placeholders(chunk.len()),
            );
            let mut q = sqlx::query_as::<_, (i64, String, String, Option<String>, Option<String>)>(&sql);
            for id in chunk {
                q = q.bind(*id);
            }
            for (entry_id, tracker, remote_id, synced_at, remote_snapshot) in q.fetch_all(pool).await? {
                out.entry(entry_id).or_default().push(EntrySource::from(EntrySourceRow {
                    tracker, remote_id, synced_at, remote_snapshot,
                }));
            }
        }
        Ok(out)
    }

    pub async fn get_entry_source_snapshot(
        pool: &SqlitePool,
        entry_id: i64,
        tracker: &str,
    ) -> CoreResult<Option<serde_json::Value>> {
        let raw: Option<String> = sqlx::query_scalar(
            "SELECT remote_snapshot FROM ListEntrySource WHERE entry_id = ? AND tracker = ?",
        )
            .bind(entry_id)
            .bind(tracker)
            .fetch_optional(pool)
            .await?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }


    /// Whether a local change to this entry is waiting for the tracker, or reached it after `since`.
    /// A delete that failed counts too: the title is still there, but it was removed here.
    pub async fn has_sync_job_since(
        pool: &SqlitePool,
        user_id: i32,
        cid: &str,
        tracker: &str,
        since: i64,
    ) -> CoreResult<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM TrackerSyncJob
              WHERE user_id = ? AND cid = ? AND tracker_name = ?
                AND (status IN ('PENDING', 'RUNNING')
                     OR (status = 'DONE' AND updated_at >= datetime(?, 'unixepoch'))
                     OR (status = 'FAILED' AND op = 'DELETE'
                         AND NOT EXISTS (SELECT 1 FROM ListEntry WHERE user_id = ? AND cid = ?))))",
        )
            .bind(user_id)
            .bind(cid)
            .bind(tracker)
            .bind(since)
            .bind(user_id)
            .bind(cid)
            .fetch_one(pool)
            .await?)
    }

    /// Failed deletes of titles that are back on the list: running them would remove those.
    async fn drop_stale_deletes(pool: &SqlitePool) -> CoreResult<()> {
        sqlx::query(
            "DELETE FROM TrackerSyncJob AS j
              WHERE status = 'FAILED' AND op = 'DELETE'
                AND EXISTS (SELECT 1 FROM ListEntry e WHERE e.user_id = j.user_id AND e.cid = j.cid)",
        )
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Startup recovery: interrupted jobs go back to PENDING, and failed deletes get another go
    /// (until they work, that title is ignored when pulling from the tracker).
    pub async fn recover_sync_jobs(pool: &SqlitePool, retain_days: i64) -> CoreResult<()> {
        Self::drop_stale_deletes(pool).await?;
        sqlx::query(
            "UPDATE OR IGNORE TrackerSyncJob
                SET status = 'PENDING', attempts = 0, next_run_at = unixepoch(), updated_at = CURRENT_TIMESTAMP
              WHERE status = 'FAILED' AND op = 'DELETE'",
        )
            .execute(pool)
            .await?;
        sqlx::query("UPDATE OR IGNORE TrackerSyncJob SET status = 'PENDING' WHERE status = 'RUNNING'")
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM TrackerSyncJob WHERE status = 'RUNNING'")
            .execute(pool)
            .await?;
        sqlx::query(
            "DELETE FROM TrackerSyncJob
             WHERE status IN ('DONE', 'SKIPPED')
               AND updated_at < datetime('now', '-' || ? || ' days')",
        )
            .bind(retain_days)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Latest op wins. Re-enqueueing resets attempts/backoff and takes the new batch_id, and
    /// replaces a failed job: retrying that one later would undo this.
    /// Runs on a connection/transaction so a whole set of jobs can be written atomically.
    pub async fn enqueue_sync_job_conn(
        conn: &mut SqliteConnection,
        user_id: i32,
        cid: &str,
        tracker: &str,
        op: &str,
        remote_id: Option<&str>,
        batch_id: Option<&str>,
    ) -> CoreResult<()> {
        sqlx::query(
            "DELETE FROM TrackerSyncJob
              WHERE user_id = ? AND cid = ? AND tracker_name = ? AND status = 'FAILED'",
        )
            .bind(user_id)
            .bind(cid)
            .bind(tracker)
            .execute(&mut *conn)
            .await?;
        sqlx::query(
            r#"
            INSERT INTO TrackerSyncJob
                (user_id, cid, tracker_name, op, status, remote_id, batch_id, next_run_at)
            VALUES (?, ?, ?, ?, 'PENDING', ?, ?, unixepoch())
            ON CONFLICT(user_id, cid, tracker_name) WHERE status = 'PENDING' DO UPDATE SET
                op          = excluded.op,
                remote_id   = COALESCE(excluded.remote_id, remote_id),
                batch_id    = COALESCE(excluded.batch_id, batch_id),
                attempts    = 0,
                next_run_at = unixepoch(),
                last_error  = NULL,
                updated_at  = CURRENT_TIMESTAMP
            "#,
        )
            .bind(user_id)
            .bind(cid)
            .bind(tracker)
            .bind(op)
            .bind(remote_id)
            .bind(batch_id)
            .execute(&mut *conn)
            .await?;
        Ok(())
    }

    /// `(status, count)` per status for one batch.
    pub async fn sync_batch_status_counts(
        pool: &SqlitePool,
        user_id: i32,
        batch_id: &str,
    ) -> CoreResult<Vec<(String, i64)>> {
        let rows = sqlx::query_as(
            "SELECT status, COUNT(*) FROM TrackerSyncJob
             WHERE user_id = ? AND batch_id = ? GROUP BY status",
        )
            .bind(user_id)
            .bind(batch_id)
            .fetch_all(pool)
            .await?;
        Ok(rows)
    }

    /// `(cid, tracker_name, op, status, last_error)` of a batch's FAILED/SKIPPED jobs.
    pub async fn sync_batch_issue_rows(
        pool: &SqlitePool,
        user_id: i32,
        batch_id: &str,
    ) -> CoreResult<Vec<(String, String, String, String, Option<String>)>> {
        let rows = sqlx::query_as(
            "SELECT cid, tracker_name, op, status, last_error FROM TrackerSyncJob
             WHERE user_id = ? AND batch_id = ? AND status IN ('FAILED', 'SKIPPED')
             ORDER BY status, tracker_name, cid
             LIMIT 500",
        )
            .bind(user_id)
            .bind(batch_id)
            .fetch_all(pool)
            .await?;
        Ok(rows)
    }

    /// `(tracker_name, status, count)` for PENDING/RUNNING/FAILED jobs of a user.
    pub async fn sync_job_counts(
        pool: &SqlitePool,
        user_id: i32,
    ) -> CoreResult<Vec<(String, String, i64)>> {
        let rows = sqlx::query_as(
            "SELECT tracker_name, status, COUNT(*) FROM TrackerSyncJob
             WHERE user_id = ? AND status IN ('PENDING', 'RUNNING', 'FAILED')
             GROUP BY tracker_name, status",
        )
            .bind(user_id)
            .fetch_all(pool)
            .await?;
        Ok(rows)
    }

    pub async fn requeue_failed_sync_jobs(
        pool: &SqlitePool,
        user_id: i32,
        batch_id: Option<&str>,
    ) -> CoreResult<usize> {
        Self::drop_stale_deletes(pool).await?;
        let n = sqlx::query(
            "UPDATE OR IGNORE TrackerSyncJob
                SET status = 'PENDING', attempts = 0, next_run_at = unixepoch(),
                    last_error = NULL, updated_at = CURRENT_TIMESTAMP
              WHERE user_id = ? AND status = 'FAILED' AND (? IS NULL OR batch_id = ?)",
        )
            .bind(user_id)
            .bind(batch_id)
            .bind(batch_id)
            .execute(pool)
            .await?
            .rows_affected() as usize;
        Ok(n)
    }

    pub async fn cancel_pending_sync_batch(
        pool: &SqlitePool,
        user_id: i32,
        batch_id: &str,
    ) -> CoreResult<usize> {
        let n = sqlx::query(
            "DELETE FROM TrackerSyncJob WHERE user_id = ? AND batch_id = ? AND status = 'PENDING'",
        )
            .bind(user_id)
            .bind(batch_id)
            .execute(pool)
            .await?
            .rows_affected() as usize;
        Ok(n)
    }

    pub async fn pending_sync_trackers(pool: &SqlitePool, user_id: i32) -> CoreResult<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT tracker_name FROM TrackerSyncJob WHERE user_id = ? AND status = 'PENDING'",
        )
            .bind(user_id)
            .fetch_all(pool)
            .await?)
    }

    /// Atomically claim the next due PENDING job of a tracker (→ RUNNING, attempts + 1).
    /// Interactive edits (no batch_id) are claimed before batch jobs.
    pub async fn claim_next_sync_job(
        pool: &SqlitePool,
        tracker: &str,
        now: i64,
    ) -> CoreResult<Option<SyncJobRow>> {
        let row = sqlx::query_as(
            r#"
            UPDATE TrackerSyncJob
               SET status = 'RUNNING', attempts = attempts + 1, updated_at = CURRENT_TIMESTAMP
             WHERE id = (
                SELECT id FROM TrackerSyncJob
                 WHERE tracker_name = ? AND status = 'PENDING' AND next_run_at <= ?
                 ORDER BY (batch_id IS NOT NULL) ASC, next_run_at ASC, id ASC
                 LIMIT 1
             )
            RETURNING id, user_id, cid, tracker_name, op, remote_id, attempts, batch_id
            "#,
        )
            .bind(tracker)
            .bind(now)
            .fetch_optional(pool)
            .await?;
        Ok(row)
    }

    pub async fn next_pending_sync_run_at(pool: &SqlitePool, tracker: &str) -> CoreResult<Option<i64>> {
        let next: Option<i64> = sqlx::query_scalar(
            "SELECT MIN(next_run_at) FROM TrackerSyncJob WHERE tracker_name = ? AND status = 'PENDING'",
        )
            .bind(tracker)
            .fetch_one(pool)
            .await?;
        Ok(next)
    }

    pub async fn complete_sync_job(
        pool: &SqlitePool,
        id: i64,
        status: &str,
        reason: Option<&str>,
    ) -> CoreResult<()> {
        sqlx::query(
            "UPDATE TrackerSyncJob SET status = ?, last_error = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
            .bind(status)
            .bind(reason)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Push every PENDING job of this user/tracker to at least `until`, tagging it with `reason`.
    pub async fn defer_pending_sync_jobs(
        pool: &SqlitePool,
        user_id: i32,
        tracker: &str,
        until: i64,
        reason: &str,
    ) -> CoreResult<u64> {
        Ok(sqlx::query(
            "UPDATE TrackerSyncJob
                SET next_run_at = MAX(next_run_at, ?), last_error = ?, updated_at = CURRENT_TIMESTAMP
              WHERE user_id = ? AND tracker_name = ? AND status = 'PENDING'",
        )
            .bind(until)
            .bind(reason)
            .bind(user_id)
            .bind(tracker)
            .execute(pool)
            .await?
            .rows_affected())
    }

    /// Make this user's auth-deferred PENDING jobs due now (after a reconnect).
    pub async fn expedite_auth_deferred_sync_jobs(
        pool: &SqlitePool,
        user_id: i32,
        tracker: &str,
        now: i64,
    ) -> CoreResult<u64> {
        Ok(sqlx::query(
            "UPDATE TrackerSyncJob
                SET next_run_at = ?, updated_at = CURRENT_TIMESTAMP
              WHERE user_id = ? AND tracker_name = ? AND status = 'PENDING'
                AND last_error = 'auth_expired' AND next_run_at > ?",
        )
            .bind(now)
            .bind(user_id)
            .bind(tracker)
            .bind(now)
            .execute(pool)
            .await?
            .rows_affected())
    }

    /// RUNNING → PENDING for a later run. `burn_attempt = false` refunds the attempt
    /// taken at claim time. If a newer PENDING job exists for the same entry/tracker the
    /// unique index rejects the update; this job is superseded, so it is dropped.
    pub async fn release_sync_job(
        pool: &SqlitePool,
        id: i64,
        next_run_at: i64,
        burn_attempt: bool,
        reason: Option<&str>,
    ) -> CoreResult<()> {
        let refund = if burn_attempt { 0 } else { 1 };
        let n = sqlx::query(
            "UPDATE OR IGNORE TrackerSyncJob
                SET status = 'PENDING', next_run_at = ?, last_error = ?,
                    attempts = MAX(attempts - ?, 0), updated_at = CURRENT_TIMESTAMP
              WHERE id = ?",
        )
            .bind(next_run_at)
            .bind(reason)
            .bind(refund)
            .bind(id)
            .execute(pool)
            .await?
            .rows_affected();

        if n == 0 {
            sqlx::query("DELETE FROM TrackerSyncJob WHERE id = ?")
                .bind(id)
                .execute(pool)
                .await?;
        }
        Ok(())
    }
}