use std::sync::Arc;
use tracing::{debug, instrument};

use crate::content::models::{ContentUnit, FullContent, Status};
use crate::content::repositories::unit::UnitRepository;
use crate::content::services::lookups::Lookups;
use crate::error::{CoreError, CoreResult};
use crate::state::AppState;
use crate::tracker::repository::TrackerRepository;

const SIMKL_CLIENT_ID: &str = "d8385263a0cd0e60acd779d9db61310f41c8f99e40571af596ef79c7de1d4b2e";
const AIRING_SYNC_INTERVAL_SECS: i64 = 6 * 60 * 60;
const UNITS: &str = "units";

pub struct SimklUnitsService;

impl SimklUnitsService {
    
    #[instrument(skip(state, full), fields(cid = %full.content.cid))]
    /// Fetches the episode list from Simkl when it's missing or due for new episodes.
    pub async fn sync_units_if_needed(state: &Arc<AppState>, full: &FullContent) -> CoreResult<()> {
        let cid = full.content.cid.as_str();
        let simkl_id = match TrackerRepository::find_tracker_id_by_cid(&state.pool, cid, "simkl").await? {
            Some(id) => id,
            None => return Ok(()),
        };

        // Extensions don't say whether a show is airing.
        let status = full.metadata.iter().filter(|m| m.status.is_some()).max_by_key(|m| m.updated_at)
            .and_then(|m| m.status.clone());
        let is_airing = matches!(status, Some(Status::Ongoing));
        if full.content_units.is_empty() {
            if !Lookups::is_due(&state.pool, UNITS, cid).await {
                return Ok(());
            }
            debug!(cid = %cid, simkl_id = %simkl_id, "No units cached, fetching from Simkl");
            let result = Self::fetch_and_persist(state, cid, &simkl_id).await;
            // Simkl has no episodes for some entries; no need to ask every time.
            let again = match &result {
                Err(_) => Lookups::AFTER_ERROR,
                Ok(_) if matches!(status, Some(Status::Completed | Status::Cancelled)) => Lookups::FINISHED,
                Ok(_) => AIRING_SYNC_INTERVAL_SECS,
            };
            Lookups::done(&state.pool, UNITS, cid, again).await;
            return result;
        }
        if !is_airing {
            return Ok(());
        }

        let last_synced = UnitRepository::last_synced_at(&state.pool, cid).await?.unwrap_or(0);
        let now = chrono::Utc::now().timestamp();

        if now - last_synced < AIRING_SYNC_INTERVAL_SECS {
            return Ok(());
        }

        debug!(cid = %cid, simkl_id = %simkl_id, "Airing series due for re-sync");
        Self::fetch_and_persist(state, cid, &simkl_id).await
    }

    #[instrument(skip(state))]
    async fn fetch_and_persist(state: &Arc<AppState>, cid: &str, simkl_id: &str) -> CoreResult<()> {
        let url = format!(
            "https://api.simkl.com/anime/episodes/{}?client_id={}",
            simkl_id, SIMKL_CLIENT_ID
        );

        let response = state
            .http_client
            .get(&url)
            .send()
            .await
            .map_err(|e| CoreError::Network(format!("Simkl request failed: {e}")))?;

        if !response.status().is_success() {
            return Err(CoreError::Network(format!("Simkl returned {}", response.status())));
        }

        let episodes: Vec<serde_json::Value> = response
            .json()
            .await
            .map_err(|e| CoreError::Parse(format!("Simkl response parse error: {e}")))?;

        let now = chrono::Utc::now().timestamp();

        let mut tx = state.pool.begin().await.map_err(CoreError::Database)?;
        let mut upserted = 0usize;

        for ep in &episodes {
            let unit_type   = ep.get("type").and_then(|v| v.as_str()).unwrap_or("episode");
            let unit_number = ep.get("episode").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let title       = ep.get("title").and_then(|v| v.as_str()).map(str::to_owned);
            let description = ep.get("description").and_then(|v| v.as_str()).map(str::to_owned);
            let released_at = ep.get("date").and_then(|v| v.as_str()).map(str::to_owned);
            let thumbnail_url = ep
                .get("img")
                .and_then(|v| v.as_str())
                .map(|img| format!("https://simkl.in/episodes/{}_m.jpg", img));

            let unit = ContentUnit {
                id: None,
                cid: cid.to_owned(),
                unit_number,
                content_type: unit_type.to_owned(),
                title,
                description,
                thumbnail_url,
                released_at,
                duration: None,
                absolute_number: None,
                created_at: now,
            };

            UnitRepository::upsert(&mut *tx, &unit).await?;
            upserted += 1;
        }

        tx.commit().await.map_err(CoreError::Database)?;

        debug!(cid = %cid, count = upserted, "Simkl unit sync complete");
        Ok(())
    }
}