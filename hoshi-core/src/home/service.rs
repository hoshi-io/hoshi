use std::collections::HashSet;
use std::sync::Arc;

use tracing::{info, warn};

use crate::content::models::ContentType;
use crate::content::services::discover::DiscoverService;
use crate::content::types::{DiscoverItem, DiscoverQuery};
use crate::content::utils::show_adult;
use crate::error::{CoreError, CoreResult};
use crate::home::defaults::default_layout;
use crate::home::repository::HomeRepository;
use crate::home::share::{self, Available, SharedExtension};
use crate::home::types::{HomeLayout, HomeTab, Label, SectionSource, SequelCard, TabPreview};
use crate::state::AppState;

const MAX_TABS: usize = 8;
pub(super) const MAX_SECTIONS: usize = 20;
pub(super) const MAX_LABEL: usize = 64;

pub struct HomeLayoutService;

impl HomeLayoutService {
    pub fn default_layout() -> HomeLayout {
        default_layout()
    }

    /// Caches the default layout's searches in the background, so a fresh install's first home load is instant.
    pub fn warmup(state: Arc<AppState>) {
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;

            let mut seen = HashSet::new();
            let queries: Vec<DiscoverQuery> = default_layout().tabs.into_iter()
                .flat_map(|t| t.sections)
                .filter_map(|s| match s.source {
                    SectionSource::Search { query } => Some(query),
                    SectionSource::Builtin { .. } => None,
                })
                .filter(|q| seen.insert(serde_json::to_string(q).unwrap_or_default()))
                .collect();

            info!(count = queries.len(), "Warming up default home sections");
            for query in &queries {
                DiscoverService::warm(&state, query).await;
            }
        });
    }

    pub async fn get_layout(state: &AppState, user_id: i32) -> CoreResult<HomeLayout> {
        let Some(raw) = HomeRepository::get_layout(&state.pool, user_id).await? else {
            return Self::migrate_legacy(state, user_id).await;
        };
        match serde_json::from_str(&raw) {
            Ok(layout) => Ok(layout),
            Err(e) => {
                warn!(user_id, error = ?e, "Stored home layout is unreadable, using default");
                Ok(default_layout())
            }
        }
    }

    /// Users who picked manga/novel as their home section get that tab first, once.
    async fn migrate_legacy(state: &AppState, user_id: i32) -> CoreResult<HomeLayout> {
        let mut layout = default_layout();
        let legacy = HomeRepository::legacy_default_tab(&state.pool, user_id).await.ok().flatten();

        let Some(pos) = legacy.and_then(|id| layout.tabs.iter().position(|t| t.id == id)) else {
            return Ok(layout);
        };
        if pos == 0 {
            return Ok(layout);
        }

        let tab = layout.tabs.remove(pos);
        layout.tabs.insert(0, tab);
        Self::save_layout(state, user_id, layout).await
    }

    pub async fn save_layout(state: &AppState, user_id: i32, layout: HomeLayout) -> CoreResult<HomeLayout> {
        validate(&layout)?;
        let raw = serde_json::to_string(&layout)
            .map_err(|_| CoreError::Internal("error.content.serialization".into()))?;
        HomeRepository::set_layout(&state.pool, user_id, &raw).await?;
        Ok(layout)
    }

    pub async fn reset_layout(state: &AppState, user_id: i32) -> CoreResult<HomeLayout> {
        HomeRepository::delete_layout(&state.pool, user_id).await?;
        Ok(default_layout())
    }

    /// A text with the tab's sections, for others to add with `preview_tab`.
    pub fn share_tab(state: &AppState, tab: &HomeTab) -> CoreResult<String> {
        share::encode(tab, &|id| installed(state, id))
    }

    /// The tab in a shared text, ready to add to a layout, and what this app can't show of it. Saves nothing.
    pub async fn preview_tab(state: &AppState, user_id: i32, text: &str) -> CoreResult<TabPreview> {
        let adult = show_adult(state, user_id).await;
        share::decode(text, &Available {
            extension: &|id| installed(state, id),
            tracker: &|name| state.tracker_registry.get(name).is_some(),
            adult,
        })
    }

    pub async fn discover(
        state: &Arc<AppState>,
        user_id: i32,
        query: &DiscoverQuery,
        page: u32,
    ) -> CoreResult<Vec<DiscoverItem>> {
        DiscoverService::fetch(state, user_id, query, page, DiscoverService::ttl_for(query)).await
    }

    pub async fn unstarted_sequels(
        state: &AppState,
        user_id: i32,
        content_type: ContentType,
        limit: i64,
    ) -> CoreResult<Vec<SequelCard>> {
        let adult = show_adult(state, user_id).await;
        HomeRepository::unstarted_sequels(&state.pool, user_id, content_type.as_str(), adult, limit.clamp(1, 50)).await
    }
}

fn installed(state: &AppState, id: &str) -> Option<SharedExtension> {
    state.extension_manager.get(id).map(|e| SharedExtension { name: e.name, nsfw: e.nsfw })
}

fn invalid() -> CoreError {
    CoreError::BadRequest("error.home.invalid_layout".into())
}

pub(super) fn label_ok(label: &Label) -> bool {
    match label {
        Label::Key { key } => !key.is_empty() && key.len() <= MAX_LABEL,
        Label::Text { text } => !text.trim().is_empty() && text.chars().count() <= MAX_LABEL,
    }
}

fn validate(layout: &HomeLayout) -> CoreResult<()> {
    if layout.tabs.is_empty() || layout.tabs.len() > MAX_TABS {
        return Err(invalid());
    }

    let mut tab_ids = HashSet::new();
    for tab in &layout.tabs {
        if tab.id.is_empty() || !tab_ids.insert(tab.id.as_str()) || !label_ok(&tab.title) {
            return Err(invalid());
        }
        if tab.sections.len() > MAX_SECTIONS {
            return Err(invalid());
        }

        let mut section_ids = HashSet::new();
        for section in &tab.sections {
            if section.id.is_empty() || !section_ids.insert(section.id.as_str()) || !label_ok(&section.title) {
                return Err(invalid());
            }
        }

        if let Some(hero) = &tab.hero {
            if !section_ids.contains(hero.as_str()) {
                return Err(invalid());
            }
        }
    }
    Ok(())
}
