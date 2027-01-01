use sqlx::{SqliteConnection, SqlitePool};
use crate::content::models::ContentType;
use crate::error::CoreResult;
use crate::progress::types::{
    AnimeProgress, ChapterProgress,
    UpdateAnimeProgressBody, UpdateChapterProgressBody,
};

pub struct ProgressRepository;

impl ProgressRepository {
    pub async fn upsert_anime(
        pool: &SqlitePool,
        user_id: i32,
        body: &UpdateAnimeProgressBody,
    ) -> CoreResult<()> {
        // Watching a finished episode again doesn't make it unfinished.
        sqlx::query(
            r#"
            INSERT INTO AnimeProgress
                (user_id, cid, episode, timestamp_seconds, episode_duration_seconds, completed, extension, last_accessed)
            VALUES
                (?, ?, ?, ?, ?, ?, ?, unixepoch())
            ON CONFLICT(user_id, cid, episode) DO UPDATE SET
                timestamp_seconds        = excluded.timestamp_seconds,
                episode_duration_seconds = excluded.episode_duration_seconds,
                completed                = MAX(completed, excluded.completed),
                extension                = COALESCE(excluded.extension, extension),
                last_accessed            = unixepoch()
            "#,
        )
            .bind(user_id)
            .bind(&body.cid)
            .bind(body.episode)
            .bind(body.timestamp_seconds)
            .bind(body.episode_duration_seconds)
            .bind(body.completed.unwrap_or(false))
            .bind(&body.extension)
            .execute(pool)
            .await?;

        Ok(())
    }

    pub async fn upsert_chapter(
        pool: &SqlitePool,
        user_id: i32,
        body: &UpdateChapterProgressBody,
    ) -> CoreResult<()> {
        // Looking back at a finished chapter doesn't touch last_accessed, so Continue stays where it was.
        sqlx::query(
            r#"
            INSERT INTO ChapterProgress
                (user_id, cid, chapter, completed, position, extension, last_accessed)
            VALUES
                (?1, ?2, ?3, COALESCE(?4, 0), ?5, ?6, unixepoch())
            ON CONFLICT(user_id, cid, chapter) DO UPDATE SET
                completed     = COALESCE(?4, completed),
                position      = COALESCE(excluded.position, position),
                extension     = COALESCE(excluded.extension, extension),
                last_accessed = CASE WHEN completed AND ?4 IS NULL THEN last_accessed ELSE unixepoch() END
            "#,
        )
            .bind(user_id)
            .bind(&body.cid)
            .bind(body.chapter)
            .bind(body.completed)
            .bind(body.position)
            .bind(&body.extension)
            .execute(pool)
            .await?;

        Ok(())
    }

    /// The last episode watched of each title, most recent first.
    pub async fn latest_anime_per_cid(pool: &SqlitePool, user_id: i32) -> CoreResult<Vec<AnimeProgress>> {
        let rows = sqlx::query_as(
            r#"
            SELECT * FROM (
                SELECT *, ROW_NUMBER() OVER (PARTITION BY cid ORDER BY last_accessed DESC, episode DESC) AS nth
                FROM AnimeProgress
                WHERE user_id = ?
            )
            WHERE nth = 1
            ORDER BY last_accessed DESC
            "#,
        )
            .bind(user_id)
            .fetch_all(pool)
            .await?;

        Ok(rows)
    }

    /// The last chapter read of each title of that type, most recent first.
    pub async fn latest_chapter_per_cid(
        pool: &SqlitePool,
        user_id: i32,
        content_type: &ContentType,
    ) -> CoreResult<Vec<ChapterProgress>> {
        let rows = sqlx::query_as(
            r#"
            SELECT id, user_id, cid, CAST(chapter AS REAL) AS chapter, completed, position, extension, last_accessed
            FROM (
                SELECT p.*, ROW_NUMBER() OVER (PARTITION BY p.cid ORDER BY p.last_accessed DESC, p.chapter DESC) AS nth
                FROM ChapterProgress p
                JOIN content c ON c.cid = p.cid
                WHERE p.user_id = ? AND c.type = ?
            )
            WHERE nth = 1
            ORDER BY last_accessed DESC
            "#,
        )
            .bind(user_id)
            .bind(content_type.as_str())
            .fetch_all(pool)
            .await?;

        Ok(rows)
    }

    pub async fn get_progress_for_cid(
        pool: &SqlitePool,
        user_id: i32,
        cid: &str,
    ) -> CoreResult<(Vec<AnimeProgress>, Vec<ChapterProgress>)> {
        let anime = sqlx::query_as(
            "SELECT * FROM AnimeProgress WHERE user_id = ? AND cid = ? ORDER BY episode ASC",
        )
            .bind(user_id)
            .bind(cid)
            .fetch_all(pool)
            .await?;

        let chapters = sqlx::query_as(
            "SELECT id, user_id, cid, CAST(chapter AS REAL) AS chapter, completed, position, extension, last_accessed
               FROM ChapterProgress WHERE user_id = ? AND cid = ? ORDER BY chapter ASC",
        )
            .bind(user_id)
            .bind(cid)
            .fetch_all(pool)
            .await?;

        Ok((anime, chapters))
    }

    pub async fn last_extension_for_cid(
        pool: &SqlitePool,
        user_id: i32,
        cid: &str,
    ) -> CoreResult<Option<String>> {
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT extension FROM (
                 SELECT extension, last_accessed FROM AnimeProgress
                  WHERE user_id = ? AND cid = ? AND extension IS NOT NULL
                 UNION ALL
                 SELECT extension, last_accessed FROM ChapterProgress
                  WHERE user_id = ? AND cid = ? AND extension IS NOT NULL
             ) ORDER BY last_accessed DESC LIMIT 1",
        )
            .bind(user_id)
            .bind(cid)
            .bind(user_id)
            .bind(cid)
            .fetch_optional(pool)
            .await?;

        Ok(row.map(|(e,)| e))
    }

    /// Part of merging two titles. An episode or chapter both have stays where it was last left,
    /// and finished if it was in either.
    pub async fn merge_conn(conn: &mut SqliteConnection, survivor_cid: &str, loser_cid: &str) -> CoreResult<()> {
        for (table, unit, position) in [
            ("AnimeProgress", "episode", &["timestamp_seconds", "episode_duration_seconds"][..]),
            ("ChapterProgress", "chapter", &["position"][..]),
        ] {
            let position: String = position.iter()
                .map(|c| format!("{c} = CASE WHEN l.last_accessed > s.last_accessed THEN l.{c} ELSE s.{c} END, "))
                .collect();
            sqlx::query(&format!(
                "UPDATE {table} AS s SET {position}
                     completed = MAX(s.completed, l.completed),
                     extension = CASE WHEN l.last_accessed > s.last_accessed THEN COALESCE(l.extension, s.extension)
                                      ELSE COALESCE(s.extension, l.extension) END,
                     last_accessed = MAX(s.last_accessed, l.last_accessed)
                 FROM {table} AS l
                 WHERE s.cid = ? AND l.cid = ? AND l.user_id = s.user_id AND l.{unit} = s.{unit}"
            ))
                .bind(survivor_cid)
                .bind(loser_cid)
                .execute(&mut *conn)
                .await?;
            // The ones only the loser had. The rest go away with its content.
            sqlx::query(&format!("UPDATE OR IGNORE {table} SET cid = ? WHERE cid = ?"))
                .bind(survivor_cid)
                .bind(loser_cid)
                .execute(&mut *conn)
                .await?;
        }
        Ok(())
    }
}
