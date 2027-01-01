use std::collections::HashMap;
use sqlx::SqlitePool;
use serde_json::json;
use tracing::{debug, instrument, warn};

use crate::content::models::{ContentType, EpisodeData, Metadata, Relation, RelationType, Status};
use crate::content::repositories::content::ContentRepository;
use crate::content::repositories::relations::RelationRepository;
use crate::content::services::chinese_title::ChineseTitleService;
use crate::content::services::enrichment::EnrichmentService;
use crate::content::utils::generate_cid;
use crate::tracker::repository::TrackerRepository;
use crate::tracker::provider::TrackerMedia;
use crate::error::CoreResult;

pub struct ImportService;

impl ImportService {
    
    /// tracker_id -> cid for every media; only titles not seen before, on any tracker, get imported.
    pub async fn ensure_imported(
        pool: &SqlitePool,
        tracker_name: &str,
        medias: &[&TrackerMedia],
    ) -> CoreResult<HashMap<String, String>> {
        let ids: Vec<&str> = medias.iter().map(|m| m.tracker_id.as_str()).collect();
        let mut cids = TrackerRepository::find_cids_by_tracker_ids(pool, tracker_name, &ids).await?;

        for media in medias {
            if cids.contains_key(&media.tracker_id) {
                continue;
            }
            let known = EnrichmentService::find_known(pool, media, tracker_name, &media.tracker_id).await
                .unwrap_or_else(|e| {
                    warn!(tracker = %tracker_name, tracker_id = %media.tracker_id, error = ?e, "Failed to look for an existing entry");
                    None
                });
            if let Some(cid) = known {
                cids.insert(media.tracker_id.clone(), cid);
                continue;
            }
            match Self::import_media(pool, tracker_name, media).await {
                Ok(cid) => {
                    let own = EnrichmentService::own_ids(media, tracker_name, &media.tracker_id);
                    EnrichmentService::save_ids(pool, &cid, &own).await;
                    cids.insert(media.tracker_id.clone(), cid);
                }
                Err(e) => warn!(tracker = %tracker_name, tracker_id = %media.tracker_id, error = ?e, "Failed to import media"),
            }
        }

        Ok(cids)
    }

    #[instrument(skip(pool, media))]
    pub async fn import_media(
        pool: &SqlitePool,
        tracker_name: &str,
        media: &TrackerMedia,
    ) -> CoreResult<String> {
        let is_full = media.synopsis.is_some() || !media.characters.is_empty();

        let cid = if let Some(cid) = TrackerRepository::find_cid_by_tracker(pool, tracker_name, &media.tracker_id).await? {
            if is_full {
                let mut meta = Self::to_content_metadata(&cid, tracker_name, media);
                if tracker_name == "anilist" {
                    ChineseTitleService::maybe_inject_chinese_title(pool, &media.tracker_id, &mut meta.title_i18n).await;
                }
                ContentRepository::upsert_metadata(pool, &meta).await?;
            }
            cid
        } else {
            let new_cid = generate_cid();
            debug!(cid = %new_cid, title = %media.title, "Creating new entry (direct import)");

            let mut meta = Self::to_content_metadata(&new_cid, tracker_name, media);
            if tracker_name == "anilist" {
                ChineseTitleService::maybe_inject_chinese_title(pool, &media.tracker_id, &mut meta.title_i18n).await;
            }
            ContentRepository::create_with_type(pool, &media.content_type, media.nsfw, meta).await?;

            TrackerRepository::add_mapping(pool, &new_cid, tracker_name, &media.tracker_id).await?;

            let owner = TrackerRepository::find_cid_by_tracker(
                pool, tracker_name, &media.tracker_id
            ).await?;

            match owner {
                Some(ref existing_cid) if existing_cid != &new_cid => {
                    warn!(
                orphan = %new_cid,
                owner = %existing_cid,
                "Tracker ID already owned by another CID, discarding new entry"
            );
                    if let Err(e) = ContentRepository::delete(pool, &new_cid).await {
                        warn!(error = ?e, orphan = %new_cid, "Failed to clean up orphaned duplicate cid");
                    }
                    existing_cid.clone()
                }
                _ => new_cid,
            }
        };

        Self::sync_relations(pool, &cid, tracker_name, media, false).await;

        Ok(cid)
    }

    /// `prune`: these are the preferred tracker's relations, so they replace all the saved ones.
    pub async fn sync_relations(
        pool: &SqlitePool,
        cid: &str,
        tracker_name: &str,
        media: &TrackerMedia,
        prune: bool,
    ) {
        if media.relations.is_empty() {
            return;
        }
        let Ok(existing) = RelationRepository::get_by_source(pool, cid).await else { return };
        // Two trackers' relations together would show everything twice.
        if !prune && existing.iter().any(|r| r.source_name != tracker_name) {
            return;
        }

        let mut kept: Vec<(&str, &'static str)> = Vec::with_capacity(media.relations.len());
        for rel in &media.relations {
            let rel_type = Self::map_relation_type(&rel.relation_type);
            kept.push((rel.media.tracker_id.as_str(), rel_type.as_str()));

            let target_cid = TrackerRepository::find_cid_by_tracker_of_kind(
                pool, tracker_name, &rel.media.tracker_id, &rel.media.content_type,
            ).await.unwrap_or(None);

            if let Err(e) = RelationRepository::upsert(pool, &Relation {
                id: None,
                source_cid: cid.to_string(),
                target_cid,
                target_tracker_name: tracker_name.to_string(),
                target_tracker_id: rel.media.tracker_id.clone(),
                relation_type: rel_type,
                target_title: rel.media.title.clone(),
                target_cover_image: rel.media.cover_image.clone(),
                target_rating: rel.media.rating,
                source_name: tracker_name.to_string(),
                created_at: chrono::Utc::now().timestamp(),
            }).await {
                warn!(error = ?e, "Failed to save relation");
            }
        }

        if !prune {
            return;
        }
        let stale: Vec<i64> = existing.iter()
            .filter(|r| r.target_tracker_name != tracker_name
                || !kept.contains(&(r.target_tracker_id.as_str(), r.relation_type.as_str())))
            .filter_map(|r| r.id)
            .collect();
        if !stale.is_empty() {
            debug!(cid = %cid, count = stale.len(), "Pruning relations no longer returned by tracker");
            if let Err(e) = RelationRepository::delete_by_ids(pool, &stale).await {
                warn!(error = ?e, "Failed to prune stale relations");
            }
        }
    }

    fn map_relation_type(raw: &str) -> RelationType {
        match raw {
            "SEQUEL"      => RelationType::Sequel,
            "PREQUEL"     => RelationType::Prequel,
            "SIDE_STORY"  => RelationType::SideStory,
            "SPIN_OFF"    => RelationType::Spinoff,
            "ADAPTATION"  => RelationType::Adaptation,
            "PARENT"      => RelationType::Parent,
            "SUMMARY"     => RelationType::Summary,
            "SOURCE"      => RelationType::Source,
            "COMPILATION" => RelationType::Compilation,
            "CONTAINS"    => RelationType::Contains,
            "ALTERNATIVE" => RelationType::Alternative,
            "CHARACTER"   => RelationType::Character,
            "OTHER"       => RelationType::Other,
            other => {
                warn!(relation_type = %other, "Unknown AniList relation type");
                RelationType::Alternative
            }
        }
    }

    pub fn to_content_metadata(cid: &str, tracker_name: &str, media: &TrackerMedia) -> Metadata {
        let now   = chrono::Utc::now().timestamp();
        let count = match media.content_type {
            ContentType::Anime => media.episode_count.unwrap_or(0),
            _                  => media.chapter_count.unwrap_or(0),
        };

        let status = media.status.as_deref().map(|s| match s {
            "FINISHED" | "ended" | "completed"   => Status::Completed,
            "RELEASING" | "ongoing" | "airing"   => Status::Ongoing,
            "NOT_YET_RELEASED" | "planned"       => Status::Planned,
            "CANCELLED" | "canceled"             => Status::Cancelled,
            "HIATUS"                             => Status::Hiatus,
            _                                    => Status::Ongoing,
        });

        Metadata {
            id: None, cid: cid.to_string(), source_name: tracker_name.to_string(),
            source_id: Some(media.tracker_id.clone()), subtype: media.format.clone(),
            title: media.title.clone(), alt_titles: media.alt_titles.clone(),
            title_i18n: media.title_i18n.clone(), synopsis: media.synopsis.clone(),
            cover_image: media.cover_image.clone(), banner_image: media.banner_image.clone(),
            eps_or_chapters: EpisodeData::Count(count), status,
            genres: media.genres.clone(), release_date: media.release_date.clone(),
            end_date: media.end_date.clone(), rating: media.rating,
            trailer_url: media.trailer_url.clone(), characters: media.characters.clone(),
            studio: media.studio.clone(), staff: media.staff.clone(),
            external_ids: json!({}), episode_duration: Option::from(media.episode_duration.clone()), created_at: now, updated_at: now,
        }
    }
}