use uuid::Uuid;
use crate::state::AppState;
use crate::config::repository::ConfigRepository;

pub async fn show_adult(state: &AppState, user_id: i32) -> bool {
    ConfigRepository::get_config(&state.pool, user_id)
        .await
        .map(|c| c.general.show_adult_content)
        .unwrap_or(false)
}

pub fn generate_cid() -> String {
    Uuid::new_v4().to_string()
}

pub fn normalize_title(s: &str) -> String {
    s.to_lowercase()
        .replace([':', '-', '!', '?', '.', ',', '\'', '"', '·', '~'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn levenshtein_distance(s1: &str, s2: &str) -> usize {
    let v1: Vec<char> = s1.chars().collect();
    let v2: Vec<char> = s2.chars().collect();
    let len1 = v1.len();
    let len2 = v2.len();
    let mut column: Vec<usize> = (0..=len1).collect();
    for x in 1..=len2 {
        column[0] = x;
        let mut last_diag = x - 1;
        for y in 1..=len1 {
            let old_diag = column[y];
            let cost = if v1[y - 1] == v2[x - 1] { 0 } else { 1 };
            column[y] = std::cmp::min(column[y] + 1, std::cmp::min(column[y - 1] + 1, last_diag + cost));
            last_diag = old_diag;
        }
    }
    column[len1]
}

pub fn similarity(s1: &str, s2: &str) -> f64 {
    if s1 == s2 { return 1.0; }
    let max_len = std::cmp::max(s1.chars().count(), s2.chars().count());
    if max_len == 0 { return 1.0; }
    let dist = levenshtein_distance(s1, s2);
    1.0 - (dist as f64 / max_len as f64)
}

pub fn best_title_match<'a>(
    query_normalized: &str,
    titles: impl Iterator<Item = &'a str>,
) -> (f64, Option<&'a str>) {
    titles
        .filter(|t| !t.trim().is_empty())
        .map(|t| (similarity(query_normalized, &normalize_title(t)), t))
        .fold((0.0_f64, None), |acc, (score, t)| {
            if score > acc.0 { (score, Some(t)) } else { acc }
        })
}

pub fn year_of(date: Option<&str>) -> Option<i32> {
    date.and_then(|d| d.get(..4)).and_then(|y| y.parse().ok())
}

/// Splits a trailing "(YYYY)" off a title: "Jujutsu Kaisen (2023)" -> ("Jujutsu Kaisen", Some(2023)).
pub fn split_year_suffix(title: &str) -> (&str, Option<i32>) {
    let t = title.trim();
    if let (true, Some(open)) = (t.ends_with(')'), t.rfind('(')) {
        let inner = &t[open + 1..t.len() - 1];
        if inner.len() == 4 && inner.bytes().all(|c| c.is_ascii_digit()) {
            if let Some(y) = inner.parse::<i32>().ok().filter(|y| (1900..=2100).contains(y)) {
                return (t[..open].trim_end(), Some(y));
            }
        }
    }
    (t, None)
}

/// Tags sites append to a title that don't make it another one.
const SITE_TAGS: &[&str] = &["tv", "dub", "sub", "dubbed", "subbed", "uncensored", "uncut", "official", "raw"];
/// Words that only say which instalment the number next to them is.
const PART_WORDS: &[&str] = &["season", "part", "cour", "stage", "series"];
/// Up to this length, one different letter is another title ("Kanon", "Canon").
const SHORT_TITLE: usize = 5;
pub const TITLE_MATCH: f64 = 0.9;

fn strip_site_tags(title: &str) -> &str {
    let mut t = title.trim();
    while let Some(open) = t.ends_with([')', ']']).then(|| t.rfind(['(', '['])).flatten() {
        let inner = t[open + 1..t.len() - 1].trim().to_lowercase();
        if open == 0 || !SITE_TAGS.contains(&inner.as_str()) {
            break;
        }
        t = t[..open].trim_end();
    }
    t
}

fn fold_char(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'ē' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'ī' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ō' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ū' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        c => c,
    }
}

fn number_word(w: &str) -> Option<u32> {
    Some(match w {
        "one" | "first" => 1,
        "two" | "second" => 2,
        "three" | "third" => 3,
        "four" | "fourth" => 4,
        "five" | "fifth" => 5,
        "six" | "sixth" => 6,
        _ => return None,
    })
}

fn roman(w: &str) -> Option<u32> {
    Some(match w {
        "ii" => 2, "iii" => 3, "iv" => 4, "vi" => 6, "vii" => 7, "viii" => 8, "ix" => 9,
        _ => return None,
    })
}

fn ordinal(w: &str) -> Option<u32> {
    ["st", "nd", "rd", "th"].iter().find_map(|suffix| w.strip_suffix(suffix)).and_then(|n| n.parse().ok())
}

/// A title ready to compare: its words apart from the numbers saying which season or part it is.
#[derive(Debug, Clone, PartialEq)]
pub struct TitleKey {
    words: String,
    numbers: Vec<u32>,
    last_season: bool,
    /// Year in the title itself: "Hunter x Hunter (2011)".
    year: Option<i32>,
    /// Only to choose between titles that are otherwise the same ("K-ON!", "K-ON!!").
    raw: String,
}

impl TitleKey {
    pub fn new(title: &str) -> Self {
        let raw = title.trim().to_lowercase();
        let (plain, mut year) = split_year_suffix(strip_site_tags(title));
        let mut plain = strip_site_tags(plain);
        if year.is_none() {
            (plain, year) = split_year_suffix(plain);
        }

        let mut spaced = String::with_capacity(plain.len() + 8);
        let mut before: Option<char> = None;
        for c in plain.to_lowercase().chars().map(fold_char) {
            match c {
                '\'' | '’' | '‘' | '`' | '´' => continue,
                '&' => spaced.push_str(" and "),
                '×' => spaced.push_str(" x "),
                '½' => spaced.push_str(" 1 2 "),
                c if c.is_alphanumeric() => {
                    // "第2期": the number isn't a word of its own there.
                    let split = before.is_some_and(|b| {
                        b.is_ascii_digit() != c.is_ascii_digit() && (!b.is_ascii() || !c.is_ascii())
                    });
                    if split {
                        spaced.push(' ');
                    }
                    spaced.push(c);
                }
                _ => spaced.push(' '),
            }
            before = c.is_alphanumeric().then_some(c);
        }

        let all: Vec<&str> = spaced.split_whitespace().collect();
        let is_part = |i: usize| all.get(i).is_some_and(|w| PART_WORDS.contains(w));
        let mut words: Vec<&str> = Vec::with_capacity(all.len());
        let mut numbers = Vec::new();
        let mut last_season = false;
        let mut i = 0;
        while i < all.len() {
            let w = all[i];
            let after_part = i > 0 && is_part(i - 1);
            let before_part = is_part(i + 1);
            let number = w.parse::<u32>().ok()
                .or_else(|| ordinal(w))
                .or_else(|| w.strip_prefix('s').filter(|n| i > 0 && n.len() <= 2).and_then(|n| n.parse().ok()))
                .or_else(|| roman(w).filter(|_| i > 0))
                .or_else(|| number_word(w).filter(|_| i > 0 && (after_part || before_part)));
            if let Some(n) = number {
                if after_part && words.last() == Some(&all[i - 1]) {
                    words.pop();
                }
                // The first one is often left unnumbered.
                let first = n == 1 && (after_part || before_part || i + 1 == all.len());
                if !first || i == 0 {
                    numbers.push(n);
                }
                // "2nd Season", but not "Season 3 Part 2": that word belongs to the next number.
                let word_is_ours = before_part && !after_part && all.get(i + 2).is_none_or(|w| w.parse::<u32>().is_err());
                i += if word_is_ours { 2 } else { 1 };
                continue;
            }
            if w == "final" && before_part {
                last_season = true;
                i += 2;
                continue;
            }
            match w {
                "the" => {}
                // The particle, spelled both ways.
                "wo" => words.push("o"),
                w => words.push(w),
            }
            i += 1;
        }

        // Nothing but numbers ("86") or symbols: compare it as written.
        let words = if words.is_empty() && all.is_empty() { raw.clone() } else if words.is_empty() { all.join(" ") } else { words.join(" ") };
        Self { words, numbers, last_season, year, raw }
    }

    /// The same for titles that only differ in how they're written.
    pub fn name(&self) -> String {
        format!("{} {:?} {}", self.words, self.numbers, self.last_season)
    }

    fn same_part(&self, other: &Self) -> bool {
        self.numbers == other.numbers && self.last_season == other.last_season
    }

    /// Similarity of the words, 0 when it can't reach `TITLE_MATCH`.
    fn words_score(&self, other: &Self) -> f64 {
        if self.words == other.words {
            return 1.0;
        }
        let (a, b) = (self.words.chars().count(), other.words.chars().count());
        let (short, long) = (a.min(b), a.max(b));
        // "Ao Ashi", "Aoashi".
        if self.words.chars().filter(|c| *c != ' ').eq(other.words.chars().filter(|c| *c != ' ')) {
            return 1.0;
        }
        if short <= SHORT_TITLE || (short as f64) < long as f64 * TITLE_MATCH {
            return 0.0;
        }
        let score = similarity(&self.words, &other.words);
        // A spelling variant changes a word a little; an extra or different word is another title.
        if score < TITLE_MATCH || !self.only_respelled(other) {
            return 0.0;
        }
        score
    }

    fn only_respelled(&self, other: &Self) -> bool {
        let mut theirs: Vec<&str> = other.words.split(' ').collect();
        let ours: Vec<&str> = self.words.split(' ')
            .filter(|w| match theirs.iter().position(|t| t == w) {
                Some(i) => { theirs.remove(i); false }
                None => true,
            })
            .collect();
        similarity(&ours.concat(), &theirs.concat()) > 0.5
    }
}

/// How well an entry's titles fit a page. Compared in order.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct TitleScore {
    pub score: f64,
    /// 1 when both give the same year, 0 when one doesn't say or they're a year apart.
    pub same_year: u8,
    pub raw: f64,
}

/// An extension's page, to compare with the titles of an entry.
pub struct PageTitle {
    key: TitleKey,
    year: Option<i32>,
}

impl PageTitle {
    pub fn new(title: &str, year: Option<i64>) -> Self {
        let key = TitleKey::new(title);
        let year = key.year.or(year.and_then(|y| i32::try_from(y).ok()));
        Self { key, year }
    }

    /// `None` when it's another title, another season or from another year.
    pub fn score<'a>(&self, titles: impl IntoIterator<Item = &'a TitleKey>, year: Option<i32>) -> Option<TitleScore> {
        let years_apart = self.year.zip(year).map(|(a, b)| (a - b).abs());
        if years_apart.is_some_and(|d| d > 1) {
            return None;
        }
        // Sites that tell seasons apart by year: "Jujutsu Kaisen (2023)" is the 2nd one.
        let season_by_year = self.key.year.is_some() && self.key.numbers.is_empty() && years_apart == Some(0);
        titles.into_iter()
            .filter(|t| season_by_year || self.key.same_part(t))
            .map(|t| (self.key.words_score(t), t))
            .filter(|(score, _)| *score >= TITLE_MATCH)
            .map(|(score, t)| TitleScore {
                score,
                same_year: u8::from(years_apart == Some(0)),
                raw: similarity(&self.key.raw, &t.raw),
            })
            .max_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
    }
}

#[macro_export]
macro_rules! diff_field {
    ($changes:expr, $prev_is_none:expr, $field:expr, $old:expr, $new:expr) => {{
        let old_s: Option<String> = $old;
        let new_s: String = $new;
        if $prev_is_none || old_s.as_deref() != Some(new_s.as_str()) {
            $changes.push(($field, old_s, new_s));
        }
    }};
}