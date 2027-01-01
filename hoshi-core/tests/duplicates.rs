//! One title is one entry, whichever trackers mention it, in whatever order.

mod common;

use std::collections::{HashMap, HashSet};

use hoshi_core::content::models::ContentType;
use hoshi_core::content::repositories::content::ContentRepository;
use hoshi_core::content::services::duplicates::DuplicateService;
use hoshi_core::content::services::enrichment::EnrichmentService;
use hoshi_core::content::services::import::ImportService;
use hoshi_core::tracker::provider::TrackerMedia;
use hoshi_core::tracker::repository::TrackerRepository;
use sqlx::SqlitePool;

use common::database;

type Record = (&'static str, TrackerMedia);

fn record(tracker: &'static str, kind: ContentType, id: String, others: &[(&str, String)]) -> Record {
    (tracker, TrackerMedia {
        tracker_id: id,
        title: "Title".into(),
        content_type: kind,
        cross_ids: others.iter().map(|(t, id)| (t.to_string(), id.clone())).collect(),
        ..Default::default()
    })
}

async fn import(pool: &SqlitePool, (tracker, media): &Record) -> String {
    ImportService::ensure_imported(pool, tracker, &[media]).await.unwrap().remove(&media.tracker_id).unwrap()
}

async fn current(pool: &SqlitePool, cid: &str) -> String {
    ContentRepository::current_cid(pool, cid).await.unwrap()
}

async fn entries(pool: &SqlitePool) -> i64 {
    sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM content").fetch_one(pool).await.unwrap().0
}

fn orders(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    orders(n - 1).into_iter()
        .flat_map(|o| (0..n).map(move |at| { let mut o = o.clone(); o.insert(at, n - 1); o }))
        .collect()
}

/// A manga as each tracker's lists give it, with the ids written the way each one does.
fn manga(n: usize) -> Vec<Record> {
    let n = 1000 + n;
    vec![
        record("anilist", ContentType::Manga, format!("{n}"), &[("mal", format!("manga:{n}"))]),
        record("mal", ContentType::Manga, format!("manga:{n}"), &[]),
        // Its MangaUpdates number is from before they changed them.
        record("kitsu", ContentType::Manga, format!("manga:{n}"), &[("mal", format!("{n}")), ("mangaupdates", "80345".into())]),
        record("mangaupdates", ContentType::Manga, format!("a{n}z"), &[]),
        record("mangabaka", ContentType::Manga, format!("{n}"), &[
            ("anilist", format!("{n}")), ("mal", format!("manga:{n}")), ("mangaupdates", format!("0a{n}z")),
        ]),
    ]
}

#[tokio::test]
async fn one_entry_in_any_order() {
    let pool = database("one_entry_in_any_order").await;
    for (n, order) in orders(5).into_iter().enumerate() {
        let (records, before) = (manga(n), entries(&pool).await);
        let mut cids = Vec::new();
        for i in &order {
            cids.push(import(&pool, &records[*i]).await);
        }
        assert_eq!(entries(&pool).await - before, 1, "order {order:?}");
        // Whatever a page or a cached list still has leads to it.
        let mut left = HashSet::new();
        for cid in &cids {
            left.insert(current(&pool, cid).await);
        }
        assert_eq!(left.len(), 1, "order {order:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn one_entry_at_the_same_time() {
    let pool = database("one_entry_at_the_same_time").await;
    for round in 0..20 {
        let before = entries(&pool).await;
        let tasks: Vec<_> = manga(round).into_iter()
            .map(|r| { let pool = pool.clone(); tokio::spawn(async move { import(&pool, &r).await }) })
            .collect();
        for task in tasks {
            task.await.unwrap();
        }
        assert_eq!(entries(&pool).await - before, 1);
    }
}

#[tokio::test]
async fn seasons_stay_apart() {
    let pool = database("seasons_stay_apart").await;
    for (n, order) in orders(4).into_iter().enumerate() {
        let (one, two) = (2 * n + 1, 2 * n + 2);
        let season = |i: usize| record("anilist", ContentType::Anime, format!("{i}"), &[("mal", format!("anime:{i}"))]);
        let records = [
            season(one),
            season(two),
            record("kitsu", ContentType::Anime, format!("anime:{one}"), &[("mal", format!("{one}"))]),
            // Right on AniList, but with the first season's MAL id.
            record("kitsu", ContentType::Anime, format!("anime:{two}"), &[("anilist", format!("{two}")), ("mal", format!("{one}"))]),
        ];
        for i in &order {
            import(&pool, &records[*i]).await;
        }
        let owner = |i: usize| { let pool = pool.clone(); async move {
            TrackerRepository::find_cid_by_tracker(&pool, "anilist", &i.to_string()).await.unwrap().unwrap()
        } };
        assert_ne!(owner(one).await, owner(two).await, "order {order:?}");
    }
}

#[tokio::test]
async fn saved_copies_are_joined() {
    let pool = database("saved_copies_are_joined").await;
    // From versions that saved them apart.
    for (cid, tracker, id) in [("a", "mal", "manga:7"), ("b", "shikimori", "manga:7"), ("c", "mangaupdates", "1w7hvo"), ("d", "mangaupdates", "01w7hvo")] {
        sqlx::query("INSERT INTO content (cid, type, nsfw, created_at, updated_at) VALUES (?, 'manga', 0, 0, 0)")
            .bind(cid).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO tracker_mappings (cid, tracker_name, tracker_id, created_at, updated_at) VALUES (?, ?, ?, 0, 0)")
            .bind(cid).bind(tracker).bind(id).execute(&pool).await.unwrap();
    }
    DuplicateService::join_known(&pool).await.unwrap();
    assert_eq!(entries(&pool).await, 2);
    assert_eq!(current(&pool, "a").await, current(&pool, "b").await);
    assert_eq!(current(&pool, "c").await, current(&pool, "d").await);
}

#[tokio::test]
async fn a_moved_id_still_leads_to_its_entry() {
    let pool = database("a_moved_id_still_leads_to_its_entry").await;
    let cid = import(&pool, &record("mangabaka", ContentType::Manga, "10".into(), &[])).await;
    TrackerRepository::follow_id(&pool, &cid, "mangabaka", "20").await.unwrap();
    for id in ["10", "20"] {
        assert_eq!(import(&pool, &record("mangabaka", ContentType::Manga, id.into(), &[])).await, cid);
    }
    assert_eq!(entries(&pool).await, 1);
}

#[test]
fn ids_are_written_one_way() {
    let clean = |tracker, id, kind| EnrichmentService::clean_id(tracker, id, &kind);
    let (anime, manga) = (ContentType::Anime, ContentType::Manga);
    assert_eq!(clean("mal", " 5 ", anime.clone()).as_deref(), Some("anime:5"));
    assert_eq!(clean("kitsu", "manga:5", manga.clone()).as_deref(), Some("manga:5"));
    assert_eq!(clean("mangaupdates", "01W7hvo", manga.clone()).as_deref(), Some("1w7hvo"));
    assert_eq!(clean("mangaupdates", "80345", manga.clone()), None);
    assert_eq!(clean("anilist", "not an id", anime.clone()), None);
    assert_eq!(clean("anilist", "0", anime.clone()), None);

    let ids = EnrichmentService::clean_ids(HashMap::from([("mal".to_string(), "5".to_string())]), &anime);
    assert_eq!(ids.get("shikimori").map(String::as_str), Some("anime:5"));
}
