use std::collections::HashMap;

use chrono::Utc;
use sqlx::SqlitePool;

use crate::content::models::ExtensionSource;
use crate::content::repositories::{placeholders, IN_CHUNK};
use crate::error::CoreResult;

type ExtensionSourceRow = (i64, String, String, String, i32, Option<String>, Option<String>, i64, i64);
pub struct ExtensionRepository;

impl ExtensionRepository {
    /// Links a page that was matched automatically. If the title already loads from another page
    /// of this extension it keeps doing so, and this one is only remembered as the same title.
    pub async fn add_source(pool: &SqlitePool, source: &ExtensionSource) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        sqlx::query(
            r#"
            INSERT INTO extension_sources
                (cid, extension_name, extension_id, nsfw, language, url, secondary, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6,
                    EXISTS (SELECT 1 FROM extension_sources WHERE cid = ?1 AND extension_name = ?2 AND secondary = 0),
                    ?7, ?7)
            ON CONFLICT(cid, extension_name, extension_id) DO UPDATE SET
                nsfw       = excluded.nsfw,
                language   = COALESCE(excluded.language, extension_sources.language),
                url        = COALESCE(excluded.url, extension_sources.url),
                updated_at = excluded.updated_at
            "#,
        )
            .bind(&source.cid)
            .bind(&source.extension_name)
            .bind(&source.extension_id)
            .bind(source.nsfw)
            .bind(&source.language)
            .bind(&source.url)
            .bind(now)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Makes this the page the title loads from, in place of the current one.
    pub async fn set_source(pool: &SqlitePool, source: &ExtensionSource) -> CoreResult<i64> {
        let now = Utc::now().timestamp();
        let mut tx = pool.begin().await?;
        sqlx::query(
            "DELETE FROM extension_sources WHERE cid = ? AND extension_name = ? AND (secondary = 0 OR extension_id = ?)",
        )
            .bind(&source.cid)
            .bind(&source.extension_name)
            .bind(&source.extension_id)
            .execute(&mut *tx)
            .await?;
        let id = sqlx::query(
            "INSERT INTO extension_sources
                (cid, extension_name, extension_id, nsfw, language, url, secondary, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, 0, ?, ?)",
        )
            .bind(&source.cid)
            .bind(&source.extension_name)
            .bind(&source.extension_id)
            .bind(source.nsfw)
            .bind(&source.language)
            .bind(&source.url)
            .bind(now)
            .bind(now)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
        tx.commit().await?;
        Ok(id)
    }

    pub async fn set_url(pool: &SqlitePool, ext_name: &str, ext_id: &str, url: &str) -> CoreResult<()> {
        sqlx::query("UPDATE extension_sources SET url = ? WHERE extension_name = ? AND extension_id = ?")
            .bind(url)
            .bind(ext_name)
            .bind(ext_id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Several titles can share a page; it opens the one that was linked first.
    pub async fn find_cid_by_extension(
        pool: &SqlitePool,
        extension_name: &str,
        extension_id: &str,
    ) -> CoreResult<Option<String>> {
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT cid FROM extension_sources WHERE extension_name = ? AND extension_id = ? ORDER BY id LIMIT 1",
        )
            .bind(extension_name)
            .bind(extension_id)
            .fetch_optional(pool)
            .await?;

        Ok(row.map(|(cid,)| cid))
    }

    pub async fn find_cids_by_extension_ids(
        pool: &SqlitePool,
        extension_name: &str,
        extension_ids: &[&str],
    ) -> CoreResult<HashMap<String, String>> {
        let mut map = HashMap::new();
        for chunk in extension_ids.chunks(IN_CHUNK) {
            let sql = format!(
                "SELECT extension_id, cid FROM extension_sources \
                 WHERE extension_name = ? AND extension_id IN ({}) ORDER BY id DESC",
                placeholders(chunk.len()),
            );
            let mut q = sqlx::query_as::<_, (String, String)>(&sql).bind(extension_name);
            for id in chunk {
                q = q.bind(*id);
            }
            map.extend(q.fetch_all(pool).await?);
        }
        Ok(map)
    }

    pub async fn get_by_cid(pool: &SqlitePool, cid: &str) -> CoreResult<Vec<ExtensionSource>> {
        Ok(Self::get_by_cids(pool, &[cid]).await?.remove(cid).unwrap_or_default())
    }

    pub async fn get_by_cids(pool: &SqlitePool, cids: &[&str]) -> CoreResult<HashMap<String, Vec<ExtensionSource>>> {
        let mut out: HashMap<String, Vec<ExtensionSource>> = HashMap::new();
        for chunk in cids.chunks(IN_CHUNK) {
            let sql = format!(
                "SELECT id, cid, extension_name, extension_id, nsfw, language, url, created_at, updated_at \
                 FROM extension_sources WHERE secondary = 0 AND cid IN ({}) ORDER BY id",
                placeholders(chunk.len()),
            );
            let mut q = sqlx::query_as::<_, ExtensionSourceRow>(&sql);
            for cid in chunk {
                q = q.bind(*cid);
            }
            for (id, cid, extension_name, extension_id, nsfw, language, url, created_at, updated_at) in q.fetch_all(pool).await? {
                out.entry(cid.clone()).or_default().push(ExtensionSource {
                    id: Some(id),
                    cid,
                    extension_name,
                    extension_id,
                    nsfw: nsfw == 1,
                    language,
                    url,
                    created_at,
                    updated_at,
                });
            }
        }
        Ok(out)
    }

    pub async fn get_extension_id_and_type(
        pool: &SqlitePool,
        cid: &str,
        ext_name: &str,
    ) -> CoreResult<Option<(String, String)>> {
        let row: Option<(String, String)> = sqlx::query_as(
            r#"
            SELECT c.type, es.extension_id
            FROM content c
            JOIN extension_sources es ON c.cid = es.cid
            WHERE c.cid = ? AND es.extension_name = ? AND es.secondary = 0
            "#,
        )
            .bind(cid)
            .bind(ext_name)
            .fetch_optional(pool)
            .await?;

        Ok(row)
    }

    pub async fn has_metadata(
        pool: &SqlitePool,
        cid: &str,
        source_name: &str,
    ) -> CoreResult<bool> {
        let row: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM metadata WHERE cid = ? AND source_name = ?",
        )
            .bind(cid)
            .bind(source_name)
            .fetch_one(pool)
            .await?;

        Ok(row.0 > 0)
    }

    pub async fn delete_source(pool: &SqlitePool, cid: &str, ext_name: &str) -> CoreResult<u64> {
        let mut tx = pool.begin().await?;
        let rows = sqlx::query("DELETE FROM extension_sources WHERE cid = ? AND extension_name = ?")
            .bind(cid)
            .bind(ext_name)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        sqlx::query("DELETE FROM metadata WHERE cid = ? AND source_name = ?")
            .bind(cid)
            .bind(ext_name)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(rows)
    }
}
