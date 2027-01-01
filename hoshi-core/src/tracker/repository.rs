use std::collections::HashMap;

use chrono::Utc;
use sqlx::{SqliteConnection, SqlitePool};

use crate::content::repositories::{placeholders, IN_CHUNK};

use crate::error::CoreResult;
use crate::tracker::types::{TrackerIntegration, TrackerMapping};

pub struct TrackerRepository;

impl TrackerRepository {
    pub async fn save_integration(
        pool: &SqlitePool,
        user_id: i32,
        tracker_name: &str,
        tracker_user_id: &str,
        access_token: &str,
        refresh_token: Option<&str>,
        token_type: &str,
        expires_at: i64,
        display_name: Option<&str>,
        avatar_url: Option<&str>,
        profile_url: Option<&str>,
        score_format: Option<&str>,
    ) -> CoreResult<()> {
        sqlx::query(
            r#"
    INSERT INTO UserIntegration
        (user_id, tracker_name, tracker_user_id, access_token, refresh_token,
         token_type, expires_at, display_name, avatar_url, profile_url, score_format)
    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
    ON CONFLICT(user_id, tracker_name) DO UPDATE SET
        tracker_user_id = excluded.tracker_user_id,
        access_token    = excluded.access_token,
        refresh_token   = excluded.refresh_token,
        token_type      = excluded.token_type,
        expires_at      = excluded.expires_at,
        display_name    = excluded.display_name,
        avatar_url      = excluded.avatar_url,
        profile_url     = excluded.profile_url,
        score_format    = excluded.score_format,
        updated_at      = strftime('%s', 'now')
    "#,
        )
            .bind(user_id)
            .bind(tracker_name)
            .bind(tracker_user_id)
            .bind(access_token)
            .bind(refresh_token)
            .bind(token_type)
            .bind(expires_at)
            .bind(display_name)
            .bind(avatar_url)
            .bind(profile_url)
            .bind(score_format)
            .execute(pool)
            .await?;

        Ok(())
    }

    /// Also drops what was still waiting to be sent: the next login may be another account.
    pub async fn delete_integration(
        pool: &SqlitePool,
        user_id: i32,
        tracker_name: &str,
    ) -> CoreResult<bool> {
        sqlx::query(
            "DELETE FROM TrackerSyncJob
              WHERE user_id = ? AND tracker_name = ? AND status IN ('PENDING', 'FAILED')",
        )
            .bind(user_id)
            .bind(tracker_name)
            .execute(pool)
            .await?;
        let result = sqlx::query(
            "DELETE FROM UserIntegration WHERE user_id = ? AND tracker_name = ?",
        )
            .bind(user_id)
            .bind(tracker_name)
            .execute(pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    /// Forgets what the tracker had at the last sync.
    pub async fn delete_sources(pool: &SqlitePool, user_id: i32, tracker_name: &str) -> CoreResult<()> {
        sqlx::query("DELETE FROM ListEntrySource WHERE user_id = ? AND tracker = ?")
            .bind(user_id)
            .bind(tracker_name)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn get_user_integrations(
        pool: &SqlitePool,
        user_id: i32,
    ) -> CoreResult<Vec<TrackerIntegration>> {
        let rows: Vec<(
            i32,
            String,
            String,
            String,
            Option<String>,
            String,
            i64,
            i32,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<i32>,
            Option<i64>,
            Option<String>,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT user_id, tracker_name, tracker_user_id, access_token, refresh_token,
            token_type, expires_at, sync_enabled,
            display_name, avatar_url, profile_url, total_entries,
            CAST(last_synced_at AS INTEGER) as last_synced_at,
            CAST(created_at AS TEXT) as created_at,
            CAST(updated_at AS TEXT) as updated_at,
            score_format
     FROM UserIntegration WHERE user_id = ?",
        )
            .bind(user_id)
            .fetch_all(pool)
            .await?;

        Ok(rows
            .into_iter()
            .map(|(
                      user_id,
                      tracker_name,
                      tracker_user_id,
                      access_token,
                      refresh_token,
                      token_type,
                      expires_at,
                      sync_enabled,
                      display_name,
                      avatar_url,
                      profile_url,
                      total_entries,
                      last_synced_at,
                      created_at,
                      updated_at,
                      score_format,
                  )| {
                TrackerIntegration {
                    user_id,
                    tracker_name,
                    tracker_user_id,
                    access_token,
                    refresh_token,
                    token_type,
                    expires_at,
                    sync_enabled: sync_enabled == 1,
                    display_name,
                    avatar_url,
                    profile_url,
                    total_entries,
                    last_synced_at,
                    created_at: created_at.and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
                    updated_at: updated_at.and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
                    score_format,
                }
            })
            .collect())
    }

    pub async fn set_sync_enabled(
        pool: &SqlitePool,
        user_id: i32,
        tracker_name: &str,
        enabled: bool,
    ) -> CoreResult<()> {
        sqlx::query(
            "UPDATE UserIntegration
             SET sync_enabled = ?, updated_at = strftime('%s', 'now')
             WHERE user_id = ? AND tracker_name = ?",
        )
            .bind(enabled)
            .bind(user_id)
            .bind(tracker_name)
            .execute(pool)
            .await?;

        Ok(())
    }

    /// Saves an id found automatically. Does nothing (false) if the entry already has one for this
    /// tracker, another entry owns the id, or the user removed it from this one.
    pub async fn add_mapping(pool: &SqlitePool, cid: &str, tracker_name: &str, tracker_id: &str) -> CoreResult<bool> {
        let now = Utc::now().timestamp();
        let result = sqlx::query(
            r#"
            INSERT OR IGNORE INTO tracker_mappings
                (cid, tracker_name, tracker_id, tracker_url, created_at, updated_at)
            SELECT ?1, ?2, ?3, NULL, ?4, ?4
            WHERE NOT EXISTS (SELECT 1 FROM removed_tracker_ids WHERE cid = ?1 AND tracker_name = ?2 AND tracker_id = ?3)
              AND NOT EXISTS (SELECT 1 FROM merged_tracker_ids WHERE cid <> ?1 AND tracker_name = ?2 AND tracker_id = ?3)
            "#,
        )
            .bind(cid)
            .bind(tracker_name)
            .bind(tracker_id)
            .bind(now)
            .execute(pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Another id of a title that already has one on this tracker. Not if it's any entry's own id.
    pub async fn add_other_id(pool: &SqlitePool, cid: &str, tracker_name: &str, tracker_id: &str) -> CoreResult<()> {
        if Self::find_cid_by_tracker(pool, tracker_name, tracker_id).await?.is_some()
            || Self::was_removed(pool, cid, tracker_name, tracker_id).await?
            || Self::find_tracker_id_by_cid(pool, cid, tracker_name).await?.is_none()
        {
            return Ok(());
        }
        sqlx::query("INSERT OR IGNORE INTO merged_tracker_ids (tracker_name, tracker_id, cid) VALUES (?, ?, ?)")
            .bind(tracker_name)
            .bind(tracker_id)
            .bind(cid)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Like `add_mapping`, but replaces the entry's current ID for this tracker.
    /// Fails if another entry already holds the ID.
    pub async fn set_mapping(pool: &SqlitePool, cid: &str, tracker_name: &str, tracker_id: &str) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        sqlx::query(
            r#"
            INSERT INTO tracker_mappings (cid, tracker_name, tracker_id, tracker_url, created_at, updated_at)
            VALUES (?, ?, ?, NULL, ?, ?)
            ON CONFLICT(cid, tracker_name) DO UPDATE SET
                tracker_id = excluded.tracker_id,
                tracker_url = NULL,
                updated_at = excluded.updated_at
            "#,
        )
            .bind(cid)
            .bind(tracker_name)
            .bind(tracker_id)
            .bind(now)
            .bind(now)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Changes which of a title's ids on a tracker is the entry's. The one it had still leads to it.
    pub async fn follow_id(pool: &SqlitePool, cid: &str, tracker_name: &str, tracker_id: &str) -> CoreResult<()> {
        let Some(old) = Self::find_tracker_id_by_cid(pool, cid, tracker_name).await? else { return Ok(()) };
        if old == tracker_id {
            return Ok(());
        }
        let mut tx = pool.begin().await?;
        sqlx::query("UPDATE tracker_mappings SET tracker_id = ?, tracker_url = NULL, updated_at = ? WHERE cid = ? AND tracker_name = ?")
            .bind(tracker_id)
            .bind(Utc::now().timestamp())
            .bind(cid)
            .bind(tracker_name)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM merged_tracker_ids WHERE tracker_name = ? AND tracker_id = ?")
            .bind(tracker_name)
            .bind(tracker_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT OR REPLACE INTO merged_tracker_ids (tracker_name, tracker_id, cid) VALUES (?, ?, ?)")
            .bind(tracker_name)
            .bind(&old)
            .bind(cid)
            .execute(&mut *tx)
            .await?;
        Self::forget_sources_conn(&mut tx, cid, tracker_name).await?;
        tx.commit().await?;
        Ok(())
    }

    /// What the tracker last had for the entry, when it was for another id.
    async fn forget_sources_conn(conn: &mut SqliteConnection, cid: &str, tracker_name: &str) -> CoreResult<()> {
        sqlx::query(
            "DELETE FROM ListEntrySource WHERE tracker = ? AND entry_id IN (SELECT id FROM ListEntry WHERE cid = ?)",
        )
            .bind(tracker_name)
            .bind(cid)
            .execute(&mut *conn)
            .await?;
        Ok(())
    }

    /// The user says this is the entry's id, so whatever it had before was wrong.
    /// Fails if another entry already holds the ID.
    pub async fn choose_mapping(pool: &SqlitePool, cid: &str, tracker_name: &str, tracker_id: &str) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        let mut tx = pool.begin().await?;
        Self::remove_mapping_conn(&mut tx, cid, tracker_name).await?;
        sqlx::query("DELETE FROM removed_tracker_ids WHERE cid = ? AND tracker_name = ? AND tracker_id = ?")
            .bind(cid)
            .bind(tracker_name)
            .bind(tracker_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM merged_tracker_ids WHERE tracker_name = ? AND tracker_id = ?")
            .bind(tracker_name)
            .bind(tracker_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO tracker_mappings (cid, tracker_name, tracker_id, tracker_url, created_at, updated_at)
             VALUES (?, ?, ?, NULL, ?, ?)",
        )
            .bind(cid)
            .bind(tracker_name)
            .bind(tracker_id)
            .bind(now)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn remove_mapping(pool: &SqlitePool, cid: &str, tracker_name: &str) -> CoreResult<bool> {
        let mut tx = pool.begin().await?;
        let removed = Self::remove_mapping_conn(&mut tx, cid, tracker_name).await?;
        tx.commit().await?;
        Ok(removed)
    }

    /// Removes a wrong id and remembers it, or the next lookup would add it back.
    async fn remove_mapping_conn(conn: &mut SqliteConnection, cid: &str, tracker_name: &str) -> CoreResult<bool> {
        sqlx::query(
            "INSERT OR IGNORE INTO removed_tracker_ids (cid, tracker_name, tracker_id)
             SELECT cid, tracker_name, tracker_id FROM tracker_mappings WHERE cid = ? AND tracker_name = ?",
        )
            .bind(cid)
            .bind(tracker_name)
            .execute(&mut *conn)
            .await?;
        let removed = sqlx::query("DELETE FROM tracker_mappings WHERE cid = ? AND tracker_name = ?")
            .bind(cid)
            .bind(tracker_name)
            .execute(&mut *conn)
            .await?
            .rows_affected();
        Self::forget_sources_conn(conn, cid, tracker_name).await?;
        Ok(removed > 0)
    }

    pub async fn was_removed(pool: &SqlitePool, cid: &str, tracker_name: &str, tracker_id: &str) -> CoreResult<bool> {
        let row: Option<(i64,)> = sqlx::query_as(
            "SELECT 1 FROM removed_tracker_ids WHERE cid = ? AND tracker_name = ? AND tracker_id = ?",
        )
            .bind(cid)
            .bind(tracker_name)
            .bind(tracker_id)
            .fetch_optional(pool)
            .await?;
        Ok(row.is_some())
    }

    pub async fn get_mappings_by_cid(
        pool: &SqlitePool,
        cid: &str,
    ) -> CoreResult<Vec<TrackerMapping>> {
        let rows: Vec<(String, String, String, Option<String>, i64, i64)> =
            sqlx::query_as(
                "SELECT cid, tracker_name, tracker_id, tracker_url,
                         created_at, updated_at
                 FROM tracker_mappings WHERE cid = ?",
            )
                .bind(cid)
                .fetch_all(pool)
                .await?;

        Ok(rows
            .into_iter()
            .map(|(cid, tracker_name, tracker_id, tracker_url,
                      created_at, updated_at)| {
                TrackerMapping {
                    cid,
                    tracker_name,
                    tracker_id,
                    tracker_url,
                    created_at,
                    updated_at,
                }
            })
            .collect())
    }

    pub async fn get_mappings_by_cids(
        pool: &SqlitePool,
        cids: &[&str],
    ) -> CoreResult<HashMap<String, Vec<TrackerMapping>>> {
        let mut map: HashMap<String, Vec<TrackerMapping>> = HashMap::new();
        for chunk in cids.chunks(IN_CHUNK) {
            let sql = format!(
                "SELECT cid, tracker_name, tracker_id, tracker_url, created_at, updated_at \
                 FROM tracker_mappings WHERE cid IN ({})",
                placeholders(chunk.len()),
            );
            let mut q = sqlx::query_as::<_, (String, String, String, Option<String>, i64, i64)>(&sql);
            for cid in chunk {
                q = q.bind(*cid);
            }
            for (cid, tracker_name, tracker_id, tracker_url, created_at, updated_at) in q.fetch_all(pool).await? {
                map.entry(cid.clone()).or_default().push(TrackerMapping {
                    cid, tracker_name, tracker_id, tracker_url, created_at, updated_at,
                });
            }
        }
        Ok(map)
    }

    pub async fn find_cids_by_tracker_ids(
        pool: &SqlitePool,
        tracker_name: &str,
        tracker_ids: &[&str],
    ) -> CoreResult<HashMap<String, String>> {
        let mut map = HashMap::new();
        for chunk in tracker_ids.chunks(IN_CHUNK) {
            // Merged ids first: the entry that has the id itself wins.
            for table in ["merged_tracker_ids", "tracker_mappings"] {
                let sql = format!(
                    "SELECT tracker_id, cid FROM {table} WHERE tracker_name = ? AND tracker_id IN ({})",
                    placeholders(chunk.len()),
                );
                let mut q = sqlx::query_as::<_, (String, String)>(&sql).bind(tracker_name);
                for id in chunk {
                    q = q.bind(*id);
                }
                map.extend(q.fetch_all(pool).await?);
            }
        }
        Ok(map)
    }

    pub async fn find_tracker_id_by_cid(
        pool: &SqlitePool,
        cid: &str,
        tracker_name: &str,
    ) -> CoreResult<Option<String>> {
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT tracker_id FROM tracker_mappings WHERE cid = ? AND tracker_name = ?",
        )
            .bind(cid)
            .bind(tracker_name)
            .fetch_optional(pool)
            .await?;

        Ok(row.map(|(tracker_id,)| tracker_id))
    }

    /// Like `find_cid_by_tracker`, but only matches content of the same kind (anime vs
    /// manga/novel). Some trackers use one ID or slug for both an anime and its manga
    /// (Anime-Planet, Shikimori), which used to link a manga list entry to the anime.
    pub async fn find_cid_by_tracker_of_kind(
        pool: &SqlitePool,
        tracker_name: &str,
        tracker_id: &str,
        content_type: &crate::content::models::ContentType,
    ) -> CoreResult<Option<String>> {
        let is_anime = matches!(content_type, crate::content::models::ContentType::Anime);
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT tm.cid FROM (
                 SELECT cid FROM tracker_mappings WHERE tracker_name = ?1 AND tracker_id = ?2
                 UNION ALL
                 SELECT cid FROM merged_tracker_ids WHERE tracker_name = ?1 AND tracker_id = ?2
             ) tm JOIN content c ON c.cid = tm.cid
             WHERE (c.type = 'anime') = ?3 LIMIT 1",
        )
            .bind(tracker_name)
            .bind(tracker_id)
            .bind(is_anime)
            .fetch_optional(pool)
            .await?;

        Ok(row.map(|(cid,)| cid))
    }

    pub async fn find_cid_by_tracker(
        pool: &SqlitePool,
        tracker_name: &str,
        tracker_id: &str,
    ) -> CoreResult<Option<String>> {
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT cid FROM tracker_mappings WHERE tracker_name = ?1 AND tracker_id = ?2
             UNION ALL
             SELECT cid FROM merged_tracker_ids WHERE tracker_name = ?1 AND tracker_id = ?2
             LIMIT 1",
        )
            .bind(tracker_name)
            .bind(tracker_id)
            .fetch_optional(pool)
            .await?;

        Ok(row.map(|(cid,)| cid))
    }


    pub async fn update_sync_stats(
        pool: &SqlitePool,
        user_id: i32,
        tracker_name: &str,
        total_entries: i64,
    ) -> CoreResult<()> {
        sqlx::query(
            "UPDATE UserIntegration
         SET total_entries  = ?,
             last_synced_at = strftime('%s', 'now'),
             updated_at     = strftime('%s', 'now')
         WHERE user_id = ? AND tracker_name = ?",
        )
            .bind(total_entries)
            .bind(user_id)
            .bind(tracker_name)
            .execute(pool)
            .await?;

        Ok(())
    }

    pub async fn update_tokens(
        pool: &SqlitePool,
        user_id: i32,
        tracker_name: &str,
        access_token: &str,
        refresh_token: Option<&str>,
        expires_at: i64,
    ) -> CoreResult<()> {
        sqlx::query(
            "UPDATE UserIntegration
         SET access_token  = ?,
             refresh_token = ?,
             expires_at    = ?,
             updated_at    = strftime('%s', 'now')
         WHERE user_id = ? AND tracker_name = ?",
        )
            .bind(access_token)
            .bind(refresh_token)
            .bind(expires_at)
            .bind(user_id)
            .bind(tracker_name)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn update_score_format(
        pool: &SqlitePool,
        user_id: i32,
        tracker_name: &str,
        score_format: Option<&str>,
    ) -> CoreResult<()> {
        sqlx::query(
            "UPDATE UserIntegration SET score_format = ?, updated_at = strftime('%s', 'now')
         WHERE user_id = ? AND tracker_name = ?"
        )
            .bind(score_format)
            .bind(user_id)
            .bind(tracker_name)
            .execute(pool)
            .await?;
        Ok(())
    }
}