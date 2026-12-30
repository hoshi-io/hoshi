use std::collections::HashSet;
use crate::torrent::parser::parser::{normalize, part_from_title, strip_season_markers, ParsedRelease};

pub const MIN_LISTED: f32 = 0.4;
pub const MIN_AUTO: f32 = 0.6;
/// Leaves out the ones that may be of another season.
pub const MIN_FIT: f32 = 0.5;
const TITLE_THRESHOLD: f32 = 0.75;
const ENTRY_THRESHOLD: f32 = 0.95;

#[derive(Debug, Clone, PartialEq)]
pub struct MatchResult {
    pub confidence: f32,
    pub reason: &'static str,
}

fn reject(reason: &'static str) -> MatchResult {
    MatchResult { confidence: 0.0, reason }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetSummary {
    pub aliases: Vec<String>,
    pub season: u32,
    pub episode: u32,
    pub absolute_episode: Option<u32>,
    pub total_episodes: Option<u32>,
    pub queries: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct TargetDescriptor {
    /// Raw titles for this entry, priority order (romaji, english, synonyms...).
    pub aliases: Vec<String>,
    pub season: u32,
    /// Episode as the tracker (AniList) numbers it: restarts at 1 each season.
    pub episode: u32,
    /// Episode in continuous numbering, when the chain is fully known.
    pub absolute_episode: Option<u32>,
    pub total_episodes: Option<u32>,
    /// Movies / OVAs / specials: don't reject "extra"-looking releases.
    pub allow_extras: bool,
    part: Option<u32>,
    series_keys: Vec<String>, // normalized, season markers stripped
    entry_keys: Vec<String>,  // normalized, markers kept
}

impl TargetDescriptor {
    pub fn new(
        aliases: Vec<String>,
        season: u32,
        episode: u32,
        absolute_offset: Option<u32>,
        total_episodes: Option<u32>,
        allow_extras: bool,
    ) -> Self {
        let mut seen = HashSet::new();
        let aliases: Vec<String> = aliases
            .into_iter()
            .filter(|a| {
                let k = normalize(a);
                !k.is_empty() && seen.insert(k)
            })
            .collect();
        let series_keys = aliases
            .iter()
            .map(|a| normalize(&strip_season_markers(a)))
            .filter(|k| !k.is_empty())
            .collect();
        let entry_keys = aliases.iter().map(|a| normalize(a)).collect();
        let part = aliases.iter().find_map(|a| part_from_title(a));
        Self {
            aliases,
            season: season.max(1),
            episode,
            absolute_episode: absolute_offset.map(|o| o + episode),
            total_episodes,
            allow_extras,
            part,
            series_keys,
            entry_keys,
        }
    }

    pub fn describe(&self) -> TargetSummary {
        TargetSummary {
            aliases: self.aliases.clone(),
            season: self.season,
            episode: self.episode,
            absolute_episode: self.absolute_episode,
            total_episodes: self.total_episodes,
            queries: self.search_queries(),
        }
    }

    /// How close the title is, and whether a release without a season in it can be this one.
    fn match_show(&self, p: &ParsedRelease) -> Result<(f32, bool), &'static str> {
        if p.is_extra && !self.allow_extras {
            return Err("extra content");
        }
        let sim = title_similarity(&p.title, &self.series_keys);
        if sim < TITLE_THRESHOLD {
            return Err("title mismatch");
        }
        // Above 3 it's rather the name of the show: "JoJo Part 5".
        let other_part = match (p.part, self.part) {
            (Some(release), Some(wanted)) => release != wanted,
            (Some(release), None) => release <= 3,
            (None, _) => false,
        };
        if other_part {
            return Err("another part of the season");
        }
        let entry_specific = title_similarity(&p.title_raw, &self.entry_keys) >= ENTRY_THRESHOLD;
        Ok((sim, self.season == 1 || entry_specific))
    }

    /// The right show and season, whichever episodes it has.
    pub fn fits_season(&self, p: &ParsedRelease) -> bool {
        let Ok((_, unmarked_ok)) = self.match_show(p) else { return false };
        if let Some((a, b)) = p.seasons {
            return a <= self.season && self.season <= b;
        }
        if let Some(season) = season_of(p) {
            return season == self.season;
        }
        if unmarked_ok {
            return true;
        }
        // Numbered since the first season.
        let (Some(abs), Some(total)) = (self.absolute_episode, self.total_episodes) else { return false };
        let first = (abs - self.episode + 1) as f64;
        let last = first + total as f64 - 1.0;
        p.episode_range.or(p.episode.map(|e| (e, e))).is_some_and(|(a, b)| a <= last && first <= b)
    }

    pub fn evaluate(&self, p: &ParsedRelease) -> MatchResult {
        let (sim, unmarked_ok) = match self.match_show(p) {
            Ok(found) => found,
            Err(reason) => return reject(reason),
        };

        let ep = self.episode as f64;
        let abs = self.absolute_episode.map(|a| a as f64);
        let season = season_of(p);

        let (base, reason): (f32, &'static str) = if let Some((a, b)) = p.episode_range {
            let season_ok = match season {
                Some(s) => s == self.season,
                None => unmarked_ok,
            };
            if season_ok && a <= ep && ep <= b {
                (0.65, "batch contains episode")
            } else if season.is_none() && abs.is_some_and(|x| a <= x && x <= b) {
                (0.6, "batch contains absolute episode")
            } else {
                return reject("batch range misses episode");
            }
        } else if let Some(pe) = p.episode {
            match season {
                Some(s) if s != self.season => return reject("season mismatch"),
                Some(_) => {
                    if pe == ep {
                        (1.0, "season + episode")
                    } else if abs == Some(pe) {
                        (0.8, "season + absolute episode")
                    } else {
                        return reject("episode mismatch");
                    }
                }
                None => {
                    if unmarked_ok && pe == ep {
                        (0.9, "episode, no season marker")
                    } else if abs == Some(pe) {
                        (0.85, "absolute episode")
                    } else if pe == ep {
                        (0.45, "ambiguous: may belong to an earlier season")
                    } else {
                        return reject("episode mismatch");
                    }
                }
            }
        } else if let Some((a, b)) = p.seasons {
            if a <= self.season && self.season <= b {
                (0.55, "several seasons")
            } else {
                return reject("season mismatch");
            }
        } else if p.is_batch {
            match p.season {
                Some(s) if s == self.season => (0.6, "season batch"),
                Some(_) => return reject("season mismatch"),
                None if unmarked_ok => (0.55, "unnumbered batch"),
                None => return reject("batch of unknown season"),
            }
        } else if self.total_episodes == Some(1) {
            (0.75, "single-episode entry, title match")
        } else {
            return reject("no episode number");
        };

        MatchResult { confidence: base * (0.7 + 0.3 * sim), reason }
    }

    /// Scores a single file inside a torrent already chosen for this entry.
    pub fn evaluate_file(&self, p: &ParsedRelease, dir_season: Option<u32>) -> Option<f32> {
        if p.is_extra && !self.allow_extras {
            return None;
        }
        let season = p.season.or(dir_season);
        let ep = self.episode as f64;
        let abs = self.absolute_episode.map(|a| a as f64);

        if let Some((a, b)) = p.episode_range {
            // double-episode file ("01-02")
            let season_ok = season.map_or(true, |s| s == self.season);
            let hit = (a <= ep && ep <= b) || (season.is_none() && abs.is_some_and(|x| a <= x && x <= b));
            return (season_ok && hit).then_some(0.5);
        }

        let pe = p.episode?;
        match season {
            Some(s) if s != self.season => None,
            Some(_) => {
                if pe == ep {
                    Some(1.0)
                } else if abs == Some(pe) {
                    Some(0.8)
                } else {
                    None
                }
            }
            None => {
                if abs == Some(pe) && self.season > 1 {
                    Some(0.9)
                } else if pe == ep || abs == Some(pe) {
                    Some(0.85)
                } else {
                    None
                }
            }
        }
    }

    /// Up to two titles to search with, without season and symbols.
    fn search_titles(&self) -> Vec<String> {
        let mut titles: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        for a in &self.aliases {
            let t = strip_season_markers(a);
            let safe: String = t
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { ' ' })
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !safe.is_empty() && seen.insert(normalize(&safe)) {
                titles.push(safe);
            }
            if titles.len() == 2 {
                break;
            }
        }
        titles
    }

    /// Searches for the picker, by title in case the first one finds nothing. Packs rarely name an
    /// episode, so they need their own; `packs` leaves the others out.
    pub fn picker_queries(&self, packs: bool) -> Vec<Vec<String>> {
        let season = self.season;
        self.search_titles().iter()
            .map(|t| {
                if self.total_episodes == Some(1) {
                    return vec![t.clone()];
                }
                if packs {
                    return vec![format!("{t} batch"), format!("{t} complete"), format!("{t} S{season:02}")];
                }
                let mut queries = vec![format!("{t} {:02}", self.episode), format!("{t} S{season:02}E{:02}", self.episode)];
                if let Some(abs) = self.absolute_episode.filter(|abs| *abs != self.episode) {
                    queries.push(format!("{t} {abs:02}"));
                }
                queries.extend([format!("{t} batch"), format!("{t} complete")]);
                queries
            })
            .collect()
    }

    pub fn search_queries(&self) -> Vec<String> {
        let titles = self.search_titles();
        if self.total_episodes == Some(1) {
            return titles;
        }

        let width = |n: u32| (n.to_string().len()).max(2);
        let w = width(self.total_episodes.unwrap_or(0).max(self.episode));
        let ep = format!("{:0w$}", self.episode, w = w);

        let mut out: Vec<String> = Vec::new();
        if self.season > 1 {
            // anime indexers mostly use absolute numbers, so try those first
            if let Some(a) = self.absolute_episode {
                let aw = width(a);
                for t in &titles {
                    out.push(format!("{t} {:0aw$}", a, aw = aw));
                }
            }
            for t in &titles {
                out.push(format!("{t} S{:02}E{ep}", self.season));
            }
        }
        for t in &titles {
            out.push(format!("{t} {ep}"));
        }
        let mut seen = HashSet::new();
        out.retain(|q| seen.insert(q.clone()));
        out.truncate(6);
        out
    }
}

/// Long shows are numbered straight through whatever season it says: "Season 18 (747-782)".
fn season_of(p: &ParsedRelease) -> Option<u32> {
    let first = p.episode_range.map(|(a, _)| a).or(p.episode);
    p.season.filter(|_| first.is_none_or(|n| n < 100.0))
}

/// Releases often have two titles: "Sousou no Frieren | Frieren: Beyond Journey's End".
fn title_similarity(title: &str, keys: &[String]) -> f32 {
    std::iter::once(title)
        .chain(title.split(['|', '/']))
        .map(normalize)
        .flat_map(|t| keys.iter().map(move |k| similarity(&t, k)))
        .fold(0.0, f32::max)
}

fn similarity(a: &str, b: &str) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a.replace(' ', "") == b.replace(' ', "") {
        return 1.0;
    }
    let ta: HashSet<&str> = a.split(' ').collect();
    let tb: HashSet<&str> = b.split(' ').collect();
    let inter = ta.intersection(&tb).count() as f32;
    2.0 * inter / (ta.len() + tb.len()) as f32
}