//! A home tab as a short text people can paste anywhere, and back.

use std::collections::BTreeMap;

use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine};
use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::content::types::DiscoverQuery;
use crate::error::{CoreError, CoreResult};
use crate::home::service::{label_ok, MAX_LABEL, MAX_SECTIONS};
use crate::home::types::{HomeSection, HomeTab, Label, SectionSource, SkipReason, SkippedSection, TabPreview};

const PREFIX: &str = "hoshi-tab:";
/// Only goes up when older versions can't read the code at all; sections they don't know are skipped.
const VERSION: u32 = 1;
const MAX_JSON: usize = 256 * 1024;

#[derive(Serialize, Deserialize)]
struct SharedTab {
    v: u32,
    title: Label,
    #[serde(default)]
    icon: String,
    /// Position in `sections`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hero: Option<usize>,
    sections: Vec<Value>,
    /// What the sections use, by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    extensions: BTreeMap<String, SharedExtension>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct SharedExtension {
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nsfw: bool,
}

/// What this app has to show a shared tab with.
pub(super) struct Available<'a> {
    pub extension: &'a dyn Fn(&str) -> Option<SharedExtension>,
    pub tracker: &'a dyn Fn(&str) -> bool,
    pub adult: bool,
}

fn extension_of(section: &HomeSection) -> Option<&str> {
    match &section.source {
        SectionSource::Search { query: DiscoverQuery::Extension { extension, .. } } => Some(extension),
        _ => None,
    }
}

/// Hidden sections stay out, except the one feeding the hero.
pub(super) fn encode(tab: &HomeTab, extension: &dyn Fn(&str) -> Option<SharedExtension>) -> CoreResult<String> {
    let sections: Vec<&HomeSection> = tab.sections.iter()
        .filter(|s| !s.hidden || tab.hero.as_ref() == Some(&s.id))
        .collect();
    let extensions = sections.iter()
        .filter_map(|s| extension_of(s))
        .map(|id| {
            let ext = extension(id).unwrap_or_else(|| SharedExtension { name: id.into(), nsfw: false });
            (id.to_string(), ext)
        })
        .collect();

    let shared = SharedTab {
        v: VERSION,
        title: tab.title.clone(),
        icon: tab.icon.clone(),
        hero: sections.iter().position(|s| tab.hero.as_ref() == Some(&s.id)),
        sections: sections.into_iter().map(compact).collect::<CoreResult<_>>()?,
        extensions,
    };
    let code = STANDARD_NO_PAD.encode(compress_to_vec_zlib(&serde_json::to_vec(&shared)?, 10));
    Ok(format!("{PREFIX}{code}"))
}

/// Without the id, which only means something here, and without what's at its default.
fn compact(section: &HomeSection) -> CoreResult<Value> {
    let mut value = serde_json::to_value(section)?;
    if let Some(fields) = value.as_object_mut() {
        fields.remove("id");
        fields.retain(|_, v| !v.is_null() && *v != json!(false));
    }
    if let Some(query) = value.pointer_mut("/source/query").and_then(Value::as_object_mut) {
        query.retain(|_, v| !v.is_null() && *v != json!([]));
    }
    Ok(value)
}

/// Accepts a code, alone or inside a message, and the plain JSON.
pub(super) fn decode(text: &str, available: &Available) -> CoreResult<TabPreview> {
    let invalid = || CoreError::BadRequest("error.home.invalid_tab_code".into());

    let raw = read(text).ok_or_else(invalid)?;
    let value: Value = serde_json::from_slice(&raw).map_err(|_| invalid())?;
    if value["v"].as_u64().is_some_and(|v| v > VERSION.into()) {
        return Err(CoreError::BadRequest("error.home.newer_tab_code".into()));
    }
    let shared: SharedTab = serde_json::from_value(value).map_err(|_| invalid())?;
    if !label_ok(&shared.title) {
        return Err(invalid());
    }

    let mut tab = HomeTab {
        id: format!("tab.{}", Uuid::new_v4().simple()),
        title: shared.title,
        icon: shared.icon.chars().take(MAX_LABEL).collect(),
        hero: None,
        sections: vec![],
    };
    let mut skipped = vec![];

    for (i, mut value) in shared.sections.into_iter().enumerate() {
        let title = serde_json::from_value(value["title"].clone()).ok().filter(label_ok);
        if let Some(fields) = value.as_object_mut() {
            fields.insert("id".into(), json!(format!("section.{}", Uuid::new_v4().simple())));
        }
        let section = serde_json::from_value::<HomeSection>(value).ok()
            .filter(|s| label_ok(&s.title) && tab.sections.len() < MAX_SECTIONS);

        let reason = match &section {
            Some(s) => skip_reason(s, &shared.extensions, available),
            None => Some(SkipReason::Unsupported),
        };
        match (section, reason) {
            (Some(section), None) => {
                if shared.hero == Some(i) && matches!(section.source, SectionSource::Search { .. }) {
                    tab.hero = Some(section.id.clone());
                }
                tab.sections.push(section);
            }
            (_, reason) => skipped.push(SkippedSection { title, reason: reason.unwrap_or(SkipReason::Unsupported) }),
        }
    }
    Ok(TabPreview { tab, skipped })
}

fn skip_reason(
    section: &HomeSection,
    named: &BTreeMap<String, SharedExtension>,
    available: &Available,
) -> Option<SkipReason> {
    if let SectionSource::Search { query: DiscoverQuery::Tracker { tracker, .. } } = &section.source {
        return (!(available.tracker)(tracker)).then_some(SkipReason::Unsupported);
    }

    let id = extension_of(section)?;
    let installed = (available.extension)(id);
    let shared = named.get(id);
    if !available.adult && installed.as_ref().or(shared).is_some_and(|e| e.nsfw) {
        return Some(SkipReason::Adult);
    }
    if installed.is_some() {
        return None;
    }
    let name = shared.map_or(id, |e| e.name.as_str());
    Some(SkipReason::MissingExtension { name: name.chars().take(MAX_LABEL).collect() })
}

fn read(text: &str) -> Option<Vec<u8>> {
    if let Some((_, code)) = text.split_once(PREFIX) {
        return unpack(code);
    }
    match (text.find('{'), text.rfind('}')) {
        (Some(start), Some(end)) if start < end && end - start < MAX_JSON => Some(text.as_bytes()[start..=end].to_vec()),
        _ => unpack(text),
    }
}

/// The code is the first word, unless something broke it into lines.
fn unpack(code: &str) -> Option<Vec<u8>> {
    let is_code = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/');
    let word: String = code.trim_start().chars().take_while(is_code).collect();
    let joined: String = code.chars().filter(|c| !c.is_whitespace()).take_while(is_code).collect();

    [word, joined].iter().find_map(|code| {
        let packed = STANDARD_NO_PAD.decode(code).ok()?;
        decompress_to_vec_zlib_with_limit(&packed, MAX_JSON).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::defaults::default_layout;

    fn ext(id: &str) -> Option<SharedExtension> {
        match id {
            "weebcentral" => Some(SharedExtension { name: "Weeb Central".into(), nsfw: false }),
            "spicy" => Some(SharedExtension { name: "Spicy".into(), nsfw: true }),
            _ => None,
        }
    }

    fn open(text: &str, adult: bool, extension: &dyn Fn(&str) -> Option<SharedExtension>) -> CoreResult<TabPreview> {
        decode(text, &Available { extension, tracker: &|t| t == "anilist" || t == "mangabaka", adult })
    }

    fn section(id: &str, query: Value) -> Value {
        json!({ "id": id, "title": { "kind": "text", "text": id }, "layout": "ranked", "contentType": "manga",
                "source": { "kind": "search", "query": query } })
    }

    /// A tracker row, one of an extension with filters, and one of an adult extension.
    fn tab() -> HomeTab {
        serde_json::from_value(json!({
            "id": "tab.mine", "title": { "kind": "text", "text": "Romance 恋愛 ❤" }, "icon": "heart", "hero": "top",
            "sections": [
                section("top", json!({ "kind": "tracker", "tracker": "anilist", "contentType": "manga", "query": "love",
                                       "sort": "SCORE_DESC", "genre": "Romance", "format": "MANGA", "status": "ongoing", "tags": ["School"] })),
                section("site", json!({ "kind": "extension", "extension": "weebcentral", "query": "kiss",
                                        "filters": { "sort": "Popularity", "genre": ["Romance", "Drama"], "official": false, "none": null, "year": 2020 } })),
                section("adult", json!({ "kind": "extension", "extension": "spicy" })),
            ],
        })).unwrap()
    }

    /// Everything but the ids, which are new on purpose.
    fn without_ids(tab: &HomeTab) -> Value {
        let hero = tab.sections.iter().position(|s| Some(&s.id) == tab.hero.as_ref());
        let mut value = json!({ "tab": tab, "hero": hero });
        value["tab"].as_object_mut().unwrap().retain(|k, _| k != "id" && k != "hero");
        for s in value["tab"]["sections"].as_array_mut().unwrap() {
            s.as_object_mut().unwrap().remove("id");
        }
        value
    }

    fn error(result: CoreResult<TabPreview>) -> String {
        result.err().map(|e| e.to_string()).unwrap_or_default()
    }

    #[test]
    fn keeps_everything() {
        for tab in default_layout().tabs.into_iter().chain([tab()]) {
            let code = encode(&tab, &ext).unwrap();
            let preview = open(&code, true, &ext).unwrap();
            assert!(preview.skipped.is_empty());
            assert_eq!(without_ids(&preview.tab), without_ids(&tab));
            assert!(preview.tab.id != tab.id && preview.tab.sections.iter().all(|s| tab.sections.iter().all(|t| t.id != s.id)));
            // A Discord message.
            assert!(code.len() < 2000, "{} characters", code.len());
        }
    }

    #[test]
    fn survives_being_pasted() {
        let code = encode(&tab(), &ext).unwrap();
        let bare = code.strip_prefix(PREFIX).unwrap();
        let lines = code.as_bytes().chunks(60).map(|l| std::str::from_utf8(l).unwrap()).collect::<Vec<_>>();
        let json = String::from_utf8(read(&code).unwrap()).unwrap();
        for text in [
            format!("  {code}\n"), format!("my tab: `{code}`, enjoy!"), format!("```\n{code}\n```"), format!("{code} check it out"),
            bare.to_string(), lines.join("\n"), lines.join("\r\n  "), json.clone(), format!("```json\n{json}\n```"),
        ] {
            let preview = open(&text, true, &ext).unwrap_or_else(|e| panic!("{e}: {text}"));
            assert_eq!(without_ids(&preview.tab), without_ids(&tab()));
        }
    }

    #[test]
    fn says_what_it_cannot_add() {
        let code = encode(&tab(), &ext).unwrap();

        let none = open(&code, true, &|_| None).unwrap();
        assert_eq!(none.tab.sections.len(), 1);
        assert_eq!(none.skipped.iter().map(|s| s.reason.clone()).collect::<Vec<_>>(), [
            SkipReason::MissingExtension { name: "Weeb Central".into() }, SkipReason::MissingExtension { name: "Spicy".into() },
        ]);

        // Adult ones are left out whether or not the extension is there.
        for installed in [&ext as &dyn Fn(&str) -> Option<SharedExtension>, &|id| ext(id).filter(|e| !e.nsfw)] {
            let preview = open(&code, false, installed).unwrap();
            assert_eq!(preview.tab.sections.len(), 2);
            assert_eq!(preview.skipped.iter().map(|s| s.reason.clone()).collect::<Vec<_>>(), [SkipReason::Adult]);
        }
    }

    #[test]
    fn skips_what_it_does_not_know() {
        let tracker = json!({ "kind": "tracker", "tracker": "anilist", "contentType": "anime" });
        let mut strange = section("b", tracker.clone());
        strange["layout"] = json!("hologram");
        let text = json!({ "v": 1, "title": { "kind": "text", "text": "T" }, "icon": "tv", "hero": 0, "new": true, "sections": [
            { "title": { "kind": "text", "text": "a" }, "layout": "carousel", "source": { "kind": "builtin", "builtin": { "type": "horoscope" } } },
            strange, section("c", json!({ "kind": "tracker", "tracker": "other", "contentType": "anime" })), 7, section("d", tracker.clone()),
        ] });
        let preview = open(&text.to_string(), true, &ext).unwrap();
        assert_eq!(preview.tab.sections.len(), 1);
        assert_eq!(preview.tab.hero, None);
        assert!(preview.skipped.len() == 4 && preview.skipped.iter().all(|s| s.reason == SkipReason::Unsupported));

        let many = json!({ "v": 1, "title": { "kind": "text", "text": "T" }, "sections": vec![section("x", tracker); MAX_SECTIONS + 2] });
        let preview = open(&many.to_string(), true, &ext).unwrap();
        assert_eq!((preview.tab.sections.len(), preview.skipped.len()), (MAX_SECTIONS, 2));
    }

    #[test]
    fn hidden_sections_stay_out() {
        let mut tab = tab();
        tab.sections[0].hidden = true;
        tab.sections[1].hidden = true;
        let preview = open(&encode(&tab, &ext).unwrap(), true, &ext).unwrap();
        // The first one feeds the hero.
        assert_eq!(preview.tab.sections.iter().map(|s| s.hidden).collect::<Vec<_>>(), [true, false]);
        assert_eq!(preview.tab.hero.as_ref(), Some(&preview.tab.sections[0].id));

        tab.hero = None;
        let text = String::from_utf8(read(&encode(&tab, &ext).unwrap()).unwrap()).unwrap();
        assert!(!text.contains("weebcentral") && !text.contains("love"));
    }

    #[test]
    fn rejects_the_rest() {
        let code = encode(&tab(), &ext).unwrap();
        for i in PREFIX.len()..code.len() {
            let mut changed = code.clone();
            changed.replace_range(i..=i, if &code[i..=i] == "A" { "B" } else { "A" });
            assert!(open(&changed, true, &ext).is_err(), "character {i}");
            assert!(open(&code[..i], true, &ext).is_err(), "cut at {i}");
        }

        let bomb = format!("{PREFIX}{}", STANDARD_NO_PAD.encode(compress_to_vec_zlib(&vec![b' '; 50_000_000], 6)));
        let blank = json!({ "v": 1, "title": { "kind": "text", "text": "  " }, "sections": [] }).to_string();
        for text in ["", "hello", "hoshi-tab:", "{}", "{\"tabs\":[]}", "}{", "[1]", "❤️{", &bomb, &blank, &"[".repeat(100_000)] {
            assert!(error(open(text, true, &ext)).contains("invalid_tab_code"));
        }
        let newer = json!({ "v": 2, "whatever": [] }).to_string();
        assert!(error(open(&newer, true, &ext)).contains("newer_tab_code"));
    }
}
