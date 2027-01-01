use std::collections::{HashMap, HashSet};

use chrono::Utc;
use sqlx::{Row, SqliteConnection, SqlitePool};

use crate::content::models::{
    Content, ContentType,
    EpisodeData, FullContent, Metadata,
};
use crate::content::repositories::extension::ExtensionRepository;
use crate::content::repositories::relations::RelationRepository;
use crate::content::repositories::unit::UnitRepository;
use crate::content::repositories::{placeholders, unique, IN_CHUNK};
use crate::content::types::SearchResult;
use crate::content::utils::{best_title_match, normalize_title, year_of, PageTitle, TitleKey, TitleScore};
use crate::downloads::repository::DownloadRepository;
use crate::error::{CoreError, CoreResult};
use crate::tracker::repository::TrackerRepository;

pub struct ContentRepository;

#[derive(Debug, Clone, Copy)]
pub struct FullContentParts {
    pub relations: bool,
    pub units: bool,
}

impl FullContentParts {
    pub const ALL: Self = Self { relations: true, units: true };
    pub const SUMMARY: Self = Self { relations: false, units: false };
}

type ContentRow = (String, String, i32, i64, i64);

fn content_from_row((cid, type_str, nsfw, created_at, updated_at): ContentRow) -> Content {
    Content {
        cid,
        content_type: match type_str.as_str() {
            "manga" => ContentType::Manga,
            "novel" => ContentType::Novel,
            _ => ContentType::Anime,
        },
        nsfw: nsfw == 1,
        created_at,
        updated_at,
    }
}

impl ContentRepository {
    pub async fn create_with_type(
        pool: &SqlitePool,
        content_type: &ContentType,
        nsfw: bool,
        meta: Metadata,
    ) -> CoreResult<String> {
        let now = Utc::now().timestamp();

        sqlx::query(
            r#"
            INSERT INTO content (cid, type, nsfw, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?)
            ON CONFLICT(cid) DO NOTHING
            "#,
        )
            .bind(&meta.cid)
            .bind(content_type.as_str())
            .bind(nsfw)
            .bind(now)
            .bind(now)
            .execute(pool)
            .await?;

        Self::upsert_metadata(pool, &meta).await?;
        Ok(meta.cid)
    }

    pub async fn upsert_metadata(pool: &SqlitePool, meta: &Metadata) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        sqlx::query(
            r#"
            INSERT INTO metadata (
                cid, source_name, source_id, subtype, title, alt_titles, title_i18n, synopsis,
                cover_image, banner_image, eps_or_chapters, status, genres,
                release_date, end_date, rating, trailer_url, characters, studio,
                staff, external_ids, episode_duration, created_at, updated_at
            ) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)
            ON CONFLICT(cid, source_name) DO UPDATE SET
                source_name     = excluded.source_name,
                source_id       = excluded.source_id,
                subtype         = excluded.subtype,
                title           = excluded.title,
                alt_titles      = excluded.alt_titles,
                title_i18n      = CASE
                                    WHEN excluded.title_i18n != '{}' THEN excluded.title_i18n
                                    ELSE metadata.title_i18n
                                  END,
                synopsis        = COALESCE(excluded.synopsis, metadata.synopsis),
                cover_image     = COALESCE(excluded.cover_image, metadata.cover_image),
                banner_image    = COALESCE(excluded.banner_image, metadata.banner_image),
                eps_or_chapters = excluded.eps_or_chapters,
                status          = excluded.status,
                genres          = excluded.genres,
                release_date    = excluded.release_date,
                end_date        = excluded.end_date,
                rating          = COALESCE(excluded.rating, metadata.rating),
                trailer_url     = COALESCE(excluded.trailer_url, metadata.trailer_url),
                characters      = CASE WHEN excluded.characters = '[]' THEN metadata.characters ELSE excluded.characters END,
                studio          = excluded.studio,
                staff           = CASE WHEN excluded.staff = '[]' THEN metadata.staff ELSE excluded.staff END,
                external_ids    = excluded.external_ids,
                episode_duration = COALESCE(excluded.episode_duration, metadata.episode_duration),
                updated_at      = excluded.updated_at
            "#,
        )
            .bind(&meta.cid)
            .bind(&meta.source_name)
            .bind(&meta.source_id)
            .bind(&meta.subtype)
            .bind(&meta.title)
            .bind(serde_json::to_string(&meta.alt_titles)?)
            .bind(serde_json::to_string(&meta.title_i18n)?)
            .bind(&meta.synopsis)
            .bind(&meta.cover_image)
            .bind(&meta.banner_image)
            .bind(serde_json::to_string(&meta.eps_or_chapters)?)
            .bind(meta.status.as_ref().map(|s| serde_json::to_string(s).unwrap()))
            .bind(serde_json::to_string(&meta.genres)?)
            .bind(&meta.release_date)
            .bind(&meta.end_date)
            .bind(meta.rating)
            .bind(&meta.trailer_url)
            .bind(serde_json::to_string(&meta.characters)?)
            .bind(&meta.studio)
            .bind(serde_json::to_string(&meta.staff)?)
            .bind(meta.external_ids.to_string())
            .bind(meta.episode_duration)
            .bind(now)
            .bind(now)
            .execute(pool)
            .await?;

        Ok(())
    }

    pub async fn get_content_by_cid(
        pool: &SqlitePool,
        cid: &str,
    ) -> CoreResult<Option<Content>> {
        let row: Option<ContentRow> = sqlx::query_as(
            "SELECT cid, type, nsfw, created_at, updated_at FROM content WHERE cid = ?",
        )
            .bind(cid)
            .fetch_optional(pool)
            .await?;

        Ok(row.map(content_from_row))
    }

    pub async fn get_contents_by_cids(pool: &SqlitePool, cids: &[&str]) -> CoreResult<HashMap<String, Content>> {
        let mut out = HashMap::with_capacity(cids.len());
        for chunk in cids.chunks(IN_CHUNK) {
            let sql = format!(
                "SELECT cid, type, nsfw, created_at, updated_at FROM content WHERE cid IN ({})",
                placeholders(chunk.len()),
            );
            let mut q = sqlx::query_as::<_, ContentRow>(&sql);
            for cid in chunk {
                q = q.bind(*cid);
            }
            for row in q.fetch_all(pool).await? {
                let content = content_from_row(row);
                out.insert(content.cid.clone(), content);
            }
        }
        Ok(out)
    }

    /// Per cid, AniList first (same order as `get_all_metadata`).
    pub async fn get_all_metadata_by_cids(pool: &SqlitePool, cids: &[&str]) -> CoreResult<HashMap<String, Vec<Metadata>>> {
        let mut out: HashMap<String, Vec<Metadata>> = HashMap::new();
        for chunk in cids.chunks(IN_CHUNK) {
            let sql = format!(
                "SELECT * FROM metadata WHERE cid IN ({}) \
                 ORDER BY cid, CASE source_name WHEN 'anilist' THEN 0 ELSE 1 END",
                placeholders(chunk.len()),
            );
            let mut q = sqlx::query(&sql);
            for cid in chunk {
                q = q.bind(*cid);
            }
            for row in q.fetch_all(pool).await? {
                let meta = Self::map_metadata_row(&row)?;
                out.entry(meta.cid.clone()).or_default().push(meta);
            }
        }
        Ok(out)
    }

    pub async fn get_all_metadata(pool: &SqlitePool, cid: &str) -> CoreResult<Vec<Metadata>> {
        let rows = sqlx::query(
            "SELECT * FROM metadata WHERE cid = ? \
             ORDER BY CASE source_name WHEN 'anilist' THEN 0 ELSE 1 END",
        )
            .bind(cid)
            .fetch_all(pool)
            .await?;

        let mut results = Vec::new();
        for row in rows {
            results.push(Self::map_metadata_row(&row)?);
        }

        Ok(results)
    }

    pub async fn get_by_cid(pool: &SqlitePool, cid: &str) -> CoreResult<Option<Metadata>> {
        let all = Self::get_all_metadata(pool, cid).await?;
        Ok(all.into_iter().next())
    }

    /// The entry an extension's page is about, going by title and year. `None` also when several
    /// entries fit equally well (remakes, seasons under one name): the trackers have to decide.
    /// `min_score` tells how close the title must be, given whether the entry is adult.
    pub async fn find_by_title(
        pool: &SqlitePool,
        page: &PageTitle,
        content_type: &ContentType,
        exclude: Option<&str>,
        min_score: impl Fn(bool) -> f64,
    ) -> CoreResult<Option<String>> {
        let rows: Vec<(String, bool, String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT m.cid, c.nsfw, m.title, m.alt_titles, m.title_i18n, m.release_date \
             FROM metadata m JOIN content c ON c.cid = m.cid WHERE c.type = ?",
        )
            .bind(content_type.as_str())
            .fetch_all(pool)
            .await?;

        let mut best: Option<(TitleScore, String)> = None;
        let mut tied = false;
        for (cid, nsfw, title, alt_titles, title_i18n, release_date) in rows {
            if exclude == Some(cid.as_str()) {
                continue;
            }
            let keys = Self::title_keys(title, &alt_titles, &title_i18n);
            let Some(score) = page.score(&keys, year_of(release_date.as_deref())) else { continue };
            if score.score < min_score(nsfw) {
                continue;
            }
            match &best {
                Some((s, c)) if *c == cid => {
                    if score > *s {
                        best = Some((score, cid));
                        tied = false;
                    }
                }
                Some((s, _)) if score == *s => tied = true,
                Some((s, _)) if score < *s => {}
                _ => {
                    best = Some((score, cid));
                    tied = false;
                }
            }
        }
        Ok(best.filter(|_| !tied).map(|(_, cid)| cid))
    }

    pub(crate) fn title_keys(title: String, alt_titles: &str, title_i18n: &str) -> Vec<TitleKey> {
        let alt: Vec<String> = serde_json::from_str(alt_titles).unwrap_or_default();
        let i18n: HashMap<String, String> = serde_json::from_str(title_i18n).unwrap_or_default();
        std::iter::once(title).chain(alt).chain(i18n.into_values())
            .filter(|t| !t.trim().is_empty())
            .map(|t| TitleKey::new(&t))
            .collect()
    }

    /// Whether someone has it on their list, watched or read it, or downloaded it.
    pub async fn has_user_data(pool: &SqlitePool, cid: &str) -> CoreResult<bool> {
        let (found,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ListEntry WHERE cid = ?1)
                 OR EXISTS (SELECT 1 FROM AnimeProgress WHERE cid = ?1)
                 OR EXISTS (SELECT 1 FROM ChapterProgress WHERE cid = ?1)
                 OR EXISTS (SELECT 1 FROM download_items WHERE cid = ?1)",
        )
            .bind(cid)
            .fetch_one(pool)
            .await?;
        Ok(found)
    }

    /// Forgets what a tracker said about an entry. Its metadata stays if there's no other to show.
    pub async fn delete_source_data(pool: &SqlitePool, cid: &str, tracker: &str) -> CoreResult<()> {
        sqlx::query(
            "DELETE FROM metadata WHERE cid = ?1 AND source_name = ?2
                AND EXISTS (SELECT 1 FROM metadata WHERE cid = ?1 AND source_name <> ?2)",
        )
            .bind(cid)
            .bind(tracker)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM content_relations WHERE source_cid = ? AND source_name = ?")
            .bind(cid)
            .bind(tracker)
            .execute(pool)
            .await?;
        // The episode list always comes from Simkl.
        if tracker == "simkl" {
            sqlx::query("DELETE FROM content_units WHERE cid = ?").bind(cid).execute(pool).await?;
        }
        Ok(())
    }

    /// `cid`, or the entry it was merged into.
    pub async fn current_cid(pool: &SqlitePool, cid: &str) -> CoreResult<String> {
        Ok(Self::redirects(pool, &[cid]).await?.remove(cid).unwrap_or_else(|| cid.to_string()))
    }

    async fn redirects(pool: &SqlitePool, cids: &[&str]) -> CoreResult<HashMap<String, String>> {
        let mut out = HashMap::new();
        for chunk in cids.chunks(IN_CHUNK) {
            let sql = format!("SELECT old_cid, cid FROM content_redirects WHERE old_cid IN ({})", placeholders(chunk.len()));
            let mut q = sqlx::query_as::<_, (String, String)>(&sql);
            for cid in chunk {
                q = q.bind(*cid);
            }
            out.extend(q.fetch_all(pool).await?);
        }
        Ok(out)
    }

    /// Keyed by the cid that was asked for, also when it was merged into another entry.
    pub async fn get_full_contents(
        pool: &SqlitePool,
        cids: &[&str],
        parts: FullContentParts,
    ) -> CoreResult<HashMap<String, FullContent>> {
        let cids = unique(cids.iter().copied());
        if cids.is_empty() {
            return Ok(HashMap::new());
        }

        let (contents, mut metadata, mut mappings, mut ext_sources, mut relations, mut units) = tokio::try_join!(
            Self::get_contents_by_cids(pool, &cids),
            Self::get_all_metadata_by_cids(pool, &cids),
            TrackerRepository::get_mappings_by_cids(pool, &cids),
            ExtensionRepository::get_by_cids(pool, &cids),
            async {
                if parts.relations { RelationRepository::get_by_sources(pool, &cids).await } else { Ok(HashMap::new()) }
            },
            async {
                if parts.units { UnitRepository::get_by_cids(pool, &cids).await } else { Ok(HashMap::new()) }
            },
        )?;

        let gone: Vec<&str> = cids.iter().copied().filter(|c| !contents.contains_key(*c)).collect();
        let merged = if gone.is_empty() { HashMap::new() } else { Self::redirects(pool, &gone).await? };
        let mut out = HashMap::with_capacity(cids.len());
        if !merged.is_empty() {
            let targets: Vec<&str> = merged.values().map(String::as_str).collect();
            let survivors = Box::pin(Self::get_full_contents(pool, &targets, parts)).await?;
            out.extend(merged.iter().filter_map(|(old, cid)| Some((old.clone(), survivors.get(cid)?.clone()))));
        }

        out.extend(contents
            .into_iter()
            .map(|(cid, content)| {
                let full = FullContent {
                    metadata: metadata.remove(&cid).unwrap_or_default(),
                    tracker_mappings: mappings.remove(&cid).unwrap_or_default(),
                    extension_sources: ext_sources.remove(&cid).unwrap_or_default(),
                    relations: relations.remove(&cid).unwrap_or_default(),
                    content_units: units.remove(&cid).unwrap_or_default(),
                    content,
                };
                (cid, full)
            }));
        Ok(out)
    }

    /// Follows merges, so `content.cid` can be another than `cid`.
    pub async fn get_full_content(pool: &SqlitePool, cid: &str) -> CoreResult<Option<FullContent>> {
        let content = match Self::get_content_by_cid(pool, cid).await? {
            Some(c) => c,
            None => match Self::get_content_by_cid(pool, &Self::current_cid(pool, cid).await?).await? {
                Some(c) => c,
                None => return Ok(None),
            },
        };
        let cid = content.cid.as_str();

        let (metadata, tracker_mappings, extension_sources, relations, content_units) = tokio::try_join!(
            Self::get_all_metadata(pool, cid),
            TrackerRepository::get_mappings_by_cid(pool, cid),
            ExtensionRepository::get_by_cid(pool, cid),
            RelationRepository::get_by_source(pool, cid),
            UnitRepository::get_by_cid(pool, cid),
        )?;

        Ok(Some(FullContent {
            content,
            metadata,
            tracker_mappings,
            extension_sources,
            relations,
            content_units,
        }))
    }

    fn map_metadata_row(row: &sqlx::sqlite::SqliteRow) -> CoreResult<Metadata> {
        Ok(Metadata {
            id:              row.try_get("id")?,
            cid:             row.try_get("cid")?,
            source_name:     row.try_get("source_name")?,
            source_id:       row.try_get("source_id")?,
            subtype:         row.try_get("subtype")?,
            title:           row.try_get("title")?,
            alt_titles:      serde_json::from_str(row.try_get::<String, _>("alt_titles")?.as_str()).unwrap_or_default(),
            title_i18n:      serde_json::from_str(row.try_get::<String, _>("title_i18n")?.as_str()).unwrap_or_default(),
            synopsis:        row.try_get("synopsis")?,
            cover_image:     row.try_get("cover_image")?,
            banner_image:    row.try_get("banner_image")?,
            eps_or_chapters: serde_json::from_str(row.try_get::<String, _>("eps_or_chapters")?.as_str())
                .unwrap_or(EpisodeData::Count(0)),
            status:          row.try_get::<Option<String>, _>("status")?
                .and_then(|s| serde_json::from_str(&s).ok()),
            genres:          serde_json::from_str(row.try_get::<String, _>("genres")?.as_str()).unwrap_or_default(),
            release_date:    row.try_get("release_date")?,
            end_date:        row.try_get("end_date")?,
            rating:          row.try_get("rating")?,
            trailer_url:     row.try_get("trailer_url")?,
            characters:      serde_json::from_str(row.try_get::<String, _>("characters")?.as_str()).unwrap_or_default(),
            studio:          row.try_get("studio")?,
            staff:           serde_json::from_str(row.try_get::<String, _>("staff")?.as_str()).unwrap_or_default(),
            external_ids:    serde_json::from_str(row.try_get::<String, _>("external_ids")?.as_str())
                .unwrap_or(serde_json::json!({})),
            episode_duration: row.try_get("episode_duration")?,
            created_at:      row.try_get("created_at")?,
            updated_at:      row.try_get("updated_at")?,
        })
    }

    pub async fn delete(pool: &SqlitePool, cid: &str) -> CoreResult<()> {
        sqlx::query("DELETE FROM content WHERE cid = ?")
            .bind(cid)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Users with both titles on their list: combine the two entries, since the loser's is
    /// deleted along with its content. Runs after the tracker mappings were moved.
    async fn merge_list_entries(
        conn: &mut SqliteConnection,
        survivor_cid: &str,
        loser_cid: &str,
    ) -> CoreResult<()> {
        sqlx::query(
            r#"
        UPDATE ListEntry AS s SET
            status       = CASE WHEN l.progress > s.progress THEN l.status ELSE s.status END,
            progress     = MAX(s.progress, l.progress),
            score        = CASE WHEN COALESCE(s.score, 0) > 0 THEN s.score ELSE COALESCE(l.score, s.score) END,
            start_date   = COALESCE(s.start_date, l.start_date),
            end_date     = COALESCE(s.end_date, l.end_date),
            repeat_count = MAX(s.repeat_count, l.repeat_count),
            notes        = CASE
                               WHEN COALESCE(TRIM(l.notes), '') IN ('', TRIM(COALESCE(s.notes, ''))) THEN s.notes
                               WHEN COALESCE(TRIM(s.notes), '') = '' THEN l.notes
                               ELSE s.notes || char(10) || l.notes
                           END,
            is_private   = MAX(s.is_private, l.is_private),
            updated_at   = CURRENT_TIMESTAMP
        FROM ListEntry AS l
        WHERE s.cid = ? AND l.cid = ? AND l.user_id = s.user_id
        "#,
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .execute(&mut *conn)
            .await?;

        // What a tracker last had only makes sense for the id the survivor is now linked to.
        sqlx::query(
            r#"
        UPDATE OR IGNORE ListEntrySource AS src SET entry_id = s.id
        FROM ListEntry AS l
        JOIN ListEntry AS s ON s.user_id = l.user_id AND s.cid = ?
        JOIN tracker_mappings AS m ON m.cid = s.cid
        WHERE l.cid = ? AND src.entry_id = l.id
          AND m.tracker_name = src.tracker AND m.tracker_id = src.remote_id
        "#,
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .execute(&mut *conn)
            .await?;

        sqlx::query(
            r#"
        UPDATE ListEntryChange AS c SET entry_id = s.id
        FROM ListEntry AS l
        JOIN ListEntry AS s ON s.user_id = l.user_id AND s.cid = ?
        WHERE l.cid = ? AND c.entry_id = l.id
        "#,
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .execute(&mut *conn)
            .await?;

        sqlx::query("UPDATE OR IGNORE TrackerSyncJob SET cid = ? WHERE cid = ? AND status IN ('PENDING', 'FAILED')")
            .bind(survivor_cid)
            .bind(loser_cid)
            .execute(&mut *conn)
            .await?;
        Ok(())
    }

    pub async fn merge(
        pool: &SqlitePool,
        survivor_cid: &str,
        loser_cid: &str,
    ) -> CoreResult<()> {
        let survivor_cid = Self::current_cid(pool, survivor_cid).await?;
        let loser_cid = Self::current_cid(pool, loser_cid).await?;
        let (survivor_cid, loser_cid) = (survivor_cid.as_str(), loser_cid.as_str());
        if survivor_cid == loser_cid {
            return Ok(());
        }

        let survivor = Self::get_content_by_cid(pool, survivor_cid).await?;
        let loser = Self::get_content_by_cid(pool, loser_cid).await?;

        let (survivor, loser) = match (survivor, loser) {
            (Some(s), Some(l)) => (s, l),
            _ => {
                return Err(CoreError::NotFound("error.content.not_found".into()));
            }
        };

        if survivor.content_type != loser.content_type {
            return Err(CoreError::BadRequest(
                "error.content.merge_type_mismatch".into(),
            ));
        }

        let mut tx = pool.begin().await?;

        sqlx::query(
            r#"
        UPDATE metadata SET cid = ?
        WHERE cid = ?
          AND source_name NOT IN (
              SELECT source_name FROM metadata WHERE cid = ?
          )
        "#,
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            r#"
        UPDATE tracker_mappings SET cid = ?
        WHERE cid = ?
          AND tracker_name NOT IN (
              SELECT tracker_name FROM tracker_mappings WHERE cid = ?
          )
        "#,
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;

        // The ids that couldn't move keep leading here.
        sqlx::query(
            "INSERT OR REPLACE INTO merged_tracker_ids (tracker_name, tracker_id, cid)
             SELECT tracker_name, tracker_id, ? FROM tracker_mappings WHERE cid = ?",
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .execute(&mut *tx)
            .await?;
        for table in ["merged_tracker_ids", "removed_tracker_ids", "content_redirects", "torrent_choices"] {
            sqlx::query(&format!("UPDATE OR IGNORE {table} SET cid = ? WHERE cid = ?"))
                .bind(survivor_cid)
                .bind(loser_cid)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("INSERT OR REPLACE INTO content_redirects (old_cid, cid) VALUES (?, ?)")
            .bind(loser_cid)
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "DELETE FROM removed_tracker_ids WHERE cid = ?1 AND (tracker_name, tracker_id) IN (
                 SELECT tracker_name, tracker_id FROM tracker_mappings WHERE cid = ?1
                 UNION ALL SELECT tracker_name, tracker_id FROM merged_tracker_ids WHERE cid = ?1)",
        )
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;

        // The survivor keeps loading from its own page of an extension both had.
        sqlx::query(
            "UPDATE OR IGNORE extension_sources SET
                 secondary = MAX(secondary, EXISTS (SELECT 1 FROM extension_sources s
                     WHERE s.cid = ?1 AND s.extension_name = extension_sources.extension_name AND s.secondary = 0)),
                 cid = ?1
             WHERE cid = ?2",
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            r#"
        UPDATE content_units SET cid = ?
        WHERE cid = ?
          AND (type, unit_number) NOT IN (
              SELECT type, unit_number FROM content_units WHERE cid = ?
          )
        "#,
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            r#"
        UPDATE content_relations SET source_cid = ?
        WHERE source_cid = ?
          AND (target_tracker_name, target_tracker_id, relation_type) NOT IN (
              SELECT target_tracker_name, target_tracker_id, relation_type
              FROM content_relations WHERE source_cid = ?
          )
        "#,
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;

        sqlx::query("UPDATE content_relations SET target_cid = ? WHERE target_cid = ?")
            .bind(survivor_cid)
            .bind(loser_cid)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM content_relations WHERE source_cid = ?1 AND target_cid = ?1")
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;

        Self::merge_list_entries(&mut tx, survivor_cid, loser_cid).await?;

        sqlx::query(
            r#"
    UPDATE ListEntry SET cid = ?
    WHERE cid = ?
      AND user_id NOT IN (
          SELECT user_id FROM ListEntry WHERE cid = ?
      )
    "#,
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            r#"
    UPDATE AnimeProgress SET cid = ?
    WHERE cid = ?
      AND (user_id, episode) NOT IN (
          SELECT user_id, episode FROM AnimeProgress WHERE cid = ?
      )
    "#,
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            r#"
    UPDATE ChapterProgress SET cid = ?
    WHERE cid = ?
      AND (user_id, chapter) NOT IN (
          SELECT user_id, chapter FROM ChapterProgress WHERE cid = ?
      )
    "#,
        )
            .bind(survivor_cid)
            .bind(loser_cid)
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;

        DownloadRepository::merge_conn(&mut tx, survivor_cid, loser_cid).await?;

        // Last: list entries, progress and downloads cascade on delete, so they must move first.
        sqlx::query("DELETE FROM content WHERE cid = ?")
            .bind(loser_cid)
            .execute(&mut *tx)
            .await?;

        sqlx::query("UPDATE content SET updated_at = ? WHERE cid = ?")
            .bind(Utc::now().timestamp())
            .bind(survivor_cid)
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;

        Ok(())
    }

    pub async fn search_local(
        pool: &SqlitePool,
        query: &str,
        content_type: &ContentType,
    ) -> CoreResult<Vec<SearchResult>> {
        type Row = (String, String, Option<String>, String, String);

        let rows: Vec<Row> = sqlx::query_as(
            r#"
            SELECT m.cid, m.title, m.cover_image, m.alt_titles, m.title_i18n
            FROM metadata m
            JOIN content c ON c.cid = m.cid
            WHERE c.type = ?
            ORDER BY CASE m.source_name WHEN 'anilist' THEN 0 ELSE 1 END
            "#,
        )
            .bind(content_type.as_str())
            .fetch_all(pool)
            .await?;

        let normalized_query = normalize_title(query);
        let mut scored: Vec<(f64, SearchResult)> = Vec::new();

        for (cid, title, cover_image, alt_titles_json, title_i18n_json) in rows {
            let mut candidate_titles: Vec<String> = vec![title.clone()];

            if let Ok(alts) = serde_json::from_str::<Vec<String>>(&alt_titles_json) {
                candidate_titles.extend(alts);
            }
            if let Ok(i18n) = serde_json::from_str::<std::collections::HashMap<String, String>>(&title_i18n_json) {
                candidate_titles.extend(i18n.into_values());
            }

            let (best, best_title_match_str) = best_title_match(
                &normalized_query,
                candidate_titles.iter().map(String::as_str),
            );
            let best_title = best_title_match_str.map(str::to_string).unwrap_or(title.clone());

            const MIN_SCORE: f64 = 0.3;
            if best >= MIN_SCORE || title.to_lowercase().contains(&query.to_lowercase()) {
                scored.push((best, SearchResult {
                    cid,
                    title: best_title,
                    cover_image,
                }));
            }
        }

        // One row per source: keep each entry's best.
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut seen = HashSet::new();
        Ok(scored.into_iter().map(|(_, r)| r).filter(|r| seen.insert(r.cid.clone())).take(25).collect())
    }
}