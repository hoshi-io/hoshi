#[cfg(feature = "discord-rpc")]
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
#[cfg(feature = "discord-rpc")]
use std::sync::{Arc, Mutex};
#[cfg(feature = "discord-rpc")]
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
#[cfg(feature = "discord-rpc")]
use tokio::sync::broadcast;
#[cfg(feature = "discord-rpc")]
use tracing::{warn, error, debug, instrument};

#[cfg(feature = "discord-rpc")]
use crate::config::repository::ConfigRepository;
#[cfg(feature = "discord-rpc")]
use crate::config::types::DiscordStatusDisplay;
#[cfg(feature = "discord-rpc")]
use crate::content::models::ContentType;
#[cfg(feature = "discord-rpc")]
use crate::content::repositories::{content::ContentRepository, extension::ExtensionRepository};
#[cfg(feature = "discord-rpc")]
use crate::tracker::repository::TrackerRepository;
#[cfg(feature = "discord-rpc")]
use crate::player::playback::PlaybackEvent;
#[cfg(feature = "discord-rpc")]
use crate::state::AppState;

#[cfg(feature = "discord-rpc")]
pub struct DiscordRpcService {
    client: Mutex<Option<DiscordIpcClient>>,
    client_id: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActivityKind {
    Watching,
    Reading,
    #[default]
    Browsing,
}

#[cfg(feature = "discord-rpc")]
#[derive(Debug, Clone, Default)]
pub struct Presence<'a> {
    pub kind: ActivityKind,
    pub cid: Option<&'a str>,
    pub title: &'a str,
    pub details: &'a str,
    pub image_url: Option<&'a str>,
    pub start_time: Option<i64>,
    pub end_time: Option<i64>,
    /// Current episode/chapter and the total, for the hover text.
    pub progress: Option<(f64, Option<f64>)>,
    pub is_nsfw: bool,
}

#[cfg(feature = "discord-rpc")]
struct PresenceLink {
    label: String,
    url: String,
}

#[cfg(feature = "discord-rpc")]
impl DiscordRpcService {
    pub fn new(client_id: &str) -> Self {
        Self {
            client: Mutex::new(None),
            client_id: client_id.to_string(),
        }
    }

    #[instrument(skip_all, fields(title = %p.title, kind = ?p.kind))]
    pub async fn set_activity(&self, state: &AppState, user_id: i32, p: Presence<'_>) {
        let user_config = ConfigRepository::get_config(&state.pool, user_id)
            .await
            .unwrap_or_default();

        let config = &user_config.discord;

        if !config.enabled {
            debug!("Discord RPC is disabled in user config, clearing activity");
            self.clear_activity();
            return;
        }

        let kind_enabled = match p.kind {
            ActivityKind::Watching => config.show_watching,
            ActivityKind::Reading => config.show_reading,
            ActivityKind::Browsing => config.show_browsing,
        };
        if !kind_enabled {
            debug!(kind = ?p.kind, "Activity kind disabled in user config, clearing activity");
            self.clear_activity();
            return;
        }

        let hide_content = !config.show_title || (config.hide_nsfw && p.is_nsfw);
        let is_media = p.kind != ActivityKind::Browsing;

        let links = match p.cid {
            Some(cid) if config.show_buttons && !hide_content => resolve_links(state, cid).await,
            _ => Vec::new(),
        };

        let mut lock = self.client.lock().unwrap();

        if lock.is_none() {
            debug!("Initializing new Discord IPC client");
            let mut client = DiscordIpcClient::new(&self.client_id);
            if let Err(e) = client.connect() {
                warn!(error = ?e, "Failed to connect to Discord client");
            } else {
                *lock = Some(client);
            }
        }

        let Some(client) = lock.as_mut() else { return };

        let (final_details, final_state, final_image, final_start, final_end) = if hide_content {
            debug!("Hiding content details due to user preferences or NSFW flag");
            ("In App", Some("Home"), None, None, None)
        } else {
            let state = (!is_media || config.show_episode).then_some(p.details);
            (p.title, state, p.image_url, p.start_time, p.end_time)
        };
        let final_state = final_state.filter(|s| discord_text_ok(s));

        let hover = (config.show_hover_text && is_media && !hide_content)
            .then(|| hover_text(p.title, p.progress))
            .filter(|t| discord_text_ok(t));

        let mut assets = activity::Assets::new();
        if let Some(text) = hover.as_deref() {
            assets = assets.large_text(text);
        }

        if final_details.eq_ignore_ascii_case("In App") {
            assets = assets.large_image("icon2");
        } else if let Some(url) = final_image {
            assets = assets.large_image(url);
        } else {
            assets = assets.large_image("icon2");
        }

        // Reading uses the media card too: the "Playing" card always adds
        // the app name as its first line.
        let activity_type = if is_media && !hide_content {
            activity::ActivityType::Watching
        } else {
            activity::ActivityType::Playing
        };

        let status_display = match config.status_display {
            _ if hide_content || !is_media => activity::StatusDisplayType::Name,
            DiscordStatusDisplay::App => activity::StatusDisplayType::Name,
            DiscordStatusDisplay::Title => activity::StatusDisplayType::Details,
            DiscordStatusDisplay::Episode if final_state.is_some() => activity::StatusDisplayType::State,
            DiscordStatusDisplay::Episode => activity::StatusDisplayType::Details,
        };

        let mut payload = activity::Activity::new()
            .activity_type(activity_type)
            .status_display_type(status_display)
            .details(final_details)
            .assets(assets);

        if let Some(state) = final_state {
            payload = payload.state(state);
        }

        if final_start.is_some() || final_end.is_some() {
            let mut timestamps = activity::Timestamps::new();
            if let Some(s) = final_start { timestamps = timestamps.start(s); }
            if let Some(e) = final_end { timestamps = timestamps.end(e); }
            payload = payload.timestamps(timestamps);
        }

        if let Some(first) = links.first() {
            payload = payload
                .details_url(first.url.as_str())
                .buttons(links.iter().map(|l| activity::Button::new(l.label.as_str(), l.url.as_str())).collect());
        }

        if let Err(e) = client.set_activity(payload) {
            error!(error = ?e, "Failed to send activity payload to Discord RPC");
            *lock = None;
            return;
        }

        // Discord answers every SET_ACTIVITY; an invalid payload is only
        // reported here, never as a send error.
        match client.recv() {
            Ok((_, reply)) if reply["evt"] == "ERROR" => {
                warn!(reply = %reply["data"], "Discord rejected the activity");
            }
            Ok((_, reply)) => debug!(activity = %reply["data"], "Discord RPC activity updated"),
            Err(e) => {
                warn!(error = ?e, "Failed to read Discord RPC reply");
                *lock = None;
            }
        }
    }

    #[instrument(skip(self))]
    pub fn clear_activity(&self) {
        let mut lock = self.client.lock().unwrap();
        if let Some(client) = lock.as_mut() {
            let result = client.clear_activity().and_then(|_| client.recv());
            if let Err(e) = result {
                warn!(error = ?e, "Failed to clear Discord activity");
                *lock = None;
            } else {
                debug!("Discord activity cleared");
            }
        }
    }
}

/// Discord rejects the whole update when a text field is under 2 chars.
#[cfg(feature = "discord-rpc")]
fn discord_text_ok(s: &str) -> bool {
    s.trim().chars().count() >= 2
}

/// Language-neutral so the core bridge needs no UI locale: `Title · 7/24`.
#[cfg(feature = "discord-rpc")]
fn hover_text(title: &str, progress: Option<(f64, Option<f64>)>) -> String {
    let num = |n: f64| if n.fract() == 0.0 { format!("{}", n as i64) } else { format!("{n}") };
    match progress {
        Some((cur, Some(total))) if total > 0.0 => format!("{title} · {}/{}", num(cur), num(total)),
        Some((cur, _)) if cur > 0.0 => format!("{title} · {}", num(cur)),
        _ => title.to_string(),
    }
}

/// Up to two links for the presence buttons: AniList, then MAL, then any
/// other tracker in stored order, then extension page URLs.
#[cfg(feature = "discord-rpc")]
async fn resolve_links(state: &AppState, cid: &str) -> Vec<PresenceLink> {
    const MAX: usize = 2;

    let media = match ContentRepository::get_content_by_cid(&state.pool, cid).await {
        Ok(Some(c)) if c.content_type == ContentType::Anime => "anime",
        _ => "manga",
    };

    let mut links: Vec<PresenceLink> = Vec::with_capacity(MAX);

    let mut mappings = TrackerRepository::get_mappings_by_cid(&state.pool, cid)
        .await
        .unwrap_or_default();
    mappings.sort_by_key(|m| match m.tracker_name.to_ascii_lowercase().as_str() {
        "anilist" => 0,
        "mal" | "myanimelist" => 1,
        _ => 2,
    });

    for m in &mappings {
        if links.len() == MAX { return links; }
        let url = m.tracker_url.clone()
            .filter(|u| !u.is_empty())
            .or_else(|| tracker_url(&m.tracker_name, &m.tracker_id, media));
        if let Some(url) = url {
            push_link(&mut links, tracker_label(&m.tracker_name), url);
        }
    }

    if links.len() < MAX {
        let sources = ExtensionRepository::get_by_cid(&state.pool, cid).await.unwrap_or_default();
        let extensions = state.extension_manager.list_extensions();
        for s in sources {
            if links.len() == MAX { break; }
            let Some(url) = s.url else { continue };
            let label = extensions.iter()
                .find(|e| e.id == s.extension_name)
                .map(|e| e.name.clone())
                .unwrap_or(s.extension_name);
            push_link(&mut links, label, url);
        }
    }

    links
}

/// Discord drops the whole activity update if a button is invalid, so only
/// well-formed http(s) links with a 1–32 char label get through.
#[cfg(feature = "discord-rpc")]
fn push_link(links: &mut Vec<PresenceLink>, label: String, url: String) {
    let url = url.trim().to_string();
    let valid_url = (url.starts_with("https://") || url.starts_with("http://")) && url.len() <= 512;
    let label: String = label.trim().chars().take(32).collect();
    if !valid_url || label.is_empty() { return; }
    if links.iter().any(|l| l.url == url || l.label == label) { return; }
    links.push(PresenceLink { label, url });
}

#[cfg(feature = "discord-rpc")]
fn tracker_label(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "anilist" => "AniList",
        "mal" | "myanimelist" => "MyAnimeList",
        "kitsu" => "Kitsu",
        "simkl" => "Simkl",
        "anidb" => "AniDB",
        "animeplanet" | "anime-planet" => "Anime-Planet",
        "shikimori" => "Shikimori",
        "mangaupdates" => "MangaUpdates",
        "mangabaka" => "MangaBaka",
        "trakt" => "Trakt",
        _ => name,
    }
    .to_string()
}

/// Some trackers store ids as `kind:id` (e.g. MAL's `anime:123`); the kind
/// overrides the content-derived media type when present.
#[cfg(feature = "discord-rpc")]
fn tracker_url(name: &str, id: &str, media: &str) -> Option<String> {
    let (media, id) = id.split_once(':').unwrap_or((media, id));
    if id.is_empty() { return None; }
    let url = match name.to_ascii_lowercase().as_str() {
        "anilist" => format!("https://anilist.co/{media}/{id}"),
        "mal" | "myanimelist" => format!("https://myanimelist.net/{media}/{id}"),
        "kitsu" => format!("https://kitsu.app/{media}/{id}"),
        "simkl" => format!("https://simkl.com/{media}/{id}"),
        "anidb" => format!("https://anidb.net/{media}/{id}"),
        "animeplanet" | "anime-planet" => format!("https://www.anime-planet.com/{media}/{id}"),
        "shikimori" => format!("https://shikimori.one/{media}s/{id}"),
        "mangaupdates" => format!("https://www.mangaupdates.com/series/{id}"),
        "mangabaka" => format!("https://mangabaka.org/{id}"),
        _ => return None,
    };
    Some(url)
}

/// Runs the Discord-RPC bridge loop, subscribing to `state.playback`'s mpv
/// event stream and driving Discord entirely from here — no frontend round
/// trip needed, since this has everything `set_activity` requires
/// (`AppState` for config lookup, `NowPlaying` for metadata,
/// `playback.duration()` for the timestamp math) without the frontend
/// resending anything per tick.
///
/// Timestamps are re-sent only when playback drifts from the last anchor
/// (seek, speed change, new episode), throttled for Discord's rate limit.
#[cfg(feature = "discord-rpc")]
pub async fn run_activity_bridge(state: Arc<AppState>) {
    const DRIFT_SECS: f64 = 3.0;
    const MIN_RESEND: Duration = Duration::from_secs(5);

    struct Anchor {
        at: f64,
        pos: f64,
        speed: f64,
        sent: Instant,
    }

    let now_secs = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    };

    let mut rx = state.playback.subscribe_events();
    let mut anchor: Option<Anchor> = None;
    let mut paused = false;

    loop {
        let event = match rx.recv().await {
            Ok(ev) => ev,
            Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(broadcast::error::RecvError::Closed) => break,
        };

        match event {
            PlaybackEvent::Position(pos) => {
                if paused {
                    continue;
                }
                let now = now_secs();
                if let Some(a) = &anchor {
                    let expected = a.pos + (now - a.at) * a.speed;
                    if (pos - expected).abs() < DRIFT_SECS || a.sent.elapsed() < MIN_RESEND {
                        continue;
                    }
                }
                let Some(np) = state.playback.now_playing() else {
                    continue;
                };
                let duration = state.playback.duration().await.unwrap_or(0.0);
                let speed = state.playback.speed().await.ok().filter(|s| *s > 0.0).unwrap_or(1.0);
                let start = (now - pos / speed).floor() as i64;
                let end = (duration > 0.0).then(|| start + (duration / speed).floor() as i64);

                state
                    .discord_rpc
                    .set_activity(&state, np.user_id, Presence {
                        kind: ActivityKind::Watching,
                        progress: Some((np.episode as f64, Some(np.total_episodes as f64))),
                        cid: Some(&np.cid),
                        title: &np.title,
                        details: &np.episode_title,
                        image_url: np.cover_image.as_deref(),
                        start_time: Some(start),
                        end_time: end,
                        is_nsfw: np.nsfw,
                    })
                    .await;
                anchor = Some(Anchor { at: now, pos, speed, sent: Instant::now() });
            }
            PlaybackEvent::PauseChanged(p) => {
                paused = p;
                anchor = None;
                if !p {
                    continue;
                }
                let Some(np) = state.playback.now_playing() else {
                    continue;
                };
                state
                    .discord_rpc
                    .set_activity(&state, np.user_id, Presence {
                        kind: ActivityKind::Watching,
                        progress: Some((np.episode as f64, Some(np.total_episodes as f64))),
                        cid: Some(&np.cid),
                        title: &np.title,
                        details: &np.episode_title,
                        image_url: np.cover_image.as_deref(),
                        is_nsfw: np.nsfw,
                        ..Default::default()
                    })
                    .await;
            }
            PlaybackEvent::Eof | PlaybackEvent::Error(_) => {
                anchor = None;
                state.discord_rpc.clear_activity();
            }
            PlaybackEvent::Buffered(_) => {}
        }
    }
}
