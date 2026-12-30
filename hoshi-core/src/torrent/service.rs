use std::collections::HashSet;

use serde_json::Value;
use tracing::{debug, info, warn};
use crate::config::types::TorrentConfig;
use crate::config::service::ConfigService;
use crate::content::models::{EpisodeData, Metadata};
use crate::content::repositories::content::ContentRepository;
use crate::core_err;
use crate::error::{CoreError, CoreResult};
use crate::extensions::types::TorrentSearchResult;
use crate::extensions::ExtensionManager;
use crate::state::AppState;
use std::sync::Arc;
use crate::content::relations::{
    prequel_link, resolve_target, season_position, subtype_counts_as_season,
    ChainNode, PrequelSource, ResolveBudget, UnresolvedRef, CHAIN_RESOLVE_BUDGET,
};
use crate::torrent::parser::matcher::{TargetDescriptor, MIN_FIT, MIN_LISTED, MIN_AUTO};
use crate::torrent::parser::parser::{is_continuation_title, ParsedRelease, season_from_title, parse_release_title, normalize_codec};
use crate::torrent::parser::files::{episodes_in, is_pack};
use crate::torrent::types::{FoundTorrent, RankedTorrent, TorrentEpisode, TorrentEpisodes};

const EARLY_STOP_CONFIDENCE: f32 = 0.85;

pub struct TorrentService;

fn total_episodes(m: &Metadata) -> Option<u32> {
    match &m.eps_or_chapters {
        EpisodeData::Count(n) => u32::try_from(*n).ok().filter(|n| *n > 0),
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

fn is_continuation(m: &Metadata) -> bool {
    collect_aliases(m).iter().any(|a| is_continuation_title(a))
}

/// Titles in priority order: romaji, english, main title, synonyms, native last.
fn collect_aliases(m: &Metadata) -> Vec<String> {
    let mut out = Vec::new();
    for key in ["romaji", "english"] {
        if let Some(t) = m.title_i18n.get(key) {
            out.push(t.clone());
        }
    }
    out.push(m.title.clone());
    out.extend(m.alt_titles.iter().cloned());
    if let Some(t) = m.title_i18n.get("native") {
        out.push(t.clone());
    }
    out.retain(|t| !t.trim().is_empty());
    out
}

struct DbPrequelSource<'a> {
    state: &'a Arc<AppState>,
    budget: ResolveBudget,
}

impl PrequelSource for DbPrequelSource<'_> {
    async fn node(&self, cid: &str) -> Option<ChainNode> {
        let fc = ContentRepository::get_full_content(&self.state.pool, cid).await.ok().flatten()?;
        let m = fc.primary_metadata()?;
        let episodes = total_episodes(m);
        Some(ChainNode {
            prequel: prequel_link(&fc.relations),
            episodes,
            // A single episode isn't one: One Piece has an online special as its prequel.
            counts_as_season: subtype_counts_as_season(m.subtype.as_deref()) && episodes != Some(1),
            is_continuation: is_continuation(m),
        })
    }

    async fn resolve(&self, r: &UnresolvedRef) -> Option<String> {
        if !self.budget.try_take() {
            return None;
        }
        resolve_target(self.state, &r.tracker_name, &r.tracker_id).await
    }
}

impl TorrentService {

    pub async fn build_target(
        state: &Arc<AppState>,
        cid: &str,
        episode: u32,
    ) -> CoreResult<Option<TargetDescriptor>> {
        let Some(fc) = ContentRepository::get_full_content(&state.pool, cid).await? else {
            return Ok(None);
        };
        let Some(meta) = fc.primary_metadata() else {
            return Ok(None);
        };

        let aliases = collect_aliases(meta);
        let mut pos = season_position(
            prequel_link(&fc.relations),
            is_continuation(meta),
            &DbPrequelSource { state, budget: ResolveBudget::new(CHAIN_RESOLVE_BUDGET) },
        )
            .await;

        if let Some(title_season) = aliases.iter().find_map(|a| season_from_title(a)) {
            if title_season != pos.season {
                warn!(
                    "torrent target: relation chain says season {} but title says {title_season}; using title",
                    pos.season
                );
                pos.season = title_season;
            }
        }
        let total = total_episodes(meta);
        info!(
            "torrent target: cid={cid} title={:?} subtype={:?} -> season={} episode={episode} absolute={:?} total={:?}",
            meta.title, meta.subtype, pos.season, pos.absolute_offset.map(|o| o + episode), total
        );
        if pos.absolute_offset.is_none() && pos.season > 1 {
            warn!("torrent target: prequel chain incomplete for cid={cid} (not imported or unknown episode count); absolute numbering disabled");
        }
        let allow_extras = !subtype_counts_as_season(meta.subtype.as_deref())
            || total == Some(1);

        let target = TargetDescriptor::new(
            aliases,
            pos.season,
            episode,
            pos.absolute_offset,
            total,
            allow_extras,
        );
        debug!("torrent target: aliases={:?} allow_extras={allow_extras}", target.aliases);
        Ok(Some(target))
    }

    /// Adds `{ ids: { anilist, mal, kitsu }, episode, movie }` from the content's
    /// tracker mappings, without overwriting keys the caller already set.
    pub async fn with_content_ids(state: &Arc<AppState>, cid: &str, episode: u32, filters: Value) -> Value {
        let mut filters = match filters {
            Value::Object(m) => m,
            _ => serde_json::Map::new(),
        };
        let fc = match ContentRepository::get_full_content(&state.pool, cid).await {
            Ok(Some(fc)) => fc,
            _ => return Value::Object(filters),
        };

        let ids: serde_json::Map<String, Value> = fc.tracker_mappings.iter()
            .filter(|m| matches!(m.tracker_name.as_str(), "anilist" | "mal" | "kitsu"))
            .map(|m| {
                let raw = m.tracker_id.split_once(':').map_or(m.tracker_id.as_str(), |(_, id)| id);
                (m.tracker_name.clone(), Value::String(raw.to_string()))
            })
            .collect();
        let movie = fc.primary_metadata()
            .and_then(|m| m.subtype.as_deref())
            .is_some_and(|s| s.eq_ignore_ascii_case("movie"));

        filters.entry("ids").or_insert(Value::Object(ids));
        filters.entry("episode").or_insert(Value::from(episode));
        filters.entry("movie").or_insert(Value::Bool(movie));
        Value::Object(filters)
    }

    /// Parse + match one batch of raw results. Extension-provided fields only
    /// fill gaps; our own parse of the title wins. `exact`: the extension already
    /// returned only this episode, so nothing is rejected.
    pub fn rank(
        results: Vec<TorrentSearchResult>,
        target: &TargetDescriptor,
        exact: bool,
    ) -> Vec<RankedTorrent> {
        let mut out = Vec::new();
        for r in results {
            let mut parsed = parse_release_title(&r.title);
            Self::fill_from_extension(&mut parsed, &r);
            if exact {
                out.push(RankedTorrent { result: r, parsed, confidence: 1.0, reason: "exact result" });
                continue;
            }
            let m = target.evaluate(&parsed);
            if m.confidence < MIN_LISTED {
                debug!("  reject ({}) {:?}", m.reason, r.title);
            }
            if m.confidence >= MIN_LISTED {
                debug!(
                    "  keep {:.2} ({}) season={:?} ep={:?} range={:?} seeders={:?} {:?}",
                    m.confidence, m.reason, parsed.season, parsed.episode, parsed.episode_range,
                    r.seeders, r.title
                );
                out.push(RankedTorrent {
                    result: r,
                    parsed,
                    confidence: m.confidence,
                    reason: m.reason,
                });
            }
        }
        out
    }

    fn fill_from_extension(p: &mut ParsedRelease, r: &TorrentSearchResult) {
        if p.group.is_none() {
            p.group = r.release_group.clone();
        }
        if p.resolution.is_none() {
            p.resolution = r.resolution.clone();
        }
        if p.episode.is_none() && r.is_batch == Some(true) {
            p.is_batch = true;
        }
        if p.episode.is_none() && p.episode_range.is_none() && !p.is_batch {
            p.episode = r.episode_number;
        }
    }

    /// Everything an extension has for an episode, for the user to pick from. Without `query` it
    /// searches the ways releases are usually named, packs included. `packs`: they want several
    /// episodes, so any pack of the season fits.
    pub async fn search_for_picker(
        state: &Arc<AppState>,
        ext_id: &str,
        query: Option<&str>,
        cid: &str,
        episode: u32,
        packs: bool,
    ) -> CoreResult<Vec<FoundTorrent>> {
        let manager = &state.extension_manager;
        let target = Self::build_target(state, cid, episode).await?;
        let filters = Self::with_content_ids(state, cid, episode, Value::Null).await;
        let exact = manager.exact_results(ext_id);

        let mut rounds = match (query, &target) {
            (Some(q), _) => vec![vec![q.to_owned()]],
            (None, Some(target)) => target.picker_queries(packs),
            (None, None) => Vec::new(),
        };
        if exact {
            // The query is ignored: one call is enough.
            rounds.truncate(1);
            rounds.iter_mut().for_each(|queries| queries.truncate(1));
        }

        // Apart: some use the hash as the id.
        let (mut ids, mut hashes) = (HashSet::new(), HashSet::new());
        let mut found: Vec<FoundTorrent> = Vec::new();
        let mut last_err = None;
        for queries in rounds {
            let searches = queries.iter().map(|q| manager.search_torrents(ext_id, q, filters.clone(), 1));
            for (q, res) in queries.iter().zip(futures::future::join_all(searches).await) {
                let results = match res {
                    Ok(results) => results,
                    Err(e) => {
                        warn!(error = ?e, query = %q, "torrent search failed");
                        last_err = Some(e);
                        continue;
                    }
                };
                for result in results {
                    let known_hash = result.info_hash.as_ref().is_some_and(|h| !hashes.insert(h.to_lowercase()));
                    if !ids.insert(result.id.clone()) || known_hash {
                        continue;
                    }
                    let mut parsed = parse_release_title(&result.title);
                    Self::fill_from_extension(&mut parsed, &result);
                    let fits = exact || target.as_ref().is_none_or(|t| {
                        if packs { t.fits_season(&parsed) } else { t.evaluate(&parsed).confidence >= MIN_FIT }
                    });
                    found.push(FoundTorrent { result, parsed, fits });
                }
            }
            if found.iter().any(|t| t.fits) {
                break;
            }
        }

        match last_err {
            Some(e) if found.is_empty() => Err(e),
            _ => Ok(found),
        }
    }

    pub async fn search_ranked(
        manager: &ExtensionManager,
        ext_id: &str,
        target: &TargetDescriptor,
        filters: Value,
        page: u32,
        config: Option<&TorrentConfig>,
    ) -> CoreResult<Vec<RankedTorrent>> {
        let mut seen: HashSet<String> = HashSet::new();
        let mut ranked: Vec<RankedTorrent> = Vec::new();
        let mut last_err = None;
        let mut any_ok = false;

        // The query is ignored by exact (id-based) extensions: one call is enough.
        let exact = manager.exact_results(ext_id);
        let mut queries = target.search_queries();
        if exact {
            queries.truncate(1);
        }

        for q in queries {
            debug!("torrent search: query={q:?} ext={ext_id} page={page}");
            match manager.search_torrents(ext_id, &q, filters.clone(), page).await {
                Ok(results) => {
                    any_ok = true;
                    let raw = results.len();
                    let fresh: Vec<_> = results
                        .into_iter()
                        .filter(|r| {
                            let key = r.info_hash.clone().unwrap_or_else(|| r.id.clone());
                            seen.insert(key)
                        })
                        .collect();
                    let before = ranked.len();
                    ranked.extend(Self::rank(fresh.clone(), target, exact));
                    info!(
                        "torrent search: query={q:?} -> {raw} raw, {} new, {} matched",
                        fresh.len(),
                        ranked.len() - before
                    );
                }
                Err(e) => {
                    warn!("torrent search: query={q:?} failed: {e:?}");
                    last_err = Some(e)
                }
            }

            // auto-select path: stop early once something is clearly right
            if let Some(cfg) = config {
                if ranked.iter().any(|t| {
                    t.confidence >= EARLY_STOP_CONFIDENCE && Self::passes_filters(t, cfg)
                }) {
                    info!("torrent search: confident match found, skipping remaining queries");
                    break;
                }
            }
        }

        if !any_ok {
            if let Some(e) = last_err {
                return Err(e);
            }
        }

        ranked.sort_by(|a, b| {
            b.confidence
                .partial_cmp(&a.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    b.result.seeders.unwrap_or(0).cmp(&a.result.seeders.unwrap_or(0))
                })
        });
        Ok(ranked)
    }

    fn passes_filters(t: &RankedTorrent, config: &TorrentConfig) -> bool {
        let title = t.result.title.to_lowercase();
        // Direct (debrid) links don't depend on seeders.
        if t.result.url.is_none()
            && (t.result.seeders.unwrap_or(0).max(0) as u64) < config.min_seeders as u64
        {
            return false;
        }
        if config
            .exclude_keywords
            .iter()
            .any(|kw| !kw.is_empty() && title.contains(&kw.to_lowercase()))
        {
            return false;
        }
        match config.require_batch {
            Some(want) => t.parsed.is_batch == want,
            None => true,
        }
    }

    /// Order: confidence bucket > group > resolution > codec/dual > version > seeders.
    pub fn pick_best<'a>(
        ranked: &'a [RankedTorrent],
        config: &TorrentConfig,
    ) -> Option<&'a RankedTorrent> {
        let want_res = config.preferred_resolution.trim().trim_end_matches(['p', 'P']);
        let want_codec = config.preferred_codec.as_deref().and_then(normalize_codec);

        let score = |t: &RankedTorrent| -> (i32, i32, i32, i32, u32, i32) {
            let conf = (t.confidence * 10.0).round() as i32;

            let group = t
                .parsed
                .group
                .as_deref()
                .and_then(|g| {
                    config.preferred_groups.iter().position(|p| p.eq_ignore_ascii_case(g))
                })
                .map(|pos| (config.preferred_groups.len() - pos) as i32)
                .unwrap_or(0);

            let res = t
                .parsed
                .resolution
                .as_deref()
                .map(|r| r.trim_end_matches(['p', 'P']).eq_ignore_ascii_case(want_res) as i32)
                .unwrap_or(0);

            let codec = match (&want_codec, &t.parsed.codec) {
                (Some(w), Some(c)) if w == c => 1,
                _ => 0,
            } + (config.prefer_dual_audio && t.parsed.dual_audio) as i32;

            let seeders = ((t.result.seeders.unwrap_or(0).max(0) as f64) + 1.0).log2() as i32;

            (conf, group, res, codec, t.parsed.version, seeders)
        };

        let eligible: Vec<&RankedTorrent> =
            ranked.iter().filter(|t| t.confidence >= MIN_AUTO).collect();
        let passing: Vec<&RankedTorrent> = eligible
            .iter()
            .copied()
            .filter(|t| Self::passes_filters(t, config))
            .collect();
        let best = passing.iter().copied().max_by_key(|t| score(t));

        match best {
            Some(t) => info!(
                "torrent pick: {:?} conf={:.2} ({}) score(conf,group,res,codec,ver,seeders)={:?} [{} ranked, {} auto-eligible, {} pass filters]",
                t.result.title, t.confidence, t.reason, score(t),
                ranked.len(), eligible.len(), passing.len()
            ),
            None => info!(
                "torrent pick: nothing selected [{} ranked, {} >= {MIN_AUTO} confidence, {} pass min_seeders/exclude/batch filters]",
                ranked.len(), eligible.len(), passing.len()
            ),
        }
        best
    }

    pub async fn auto_select_torrent(
        state: &Arc<AppState>,
        manager: &ExtensionManager,
        user_id: i32,
        ext_id: &str,
        cid: &str,
        episode: u32,
        filters: Value,
        page: u32,
    ) -> CoreResult<Option<TorrentSearchResult>> {
        let config = ConfigService::get_config(state, user_id).await?.torrent;
        if !config.auto_select {
            debug!("torrent auto-select disabled in config");
            return Ok(None);
        }
        let Some(target) = Self::build_target(state, cid, episode).await? else {
            warn!("torrent auto-select: no content/metadata for cid={cid}");
            return Ok(None);
        };
        let filters = Self::with_content_ids(state, cid, episode, filters).await;
        let ranked =
            Self::search_ranked(manager, ext_id, &target, filters, page, Some(&config)).await?;
        Ok(Self::pick_best(&ranked, &config).map(|t| t.result.clone()))
    }

    /// Episodes of a show inside a torrent, without downloading it.
    pub async fn list_episodes(
        state: &Arc<AppState>,
        ext_id: &str,
        content_id: &str,
        magnet: Option<String>,
        cid: &str,
        wanted: Option<u32>,
    ) -> CoreResult<TorrentEpisodes> {
        let magnet = Self::magnet(state, ext_id, content_id, magnet).await?;
        let target = Self::build_target(state, cid, wanted.unwrap_or(1)).await?
            .ok_or_else(|| CoreError::NotFound("error.content.not_found".into()))?;
        let files = state.torrent.files(&magnet).await?;
        let episodes: Vec<TorrentEpisode> = episodes_in(&files, &target, wanted).into_iter()
            .map(|(number, index)| TorrentEpisode {
                number,
                file_index: index,
                file_path: files[index].path.clone(),
                size_bytes: files[index].len,
            })
            .collect();
        if episodes.is_empty() {
            return Err(core_err!(BadRequest, "error.torrent.episode_not_in_torrent"));
        }
        Ok(TorrentEpisodes { magnet, is_pack: is_pack(&files), episodes })
    }

    /// Some sources only give the magnet when asked for it.
    pub async fn magnet(
        state: &AppState,
        ext_id: &str,
        content_id: &str,
        magnet: Option<String>,
    ) -> CoreResult<String> {
        match magnet.filter(|m| m.starts_with("magnet:")) {
            Some(m) => Ok(m),
            None => state.extension_manager.get_magnet(ext_id, content_id).await,
        }
    }

    pub async fn sync_config(state: &AppState, user_id: i32) -> CoreResult<TorrentConfig> {
        let config = ConfigService::get_config(state, user_id).await?;
        state.torrent.update_config(&config).await;
        Ok(config.torrent)
    }
}