//! What was watched and read, and where Continue goes from there.

mod common;

use hoshi_core::content::repositories::content::ContentRepository;
use hoshi_core::progress::repository::ProgressRepository;
use hoshi_core::progress::service::ProgressService;
use hoshi_core::progress::types::{AnimeProgress, ContinueItem, UpdateAnimeProgressBody};
use sqlx::SqlitePool;

use common::{library, sql};

const LENGTH: i32 = 1400;

async fn watch(pool: &SqlitePool, cid: &str, episode: i32, at: i32) {
    ProgressRepository::upsert_anime(pool, 1, &UpdateAnimeProgressBody {
        cid: cid.into(),
        episode,
        timestamp_seconds: at,
        episode_duration_seconds: Some(LENGTH),
        completed: Some(at >= LENGTH * 9 / 10),
        extension: None,
    }).await.unwrap();
}

/// Moves what was last saved for a title to another moment.
async fn when(pool: &SqlitePool, cid: &str, time: i64) {
    sql(pool, &format!("UPDATE AnimeProgress SET last_accessed = {time} WHERE cid = '{cid}'")).await;
}

async fn episodes(pool: &SqlitePool, cid: &str, count: i32) {
    for n in 1..=count {
        sql(pool, &format!("INSERT INTO content_units (cid, unit_number, type, created_at) VALUES ('{cid}', {n}, 'episode', 0)")).await;
    }
}

async fn about(pool: &SqlitePool, cid: &str, total: &str, status: &str) {
    sqlx::query("INSERT INTO metadata (cid, source_name, title, eps_or_chapters, status, created_at, updated_at) VALUES (?1, 'anilist', ?1, ?2, ?3, 0, 0)")
        .bind(cid).bind(total).bind(status).execute(pool).await.unwrap();
}

async fn progress(pool: &SqlitePool, cid: &str) -> Vec<AnimeProgress> {
    ProgressRepository::get_progress_for_cid(pool, 1, cid).await.unwrap().0
}

async fn cards(pool: &SqlitePool, limit: usize) -> Vec<ContinueItem> {
    ProgressService::continue_items(pool, 1, limit).await.unwrap()
}

#[tokio::test]
async fn a_finished_episode_stays_finished() {
    let pool = library("progress_rewatch", &[("a", "anime")]).await;
    episodes(&pool, "a", 12).await;
    watch(&pool, "a", 3, 1390).await;
    assert_eq!(cards(&pool, 20).await[0].episode, Some(4));

    watch(&pool, "a", 3, 200).await;
    let saved = &progress(&pool, "a").await[0];
    assert!(saved.completed);
    // Watching it again: Continue goes on with it, not with the next one.
    let card = &cards(&pool, 20).await[0];
    assert_eq!((card.episode, card.timestamp_seconds), (Some(3), Some(200)));
}

#[tokio::test]
async fn one_card_per_title() {
    let pool = library("progress_same_second", &[("a", "anime")]).await;
    episodes(&pool, "a", 12).await;
    watch(&pool, "a", 4, 1390).await;
    watch(&pool, "a", 5, 20).await;
    when(&pool, "a", 1000).await;
    let cards = cards(&pool, 20).await;
    assert_eq!(cards.iter().map(|c| c.episode).collect::<Vec<_>>(), [Some(5)]);
}

#[tokio::test]
async fn finished_titles_leave_their_place() {
    let pool = library("progress_places", &[("old", "anime"), ("f1", "anime"), ("f2", "anime"), ("f3", "anime"), ("m", "manga")]).await;
    watch(&pool, "old", 2, 300).await;
    when(&pool, "old", 10).await;
    for (i, cid) in ["f1", "f2", "f3"].into_iter().enumerate() {
        episodes(&pool, cid, 1).await;
        watch(&pool, cid, 1, 1390).await;
        when(&pool, cid, 100 + i as i64).await;
    }
    sql(&pool, "INSERT INTO ChapterProgress (user_id, cid, chapter, last_accessed) VALUES (1, 'm', 1, 500)").await;
    let cards = cards(&pool, 1).await;
    assert_eq!(cards.iter().map(|c| c.cid.as_str()).collect::<Vec<_>>(), ["m", "old"]);
}

#[tokio::test]
async fn next_episode_without_an_episode_list() {
    let pool = library("progress_no_list", &[("more", "anime"), ("last", "anime"), ("airing", "anime"), ("movie", "anime")]).await;
    about(&pool, "more", "24", "\"completed\"").await;
    about(&pool, "last", "3", "\"completed\"").await;
    about(&pool, "airing", "null", "\"ongoing\"").await;
    about(&pool, "movie", "null", "\"completed\"").await;
    for cid in ["more", "last", "airing", "movie"] {
        watch(&pool, cid, 3, 1390).await;
    }
    let mut left: Vec<_> = cards(&pool, 20).await.into_iter().map(|c| (c.cid, c.episode)).collect();
    left.sort();
    assert_eq!(left, [("airing".to_string(), Some(4)), ("more".to_string(), Some(4))]);
}

#[tokio::test]
async fn merging_keeps_what_was_watched_in_both() {
    let pool = library("progress_merge", &[("a", "anime"), ("b", "anime")]).await;
    watch(&pool, "a", 1, 1390).await;
    watch(&pool, "a", 2, 100).await;
    watch(&pool, "a", 4, 1390).await;
    when(&pool, "a", 10).await;
    watch(&pool, "b", 2, 1390).await;
    watch(&pool, "b", 3, 900).await;
    watch(&pool, "b", 4, 50).await;
    when(&pool, "b", 20).await;
    for cid in ["a", "b"] {
        for (chapter, done) in [(1.0, cid == "b"), (10.5, cid == "a")] {
            sql(&pool, &format!("INSERT INTO ChapterProgress (user_id, cid, chapter, completed) VALUES (1, '{cid}', {chapter}, {done})")).await;
        }
    }
    ContentRepository::merge(&pool, "a", "b").await.unwrap();
    let left: Vec<_> = progress(&pool, "a").await.into_iter().map(|p| (p.episode, p.timestamp_seconds, p.completed)).collect();
    assert_eq!(left, [(1, 1390, true), (2, 1390, true), (3, 900, false), (4, 50, true)]);
    let chapters = ProgressRepository::get_progress_for_cid(&pool, 1, "a").await.unwrap().1;
    assert_eq!(chapters.iter().map(|c| (c.chapter, c.completed)).collect::<Vec<_>>(), [(1.0, true), (10.5, true)]);
}
