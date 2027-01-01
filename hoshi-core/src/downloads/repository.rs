use std::collections::{HashMap, HashSet};

use chrono::Utc;
use sqlx::{SqliteConnection, SqlitePool};

use crate::downloads::types::{DownloadItem, DownloadStatus, DownloadTally, EpisodeToSave};
use crate::error::CoreResult;
use crate::extensions::types::Chapter;

const ITEM_COLUMNS: &str =
    "id, cid, extension, item_id, number, title, status, files_done, files_total, size_bytes, total_bytes, error";
const JOB_COLUMNS: &str =
    "id, cid, extension, item_id, number, folder, files_total, size_bytes, total_bytes, magnet, file_index, file_path";

/// One claimed chapter or episode.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct DownloadJob {
    pub id: i64,
    pub cid: String,
    pub extension: String,
    pub item_id: String,
    pub number: f64,
    pub folder: String,
    pub files_total: Option<i64>,
    pub size_bytes: i64,
    pub total_bytes: Option<i64>,
    /// Set for episodes, together with the next two.
    pub magnet: Option<String>,
    pub file_index: Option<i64>,
    pub file_path: Option<String>,
}

impl DownloadJob {
    pub fn is_episode(&self) -> bool {
        self.magnet.is_some()
    }
}

#[derive(Debug, sqlx::FromRow)]
pub struct SavedRow {
    pub cid: String,
    /// Any chapter of the title, to find its cover.
    pub any_id: i64,
    pub item_count: i64,
    pub size_bytes: i64,
    pub last_saved_at: i64,
}

/// A chapter's folder on disk: `<folder>/<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, sqlx::FromRow)]
pub struct ItemDir {
    pub id: i64,
    pub folder: String,
}

pub struct DownloadRepository;

impl DownloadRepository {
    /// Returns how many were queued; the rest were saved already, or are on their way.
    pub async fn enqueue(
        pool: &SqlitePool,
        user_id: i32,
        cid: &str,
        ext: &str,
        list_json: &str,
        chapters: &[&Chapter],
    ) -> CoreResult<usize> {
        let now = Utc::now().timestamp();
        let mut queued = 0;
        let mut tx = pool.begin().await?;

        sqlx::query("INSERT OR REPLACE INTO download_lists (cid, extension, items) VALUES (?, ?, ?)")
            .bind(cid)
            .bind(ext)
            .bind(list_json)
            .execute(&mut *tx)
            .await?;

        for ch in chapters {
            // Asking again for a failed or paused chapter puts it back in the queue.
            queued += sqlx::query(
                "INSERT INTO download_items (cid, extension, item_id, number, title, folder, queued_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?1, ?6)
                 ON CONFLICT(cid, extension, item_id) DO UPDATE SET
                    status = 'queued', error = NULL, queued_at = excluded.queued_at
                 WHERE status IN ('failed', 'paused')",
            )
                .bind(cid)
                .bind(ext)
                .bind(&ch.id)
                .bind(ch.number)
                .bind(&ch.title)
                .bind(now)
                .execute(&mut *tx)
                .await?
                .rows_affected() as usize;

            sqlx::query(
                "INSERT OR IGNORE INTO download_owners (download_id, user_id, added_at)
                 SELECT id, ?, ? FROM download_items WHERE cid = ? AND extension = ? AND item_id = ?",
            )
                .bind(user_id)
                .bind(now)
                .bind(cid)
                .bind(ext)
                .bind(&ch.id)
                .execute(&mut *tx)
                .await?;
        }

        tx.commit().await?;
        Ok(queued)
    }

    /// Episodes of one torrent. The ones this profile already saved are left as they are.
    /// Returns how many were queued, and the unfinished ones they replaced.
    pub async fn enqueue_episodes(
        pool: &SqlitePool,
        user_id: i32,
        cid: &str,
        ext: &str,
        magnet: &str,
        info_hash: &str,
        episodes: &[EpisodeToSave],
    ) -> CoreResult<(usize, Vec<ItemDir>)> {
        let now = Utc::now().timestamp();
        let mut queued = 0;
        let mut tx = pool.begin().await?;
        for ep in episodes {
            let (saved,): (bool,) = sqlx::query_as(
                "SELECT EXISTS(
                     SELECT 1 FROM download_items i JOIN download_owners o ON o.download_id = i.id
                     WHERE o.user_id = ? AND i.cid = ? AND i.number = ? AND i.status = 'done'
                 )",
            )
                .bind(user_id)
                .bind(cid)
                .bind(ep.number)
                .fetch_one(&mut *tx)
                .await?;
            if saved {
                continue;
            }
            let item_id = format!("{info_hash}:{}", ep.file_index);
            // The same episode from another torrent, e.g. one that failed: this one takes its place.
            sqlx::query(
                "DELETE FROM download_owners WHERE user_id = ? AND download_id IN (
                     SELECT id FROM download_items
                     WHERE cid = ? AND number = ? AND NOT (item_id = ? AND extension = ?)
                 )",
            )
                .bind(user_id)
                .bind(cid)
                .bind(ep.number)
                .bind(&item_id)
                .bind(ext)
                .execute(&mut *tx)
                .await?;
            queued += sqlx::query(
                "INSERT INTO download_items
                    (cid, extension, item_id, number, title, folder, queued_at, magnet, info_hash, file_index, file_path, total_bytes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?1, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(cid, extension, item_id) DO UPDATE SET
                    status = 'queued', error = NULL, queued_at = excluded.queued_at
                 WHERE status IN ('failed', 'paused')",
            )
                .bind(cid)
                .bind(ext)
                .bind(&item_id)
                .bind(ep.number)
                .bind(&ep.title)
                .bind(now)
                .bind(magnet)
                .bind(info_hash)
                .bind(ep.file_index as i64)
                .bind(&ep.file_path)
                .bind(ep.size_bytes)
                .execute(&mut *tx)
                .await?
                .rows_affected() as usize;
            sqlx::query(
                "INSERT OR IGNORE INTO download_owners (download_id, user_id, added_at)
                 SELECT id, ?, ? FROM download_items WHERE cid = ? AND extension = ? AND item_id = ?",
            )
                .bind(user_id)
                .bind(now)
                .bind(cid)
                .bind(ext)
                .bind(&item_id)
                .execute(&mut *tx)
                .await?;
        }
        let gone = Self::delete_unowned(&mut tx).await?;
        tx.commit().await?;
        Ok((queued, gone))
    }

    /// Takes the next chapter, skipping the extensions that are already busy.
    pub async fn claim_chapter(pool: &SqlitePool, busy: &[String]) -> CoreResult<Option<DownloadJob>> {
        let sql = format!(
            "UPDATE download_items SET status = 'downloading', error = NULL
             WHERE id = (
                 SELECT id FROM download_items
                 WHERE status = 'queued' AND magnet IS NULL AND extension NOT IN (SELECT value FROM json_each(?))
                 ORDER BY queued_at, id LIMIT 1
             )
             RETURNING {JOB_COLUMNS}"
        );
        Ok(sqlx::query_as(&sql).bind(serde_json::to_string(busy)?).fetch_optional(pool).await?)
    }

    /// Takes the next episode, or only `(cid, number)` if given.
    pub async fn claim_episode(pool: &SqlitePool, only: Option<&(String, i64)>) -> CoreResult<Option<DownloadJob>> {
        let sql = format!(
            "UPDATE download_items SET status = 'downloading', error = NULL
             WHERE id = (
                 SELECT id FROM download_items
                 WHERE status = 'queued' AND magnet IS NOT NULL AND (?1 IS NULL OR (cid = ?1 AND number = ?2))
                 ORDER BY queued_at, id LIMIT 1
             )
             RETURNING {JOB_COLUMNS}"
        );
        Ok(sqlx::query_as(&sql)
            .bind(only.map(|(cid, _)| cid))
            .bind(only.map(|(_, number)| number))
            .fetch_optional(pool)
            .await?)
    }

    /// (anything queued, any episode queued).
    pub async fn has_queued(pool: &SqlitePool) -> CoreResult<(bool, bool)> {
        Ok(sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM download_items WHERE status = 'queued'),
                    EXISTS(SELECT 1 FROM download_items WHERE status = 'queued' AND magnet IS NOT NULL)",
        )
            .fetch_one(pool)
            .await?)
    }

    /// Files by info-hash, of the torrents that still have something to save.
    pub async fn torrents_in_queue(pool: &SqlitePool) -> CoreResult<HashMap<String, HashSet<String>>> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT info_hash, file_path FROM download_items
             WHERE info_hash IN (SELECT info_hash FROM download_items WHERE info_hash IS NOT NULL AND status != 'done')",
        )
            .fetch_all(pool)
            .await?;
        let mut torrents: HashMap<String, HashSet<String>> = HashMap::new();
        for (hash, path) in rows {
            torrents.entry(hash).or_default().insert(path);
        }
        Ok(torrents)
    }

    /// Progress of an episode: unlike a chapter, it's one file that grows.
    pub async fn set_size(pool: &SqlitePool, id: i64, size: i64) -> CoreResult<()> {
        sqlx::query("UPDATE download_items SET size_bytes = ? WHERE id = ?")
            .bind(size)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// False once it was paused or removed.
    pub async fn is_downloading(pool: &SqlitePool, id: i64) -> CoreResult<bool> {
        let (found,): (bool,) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM download_items WHERE id = ? AND status = 'downloading')",
        )
            .bind(id)
            .fetch_one(pool)
            .await?;
        Ok(found)
    }

    pub async fn exists(pool: &SqlitePool, id: i64) -> CoreResult<bool> {
        let (found,): (bool,) = sqlx::query_as("SELECT EXISTS(SELECT 1 FROM download_items WHERE id = ?)")
            .bind(id)
            .fetch_one(pool)
            .await?;
        Ok(found)
    }

    pub async fn set_progress(pool: &SqlitePool, id: i64, done: i64, total: i64, size: i64) -> CoreResult<()> {
        sqlx::query("UPDATE download_items SET files_done = ?, files_total = ?, size_bytes = ? WHERE id = ?")
            .bind(done)
            .bind(total)
            .bind(size)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Ends a running chapter. Does nothing if it was paused meanwhile.
    pub async fn finish(pool: &SqlitePool, id: i64, status: DownloadStatus, error: Option<&str>) -> CoreResult<()> {
        let finished = matches!(status, DownloadStatus::Done | DownloadStatus::Failed);
        let finished_at = finished.then(|| Utc::now().timestamp());
        sqlx::query(
            "UPDATE download_items SET status = ?, error = ?, finished_at = ?
             WHERE id = ? AND status = 'downloading'",
        )
            .bind(status)
            .bind(error)
            .bind(finished_at)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Whatever was running when the app closed starts again.
    pub async fn recover(pool: &SqlitePool) -> CoreResult<()> {
        sqlx::query("UPDATE download_items SET status = 'queued' WHERE status = 'downloading'")
            .execute(pool)
            .await?;
        Ok(())
    }

    /// `ids: None` = all of the user's.
    pub async fn pause(pool: &SqlitePool, user_id: i32, ids: Option<&[i64]>) -> CoreResult<()> {
        Self::update_owned(
            pool, user_id, ids,
            "UPDATE download_items SET status = 'paused' WHERE status IN ('queued', 'downloading')",
        ).await
    }

    pub async fn resume(pool: &SqlitePool, user_id: i32, ids: Option<&[i64]>) -> CoreResult<()> {
        Self::update_owned(
            pool, user_id, ids,
            "UPDATE download_items SET status = 'queued' WHERE status = 'paused'",
        ).await
    }

    /// Failed chapters go to the end of the queue.
    pub async fn retry(pool: &SqlitePool, user_id: i32, ids: Option<&[i64]>) -> CoreResult<()> {
        Self::update_owned(
            pool, user_id, ids,
            "UPDATE download_items SET status = 'queued', error = NULL, queued_at = unixepoch() WHERE status = 'failed'",
        ).await
    }

    async fn update_owned(pool: &SqlitePool, user_id: i32, ids: Option<&[i64]>, update: &str) -> CoreResult<()> {
        let sql = format!(
            "{update}
             AND id IN (SELECT download_id FROM download_owners WHERE user_id = ?1)
             AND (?2 IS NULL OR id IN (SELECT value FROM json_each(?2)))"
        );
        sqlx::query(&sql)
            .bind(user_id)
            .bind(ids.map(serde_json::to_string).transpose()?)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn queue(pool: &SqlitePool, user_id: i32) -> CoreResult<Vec<DownloadItem>> {
        let sql = format!(
            "SELECT {ITEM_COLUMNS} FROM download_items
             WHERE status != 'done' AND id IN (SELECT download_id FROM download_owners WHERE user_id = ?)
             ORDER BY status != 'downloading', queued_at, id"
        );
        Ok(sqlx::query_as(&sql).bind(user_id).fetch_all(pool).await?)
    }

    /// (downloading or queued, paused).
    pub async fn count_unfinished(pool: &SqlitePool, user_id: i32) -> CoreResult<(i64, i64)> {
        Ok(sqlx::query_as(
            "SELECT COALESCE(SUM(status IN ('downloading', 'queued')), 0), COALESCE(SUM(status = 'paused'), 0)
             FROM download_items WHERE id IN (SELECT download_id FROM download_owners WHERE user_id = ?)",
        )
            .bind(user_id)
            .fetch_one(pool)
            .await?)
    }

    /// The one downloading, or the next.
    pub async fn current(pool: &SqlitePool, user_id: i32) -> CoreResult<Option<DownloadItem>> {
        let sql = format!(
            "SELECT {ITEM_COLUMNS} FROM download_items
             WHERE status IN ('downloading', 'queued')
               AND id IN (SELECT download_id FROM download_owners WHERE user_id = ?)
             ORDER BY status != 'downloading', queued_at, id LIMIT 1"
        );
        Ok(sqlx::query_as(&sql).bind(user_id).fetch_optional(pool).await?)
    }

    /// How everything that ended since then (in seconds) went.
    pub async fn tally(pool: &SqlitePool, user_id: i32, since: i64) -> CoreResult<DownloadTally> {
        Ok(sqlx::query_as(
            "SELECT COALESCE(SUM(status = 'done' AND magnet IS NULL), 0) AS saved_chapters,
                    COALESCE(SUM(status = 'done' AND magnet IS NOT NULL), 0) AS saved_episodes,
                    COALESCE(SUM(status = 'failed' AND magnet IS NULL), 0) AS failed_chapters,
                    COALESCE(SUM(status = 'failed' AND magnet IS NOT NULL), 0) AS failed_episodes
             FROM download_items
             WHERE finished_at >= ? AND id IN (SELECT download_id FROM download_owners WHERE user_id = ?)",
        )
            .bind(since)
            .bind(user_id)
            .fetch_one(pool)
            .await?)
    }

    /// Everything of one title: saved, queued and failed.
    pub async fn items(pool: &SqlitePool, user_id: i32, cid: &str) -> CoreResult<Vec<DownloadItem>> {
        let sql = format!(
            "SELECT {ITEM_COLUMNS} FROM download_items
             WHERE cid = ? AND id IN (SELECT download_id FROM download_owners WHERE user_id = ?)
             ORDER BY number, id"
        );
        Ok(sqlx::query_as(&sql).bind(cid).bind(user_id).fetch_all(pool).await?)
    }

    /// Titles with at least one saved chapter, most recent first.
    pub async fn saved(pool: &SqlitePool, user_id: i32) -> CoreResult<Vec<SavedRow>> {
        let rows = sqlx::query_as(
            "SELECT i.cid, MIN(i.id) AS any_id, COUNT(*) AS item_count, SUM(i.size_bytes) AS size_bytes,
                    MAX(MAX(o.added_at, COALESCE(i.finished_at, 0))) AS last_saved_at
             FROM download_items i
             JOIN download_owners o ON o.download_id = i.id
             WHERE o.user_id = ? AND i.status = 'done'
             GROUP BY i.cid
             ORDER BY last_saved_at DESC, any_id DESC",
        )
            .bind(user_id)
            .fetch_all(pool)
            .await?;
        Ok(rows)
    }

    /// (id, size) of the saved chapters and episodes this profile has finished.
    pub async fn finished(pool: &SqlitePool, user_id: i32) -> CoreResult<Vec<(i64, i64)>> {
        let rows = sqlx::query_as(
            "SELECT i.id, i.size_bytes FROM download_items i
             JOIN download_owners o ON o.download_id = i.id
             WHERE o.user_id = ?1 AND i.status = 'done' AND (
                 EXISTS (
                     SELECT 1 FROM ChapterProgress p
                     WHERE p.user_id = ?1 AND p.cid = i.cid AND p.completed = 1 AND ABS(p.chapter - i.number) < 0.01
                 ) OR EXISTS (
                     SELECT 1 FROM AnimeProgress p
                     WHERE p.user_id = ?1 AND p.cid = i.cid AND p.completed = 1 AND p.episode = i.number
                 )
             )",
        )
            .bind(user_id)
            .fetch_all(pool)
            .await?;
        Ok(rows)
    }

    /// A saved copy of the chapter. Without `item_id`, any version with that number.
    pub async fn find_saved(
        pool: &SqlitePool,
        cid: &str,
        ext: &str,
        number: f64,
        item_id: Option<&str>,
    ) -> CoreResult<Option<(ItemDir, i64)>> {
        let row: Option<(i64, String, i64)> = sqlx::query_as(
            "SELECT id, folder, COALESCE(files_total, 0) FROM download_items
             WHERE cid = ?1 AND extension = ?2 AND status = 'done' AND magnet IS NULL
               AND ABS(number - ?3) < 0.01 AND (?4 IS NULL OR item_id = ?4)
             ORDER BY id LIMIT 1",
        )
            .bind(cid)
            .bind(ext)
            .bind(number)
            .bind(item_id)
            .fetch_optional(pool)
            .await?;
        Ok(row.map(|(id, folder, total)| (ItemDir { id, folder }, total)))
    }

    /// Its files are gone from disk, so it has to be downloaded again.
    pub async fn mark_broken(pool: &SqlitePool, id: i64, error: &str) -> CoreResult<()> {
        sqlx::query(
            "UPDATE download_items SET status = 'failed', error = ?, files_done = 0, size_bytes = 0, finished_at = NULL
             WHERE id = ? AND status = 'done'",
        )
            .bind(error)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn dir(pool: &SqlitePool, id: i64) -> CoreResult<Option<ItemDir>> {
        Ok(sqlx::query_as("SELECT id, folder FROM download_items WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await?)
    }

    pub async fn all_dirs(pool: &SqlitePool) -> CoreResult<HashSet<ItemDir>> {
        Ok(sqlx::query_as("SELECT id, folder FROM download_items")
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect())
    }

    pub async fn folder_in_use(pool: &SqlitePool, folder: &str) -> CoreResult<bool> {
        let (found,): (bool,) = sqlx::query_as("SELECT EXISTS(SELECT 1 FROM download_items WHERE folder = ?)")
            .bind(folder)
            .fetch_one(pool)
            .await?;
        Ok(found)
    }

    /// Takes the chapters off this profile. Returns the ones no other profile keeps,
    /// whose files can go.
    pub async fn remove(pool: &SqlitePool, user_id: i32, ids: &[i64]) -> CoreResult<Vec<ItemDir>> {
        let mut tx = pool.begin().await?;
        sqlx::query("DELETE FROM download_owners WHERE user_id = ? AND download_id IN (SELECT value FROM json_each(?))")
            .bind(user_id)
            .bind(serde_json::to_string(ids)?)
            .execute(&mut *tx)
            .await?;
        let gone = Self::delete_unowned(&mut tx).await?;
        tx.commit().await?;
        Ok(gone)
    }

    /// Chapters left without a profile, e.g. after deleting one.
    pub async fn remove_unowned(pool: &SqlitePool) -> CoreResult<Vec<ItemDir>> {
        let mut tx = pool.begin().await?;
        let gone = Self::delete_unowned(&mut tx).await?;
        tx.commit().await?;
        Ok(gone)
    }

    async fn delete_unowned(conn: &mut SqliteConnection) -> CoreResult<Vec<ItemDir>> {
        let gone = sqlx::query_as(
            "DELETE FROM download_items WHERE id NOT IN (SELECT download_id FROM download_owners)
             RETURNING id, folder",
        )
            .fetch_all(&mut *conn)
            .await?;
        sqlx::query(
            "DELETE FROM download_lists WHERE NOT EXISTS (
                 SELECT 1 FROM download_items i
                 WHERE i.cid = download_lists.cid AND i.extension = download_lists.extension
             )",
        )
            .execute(&mut *conn)
            .await?;
        Ok(gone)
    }

    pub async fn chapter_list(pool: &SqlitePool, cid: &str, ext: &str) -> CoreResult<Option<String>> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT items FROM download_lists WHERE cid = ? AND extension = ?")
                .bind(cid)
                .bind(ext)
                .fetch_optional(pool)
                .await?;
        Ok(row.map(|(items,)| items))
    }

    /// Only for titles that already have one.
    pub async fn update_chapter_list(pool: &SqlitePool, cid: &str, ext: &str, items: &str) -> CoreResult<()> {
        sqlx::query("UPDATE download_lists SET items = ? WHERE cid = ? AND extension = ?")
            .bind(items)
            .bind(cid)
            .bind(ext)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// (bytes on disk, saved chapters) of every profile. Half-downloaded ones count as bytes.
    pub async fn totals(pool: &SqlitePool) -> CoreResult<(i64, i64)> {
        Ok(sqlx::query_as(
            "SELECT COALESCE(SUM(size_bytes), 0), COALESCE(SUM(status = 'done'), 0) FROM download_items",
        )
            .fetch_one(pool)
            .await?)
    }

    /// Bytes of what only other profiles have.
    pub async fn others_size(pool: &SqlitePool, user_id: i32) -> CoreResult<i64> {
        let (size,): (i64,) = sqlx::query_as(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM download_items
             WHERE id NOT IN (SELECT download_id FROM download_owners WHERE user_id = ?)",
        )
            .bind(user_id)
            .fetch_one(pool)
            .await?;
        Ok(size)
    }

    /// Part of merging two titles; the loser's rows go away with its content.
    pub async fn merge_conn(conn: &mut SqliteConnection, survivor_cid: &str, loser_cid: &str) -> CoreResult<()> {
        // Both had it, but only the loser's is saved: that's the one that stays.
        sqlx::query(
            "INSERT OR IGNORE INTO download_owners (download_id, user_id, added_at)
             SELECT l.id, o.user_id, o.added_at
             FROM download_items l
             JOIN download_items s ON s.cid = ? AND s.extension = l.extension AND s.item_id = l.item_id
             JOIN download_owners o ON o.download_id = s.id
             WHERE l.cid = ? AND l.status = 'done' AND s.status != 'done'",
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .execute(&mut *conn)
            .await?;
        sqlx::query(
            "DELETE FROM download_items WHERE cid = ? AND status != 'done' AND (extension, item_id) IN (
                 SELECT extension, item_id FROM download_items WHERE cid = ? AND status = 'done'
             )",
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .execute(&mut *conn)
            .await?;
        for table in ["download_items", "download_lists"] {
            sqlx::query(&format!("UPDATE OR IGNORE {table} SET cid = ? WHERE cid = ?"))
                .bind(survivor_cid)
                .bind(loser_cid)
                .execute(&mut *conn)
                .await?;
        }
        // Still on the loser = both had the chapter: its profiles move to the survivor's copy.
        sqlx::query(
            "INSERT OR IGNORE INTO download_owners (download_id, user_id, added_at)
             SELECT s.id, o.user_id, o.added_at
             FROM download_items l
             JOIN download_items s ON s.cid = ? AND s.extension = l.extension AND s.item_id = l.item_id
             JOIN download_owners o ON o.download_id = l.id
             WHERE l.cid = ?",
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .execute(&mut *conn)
            .await?;
        Ok(())
    }
}
