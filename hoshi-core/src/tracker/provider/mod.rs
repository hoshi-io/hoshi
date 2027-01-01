pub mod anilist;
pub mod mal;
pub mod kitsu;
pub mod simkl;
pub mod mangabaka;
pub mod shikimori;
pub mod mangaupdates;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use reqwest::Client;
use crate::content::models::{Character, ContentType, EpisodeData, Metadata, StaffMember, Status};
use crate::error::{CoreError, CoreResult};
use crate::schedule::types::AiringEpisode;

/// Maps a non-success HTTP status from a tracker API to the matching error
/// variant. The sync queue classifies jobs by variant (auth / rate limit /
/// offline / down / failed), so HTTP errors must never be reported as `Network`.
pub(crate) fn http_status_error(provider: &str, status: reqwest::StatusCode, body: &str) -> CoreError {
    let body: String = body.chars().take(300).collect();
    tracing::warn!(provider, status = status.as_u16(), body = %body, "tracker API returned an error status");
    match status.as_u16() {
        401 => CoreError::AuthError("error.tracker.invalid_credentials".into()),
        403 => CoreError::AuthError("error.tracker.insufficient_scope".into()),
        404 => CoreError::NotFound("error.tracker.not_found".into()),
        429 => CoreError::RateLimited("error.tracker.rate_limited".into()),
        500..=599 => CoreError::Unavailable("error.tracker.http_error".into()),
        _ => CoreError::Internal("error.tracker.http_error".into()),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackerMedia {
    pub tracker_id: String,
    pub tracker_url: Option<String>,
    pub cross_ids: HashMap<String, String>,
    pub content_type: ContentType,
    pub title: String,
    pub alt_titles: Vec<String>,
    #[serde(default)]
    pub title_i18n: HashMap<String, String>,
    pub synopsis: Option<String>,
    pub cover_image: Option<String>,
    pub banner_image: Option<String>,
    pub episode_count: Option<i32>,
    pub chapter_count: Option<i32>,
    pub status: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub nsfw: bool,
    pub release_date: Option<String>,
    pub end_date: Option<String>,
    pub rating: Option<f32>,
    pub trailer_url: Option<String>,
    pub format: Option<String>,
    pub studio: Option<String>,
    pub characters: Vec<Character>,
    pub staff: Vec<StaffMember>,
    pub relations: Vec<TrackerRelation>,
    pub episode_duration: Option<i32>,
}

impl Default for TrackerMedia {
    fn default() -> Self {
        Self {
            tracker_id: String::new(),
            tracker_url: None,
            cross_ids: HashMap::new(),
            content_type: ContentType::Anime,
            title: String::new(),
            alt_titles: Vec::new(),
            title_i18n: HashMap::new(),
            synopsis: None,
            cover_image: None,
            banner_image: None,
            episode_count: None,
            chapter_count: None,
            status: None,
            genres: Vec::new(),
            tags: Vec::new(),
            nsfw: false,
            release_date: None,
            end_date: None,
            rating: None,
            trailer_url: None,
            format: None,
            studio: None,
            characters: Vec::new(),
            staff: Vec::new(),
            relations: Vec::new(),
            episode_duration: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerRelation {
    pub relation_type: String,
    pub media: TrackerMedia,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserListEntry {
    pub tracker_media_id: String,
    pub title: String,
    pub poster: Option<String>,
    pub content_type: ContentType,
    pub format: Option<String>,
    pub status: Option<String>,
    pub progress: i32,
    pub score: Option<f64>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub repeat_count: i32,
    pub notes: Option<String>,
    pub is_private: bool,
    pub total_episodes: Option<i32>,
    pub total_chapters: Option<i32>,
    pub media: Option<TrackerMedia>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenData {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub token_type: String,
    pub expires_at: String,
    pub tracker_user_id: String,
    pub display_name:    Option<String>,
    pub avatar_url:      Option<String>,
    pub profile_url:     Option<String>,
    pub score_format: Option<String>
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateEntryParams {
    pub media_id: String,
    pub status: Option<String>,
    pub progress: Option<i32>,
    /// What the tracker had at the last sync, for the ones that can't just be given a lower number.
    pub previous_progress: Option<i32>,
    pub score: Option<f64>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub repeat_count: Option<i32>,
    pub notes: Option<String>,
    pub is_private: Option<bool>,
    pub score_format: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagInfo {
    pub name: String,
    pub category: Option<String>,
    pub description: Option<String>,
    pub is_adult: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackerAuthConfig {
    pub oauth_flow: String,
    pub auth_url: String,
    pub token_url: Option<String>,
    pub client_id: Option<String>,
    pub scopes: Vec<String>,
}

/// List fields a tracker both takes on push and gives back on pull. For the others an empty
/// remote value says nothing, so it must not clear the local one.
#[derive(Debug, Clone, Copy)]
pub struct ListFields {
    pub dates: bool,
    pub repeat_count: bool,
    pub notes: bool,
    /// Entries can be hidden from other people.
    pub private: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct RateLimit {
    pub min_interval: std::time::Duration,
}

impl Default for RateLimit {
    fn default() -> Self {
        // ~85 req/min; safe under AniList's 90/min and conservative for the rest.
        Self { min_interval: std::time::Duration::from_millis(700) }
    }
}

#[async_trait]
pub trait TrackerProvider: Send + Sync {
    fn name(&self) -> &'static str;

    fn rate_limit(&self) -> RateLimit {
        RateLimit::default()
    }

    fn display_name(&self) -> &'static str;
    fn icon_url(&self) -> &'static str;
    fn supported_types(&self) -> Vec<ContentType>;
    fn auth_config(&self) -> TrackerAuthConfig;

    async fn validate_and_store_token(
        &self,
        access_token: &str,
        token_type: &str,
    ) -> CoreResult<TokenData>;

    /// Username/password login for trackers whose login isn't an OAuth2 password grant.
    /// Returns the access token; `None` means "use the standard grant against `token_url`".
    async fn password_login(&self, _username: &str, _password: &str) -> CoreResult<Option<String>> {
        Ok(None)
    }

    async fn search(
        &self,
        query: Option<&str>,
        content_type: ContentType,
        limit: usize,
        page: usize,
        sort: Option<&str>,
        genre: Option<&str>,
        format: Option<&str>,
        nsfw: Option<bool>,
        status: Option<&str>,
        tags: Option<&[String]>,
    ) -> CoreResult<Vec<TrackerMedia>>;

    fn supports_tags(&self) -> bool {
        false
    }

    async fn list_tags(&self) -> CoreResult<Vec<TagInfo>> {
        Ok(vec![])
    }

    async fn get_by_id(&self, tracker_id: &str) -> CoreResult<Option<TrackerMedia>>;

    async fn get_user_list(
        &self,
        access_token: &str,
        tracker_user_id: &str,
        score_format: Option<&str>,
    ) -> CoreResult<Vec<UserListEntry>>;

    async fn update_entry(
        &self,
        access_token: &str,
        params: UpdateEntryParams,
    ) -> CoreResult<()>;

    async fn delete_entry(
        &self,
        access_token: &str,
        media_id: &str,
    ) -> CoreResult<bool>;

    fn map_status(&self, status: &str) -> Option<Status>;

    fn list_fields(&self) -> ListFields {
        ListFields { dates: true, repeat_count: true, notes: true, private: true }
    }

    /// The app status this tracker reads back after being sent `status`. Not all of them have
    /// "repeating"; without this the next pull would look like a change made there.
    fn stored_status<'a>(&self, status: &'a str) -> &'a str {
        status
    }

    /// A local score as this tracker will store it (many round), so the snapshot saved
    /// after a push matches what the next pull reads back.
    fn stored_score(&self, score: f64, _score_format: Option<&str>) -> f64 {
        score
    }

    fn to_core_metadata(&self, cid: &str, media: &TrackerMedia) -> Metadata {
        core_metadata(self, cid, media)
    }

    async fn fetch_airing_schedule(
        &self,
        _from_ts: i64,
        _to_ts: i64,
    ) -> CoreResult<Vec<AiringEpisode>> {
        Err(CoreError::NotFound("Airing schedule not supported".into()))
    }

    async fn refresh_score_format(&self, _access_token: &str) -> CoreResult<Option<String>> {
        Ok(None)
    }

    fn token_request_extras(&self) -> Vec<(&'static str, String)> {
        Vec::new()
    }
    fn user_agent(&self) -> Option<&'static str> {
        None
    }
}

pub(crate) fn core_metadata<P: TrackerProvider + ?Sized>(provider: &P, cid: &str, media: &TrackerMedia) -> Metadata {
    let now = chrono::Utc::now().timestamp();
    let count = match media.content_type {
        ContentType::Anime => media.episode_count,
        _ => media.chapter_count,
    };

    Metadata {
        id: None,
        cid: cid.to_string(),
        source_name: provider.name().to_string(),
        source_id: Some(media.tracker_id.clone()),
        subtype: media.format.clone(),
        title: media.title.clone(),
        alt_titles: media.alt_titles.clone(),
        title_i18n: media.title_i18n.clone(),
        synopsis: media.synopsis.clone(),
        cover_image: media.cover_image.clone(),
        banner_image: media.banner_image.clone(),
        eps_or_chapters: EpisodeData::Count(count.unwrap_or(0)),
        status: media.status.as_deref().and_then(|s| provider.map_status(s)),
        genres: media.genres.clone(),
        release_date: media.release_date.clone(),
        end_date: media.end_date.clone(),
        rating: media.rating,
        trailer_url: media.trailer_url.clone(),
        characters: media.characters.clone(),
        studio: media.studio.clone(),
        staff: media.staff.clone(),
        external_ids: serde_json::json!(media.cross_ids),
        episode_duration: media.episode_duration,
        created_at: now,
        updated_at: now,
    }
}

pub struct TrackerRegistry {
    providers: HashMap<String, Arc<dyn TrackerProvider>>,
}

impl TrackerRegistry {
    pub fn new() -> Self {
        Self { providers: HashMap::new() }
    }

    pub fn register(&mut self, provider: Arc<dyn TrackerProvider>) {
        self.providers.insert(provider.name().to_string(), provider);
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn TrackerProvider>> {
        self.providers.get(name).cloned()
    }

    pub fn all(&self) -> Vec<Arc<dyn TrackerProvider>> {
        self.providers.values().cloned().collect()
    }

    pub fn names(&self) -> Vec<String> {
        self.providers.keys().cloned().collect()
    }
}

pub fn build_registry(client: Client) -> TrackerRegistry {
    let mut registry = TrackerRegistry::new();

    registry.register(Arc::new(anilist::AniListProvider::new(client.clone())));
    registry.register(Arc::new(kitsu::KitsuProvider::new(client.clone())));
    registry.register(Arc::new(mal::MalProvider::new(client.clone())));
    registry.register(Arc::new(simkl::SimklProvider::new(client.clone())));
    registry.register(Arc::new(mangabaka::MangaBakaProvider::new(client.clone())));
    registry.register(Arc::new(shikimori::ShikimoriProvider::new(client.clone())));
    registry.register(Arc::new(mangaupdates::MangaUpdatesProvider::new(client.clone())));
    registry
}