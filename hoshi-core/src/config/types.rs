use serde::{Deserialize, Serialize};
use crate::content::models::ContentType;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UserConfig {
    #[serde(default)]
    pub general: GeneralConfig,
    #[serde(default)]
    pub ui: UiConfig,
    #[serde(default)]
    pub content: ContentConfig,
    #[serde(default)]
    pub extensions: ExtensionsConfig,
    #[serde(default)]
    pub player: PlayerConfig,
    #[serde(default)]
    pub subtitles: SubtitleConfig,
    #[serde(default)]
    pub manga: MangaConfig,
    #[serde(default)]
    pub novel: NovelConfig,
    #[serde(default)]
    pub discord: DiscordConfig,
    #[serde(default)]
    pub list: ListConfig,
    #[serde(default)]
    pub torrent: TorrentConfig,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default)]
    pub views: ViewsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewsConfig {
    pub schedule_view: ScheduleView,
    pub schedule_days_ahead: u8,
    pub time_format: TimeFormat,
    /// 1 = Monday, 0 = Sunday.
    pub week_start: u8,
    pub list_density: ListDensity,
    pub list_badges: ListBadges,
}

impl Default for ViewsConfig {
    fn default() -> Self {
        Self {
            schedule_view: ScheduleView::default(),
            schedule_days_ahead: 7,
            time_format: TimeFormat::default(),
            week_start: 1,
            list_density: ListDensity::default(),
            list_badges: ListBadges::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ScheduleView {
    #[default]
    List,
    Calendar,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub enum TimeFormat {
    #[default]
    #[serde(rename = "24h")]
    H24,
    #[serde(rename = "12h")]
    H12,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ListDensity {
    #[default]
    Comfortable,
    Compact,
    Rows,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListBadges {
    pub status: bool,
    pub progress: bool,
    pub score: bool,
}

impl Default for ListBadges {
    fn default() -> Self {
        Self { status: true, progress: true, score: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralConfig {
    pub show_adult_content: bool,
    pub blur_adult_content: bool,
    pub need_setup: bool,
    pub content_types: Vec<ContentType>,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            show_adult_content: false,
            blur_adult_content: true,
            need_setup: true,
            content_types: vec![ContentType::Anime, ContentType::Manga, ContentType::Novel],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiConfig {
    pub sidebar_collapsed: bool,
    pub disable_card_trailers: bool,
    pub title_language: TitleLanguage,
    pub disable_hero_trailers: bool,
    pub start_page: StartPage,
    pub card_previews: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum StartPage {
    #[default]
    Home,
    List,
    Schedule,
    Search,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TitleLanguage {
    Native,
    #[default]
    Romaji,
    English,
    Chinese,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            sidebar_collapsed: false,
            disable_card_trailers: false,
            title_language: TitleLanguage::default(),
            disable_hero_trailers: false,
            start_page: StartPage::default(),
            card_previews: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentConfig {
    pub preferred_metadata_provider: String,
    pub auto_update_progress: bool,
    pub score_format: ScoreFormat,
}

impl Default for ContentConfig {
    fn default() -> Self {
        Self {
            preferred_metadata_provider: "anilist".into(),
            auto_update_progress: true,
            score_format: ScoreFormat::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ScoreFormat {
    Point10,        // 0–10 (default, matches internal)
    Point100,       // 0–100
    Point10Decimal, // 0.0–10.0 (1 decimal)
    Point5Stars,    // ★★★★☆
}

impl Default for ScoreFormat {
    fn default() -> Self {
        Self::Point10Decimal
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionsConfig {
    #[serde(default)]
    pub repo_urls: Vec<String>,
}

impl Default for ExtensionsConfig {
    fn default() -> Self {
        Self { repo_urls: vec![] }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerConfig {
    pub autoplay_next_episode: bool,
    pub preferred_sub_lang: String,
    pub preferred_dub_lang: String,
    pub auto_skip_intro: bool,
    pub auto_skip_outro: bool,
    pub seek_step: u8,
    pub resume_from_last_pos: bool,
    pub hwdec: String,
    pub scale_algorithm: String,
    /// "contain" (whole picture), "cover" (cropped) or "fill" (stretched).
    pub video_fit: String,
    pub interpolation: bool,
    pub deband: bool,
    /// Cheapest mpv rendering, overrides scaling, interpolation, deband and Anime4K.
    #[serde(default = "default_low_power")]
    pub low_power: bool,
    pub anime4k_mode: String,
    pub anime4k_tier: String,
    pub thumbnails_enabled: bool,
    pub thumbnail_interval_seconds: u8,
    pub thumbnail_width: u16,
    pub thumbnail_quality: u8,
    pub thumbnail_cache_size: u16,
    pub thumbnail_hls: bool,
    pub thumbnail_torrent: bool,
    pub thumbnail_hwdec: bool,
    pub thumbnail_precise_seek: bool,
}

/// On for Android 9 and below, where the GPU is likely too slow for mpv's default rendering.
#[cfg(target_os = "android")]
fn default_low_power() -> bool {
    let mut buf = [0u8; libc::PROP_VALUE_MAX as usize];
    let len = unsafe {
        libc::__system_property_get(c"ro.build.version.sdk".as_ptr(), buf.as_mut_ptr().cast())
    };
    std::str::from_utf8(&buf[..len.max(0) as usize])
        .ok()
        .and_then(|sdk| sdk.trim().parse::<u32>().ok())
        .is_some_and(|sdk| sdk <= 28)
}

#[cfg(not(target_os = "android"))]
fn default_low_power() -> bool {
    false
}

impl Default for PlayerConfig {
    fn default() -> Self {
        Self {
            autoplay_next_episode: true,
            preferred_sub_lang: "en".into(),
            preferred_dub_lang: "ja".into(),
            auto_skip_intro: false,
            auto_skip_outro: false,
            seek_step: 10,
            resume_from_last_pos: true,
            hwdec: "auto-safe".to_string(),
            scale_algorithm: "bilinear".to_string(),
            video_fit: "contain".to_string(),
            interpolation: false,
            deband: true,
            low_power: default_low_power(),
            anime4k_mode: "a".to_string(),
            anime4k_tier: "off".to_string(),
            thumbnails_enabled: true,
            thumbnail_interval_seconds: 10,
            thumbnail_width: 240,
            thumbnail_quality: 70,
            thumbnail_cache_size: 200,
            thumbnail_hls: true,
            thumbnail_torrent: true,
            thumbnail_hwdec: false,
            thumbnail_precise_seek: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleConfig {
    pub font: String,
    pub font_size: f64,
    pub color: String,          // "#RRGGBB" or "#RRGGBBAA"
    pub border_color: String,
    pub border_size: f64,
    pub background_color: Option<String>,
    pub position: f64,          // 0-100, sub-pos
    pub delay: f64,
    pub force_style: bool,      // maps to sub-ass-override no/force
    pub scale: f64,
    pub shadow_color: String,
    pub shadow_offset: f64,
    pub justify: String,
    pub sdh_filter: bool,
    pub sdh_filter_harder: bool,
}

impl Default for SubtitleConfig {
    fn default() -> Self {
        Self {
            font: "sans-serif".to_string(),
            font_size: 55.0,
            color: "#FFFFFF".to_string(),
            border_color: "#000000".to_string(),
            border_size: 3.0,
            background_color: None,
            position: 95.0,
            delay: 0.0,
            force_style: false,
            scale: 1.0,
            shadow_color: "#00000000".into(),
            shadow_offset: 0.0,
            justify: "auto".into(),
            sdh_filter: false,
            sdh_filter_harder: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MangaConfig {
    pub layout: MangaLayout,
    pub direction: ReadingDirection,
    pub pages_per_view: u8,
    pub fit_mode: FitMode,
    pub gap_x: u8,
    pub gap_y: u8,
    pub preload_pages: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MangaLayout {
    Scroll,
    #[default]
    Paged,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ReadingDirection {
    Ltr,
    #[default]
    Rtl,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FitMode {
    #[default]
    Width,
    Height,
}

impl Default for MangaConfig {
    fn default() -> Self {
        Self {
            layout: MangaLayout::default(),
            direction: ReadingDirection::default(),
            pages_per_view: 1,
            fit_mode: FitMode::default(),
            gap_x: 0,
            gap_y: 8,
            preload_pages: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NovelConfig {
    pub theme: NovelTheme,
    pub font_family: FontFamily,
    pub font_size: u8,
    pub line_height: f32,
    pub max_width: u16,
    pub text_align: TextAlign,
    pub paragraph_spacing: f32,
    pub layout: NovelLayout,
    /// Paged mode only; 2 falls back to 1 on narrow screens.
    pub pages_per_view: u8,
    /// Horizontal page margin in px.
    pub margin: u16,
    /// In em.
    pub letter_spacing: f32,
    /// In em.
    pub word_spacing: f32,
    /// Used when `theme` is `custom`.
    pub custom_bg: String,
    pub custom_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum NovelLayout {
    #[default]
    Scroll,
    Paged,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum NovelTheme {
    #[default]
    Light,
    Dark,
    Sepia,
    Oled,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FontFamily {
    #[default]
    Sans,
    Serif,
    Mono,
    Literata,
    Merriweather,
    Lora,
    SourceSerif,
    Inter,
    Roboto,
    Nunito,
    Lexend,
    Atkinson,
    OpenDyslexic,
    JetbrainsMono,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TextAlign {
    #[default]
    Left,
    Justify,
}

impl Default for NovelConfig {
    fn default() -> Self {
        Self {
            theme: NovelTheme::default(),
            font_family: FontFamily::default(),
            font_size: 16,
            line_height: 1.6,
            max_width: 700,
            paragraph_spacing: 2.0,
            text_align: TextAlign::default(),
            layout: NovelLayout::default(),
            pages_per_view: 2,
            margin: 24,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            custom_bg: "#1e1e24".into(),
            custom_text: "#e4e4e7".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiscordConfig {
    pub enabled: bool,
    pub show_title: bool,
    pub hide_nsfw: bool,
    pub show_buttons: bool,
    pub show_watching: bool,
    pub show_reading: bool,
    pub show_browsing: bool,
    pub show_episode: bool,
    pub show_hover_text: bool,
    pub status_display: DiscordStatusDisplay,
}

/// What Discord shows after "Watching"/"Playing" in the member list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiscordStatusDisplay {
    #[default]
    App,
    Title,
    Episode,
}

impl Default for DiscordConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            show_title: true,
            hide_nsfw: true,
            show_buttons: false,
            show_watching: true,
            show_reading: true,
            show_browsing: true,
            show_episode: true,
            show_hover_text: true,
            status_display: DiscordStatusDisplay::App,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListConfig {
    pub merge_strategy: MergeStrategy,
    pub sync_on_startup: bool,
    pub sync_interval_seconds: u32,
    pub private_by_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MergeStrategy {
    #[default]
    KeepHighest,
    KeepLocal,
    KeepRemote,
    KeepLatest,
    AnilistFirst,
    MalFirst,
    KitsuFirst,
    SimklFirst,
    MangabakaFirst,
    ShikimoriFirst,
    MangaupdatesFirst,
}

impl Default for ListConfig {
    fn default() -> Self {
        Self {
            merge_strategy: MergeStrategy::KeepHighest,
            sync_on_startup:         true,
            sync_interval_seconds:   3600,
            private_by_default:      false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentConfig {
    pub auto_select: bool,
    pub preferred_groups: Vec<String>,
    pub preferred_resolution: String,
    pub preferred_codec: Option<String>,
    pub prefer_dual_audio: bool,
    pub min_seeders: u32,
    pub exclude_keywords: Vec<String>,
    pub require_batch: Option<bool>,
    pub fallback_to_manual: bool,
    pub max_concurrent_torrents: usize,
    pub download_rate_limit_kbps: Option<u32>,
    pub upload_rate_limit_kbps: Option<u32>,
    pub stop_seeding_on_playback_end: bool,
}

impl Default for TorrentConfig {
    fn default() -> Self {
        Self {
            auto_select: false,
            preferred_groups: vec![],
            preferred_resolution: "1080p".into(),
            preferred_codec: None,
            prefer_dual_audio: false,
            min_seeders: 1,
            exclude_keywords: vec![],
            require_batch: None,
            fallback_to_manual: true,
            max_concurrent_torrents: 1,
            download_rate_limit_kbps: None,
            upload_rate_limit_kbps: None,
            stop_seeding_on_playback_end: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StorageConfig {
    /// Past this, the least recently used cache entries are deleted.
    pub max_cache_bytes: u64,
    /// How long cached files stay after their last use. 0 = don't keep them.
    pub cache_ttl_seconds: u64,
    /// Nothing starts downloading with less free space than this.
    pub min_free_bytes: u64,
    /// Downloads wait on mobile data. Only Android reports which one it's on.
    pub wifi_only: bool,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            max_cache_bytes: 10 * 1024 * 1024 * 1024,
            cache_ttl_seconds: 3 * 24 * 60 * 60,
            min_free_bytes: 2 * 1024 * 1024 * 1024,
            wifi_only: true,
        }
    }
}