//! What's saved stays saved.

mod common;

use hoshi_core::content::repositories::content::ContentRepository;
use hoshi_core::downloads::repository::DownloadRepository;
use hoshi_core::downloads::types::{DownloadItem, DownloadStatus, EpisodeToSave};
use sqlx::SqlitePool;

use common::{library, sql};

async fn add(pool: &SqlitePool, cid: &str, item: &str, status: &str) {
    sql(pool, &format!(
        "INSERT INTO download_items (cid, extension, item_id, number, title, folder, status, queued_at)
         VALUES ('{cid}', 'site', '{item}', 1, '', '{cid}', '{status}', 0)"
    )).await;
    sql(pool, "INSERT INTO download_owners SELECT MAX(id), 1, 0 FROM download_items").await;
}

async fn items(pool: &SqlitePool, cid: &str) -> Vec<DownloadItem> {
    DownloadRepository::items(pool, 1, cid).await.unwrap()
}

async fn save_episode(pool: &SqlitePool, site: &str, hash: &str) {
    let episode = EpisodeToSave { number: 1, title: String::new(), file_index: 0, file_path: "1.mkv".into(), size_bytes: 9 };
    DownloadRepository::enqueue_episodes(pool, 1, "a", site, "magnet:", hash, &[episode]).await.unwrap();
}

#[tokio::test]
async fn merging_keeps_the_saved_copy() {
    for (test, kept, gone) in [("downloads_merge_1", "done", "failed"), ("downloads_merge_2", "failed", "done")] {
        let pool = library(test, &[("a", "manga"), ("b", "manga")]).await;
        add(&pool, "a", "1", kept).await;
        add(&pool, "b", "1", gone).await;
        add(&pool, "b", "2", "queued").await;
        ContentRepository::merge(&pool, "a", "b").await.unwrap();
        let left: Vec<_> = items(&pool, "a").await.into_iter().map(|i| (i.item_id, i.status)).collect();
        assert_eq!(left.len(), 2);
        assert!(left.contains(&("1".to_string(), DownloadStatus::Done)), "{left:?}");
    }
}

#[tokio::test]
async fn an_episode_is_saved_once() {
    let pool = library("downloads_once", &[("a", "anime")]).await;
    save_episode(&pool, "one", "aa").await;
    save_episode(&pool, "one", "aa").await;
    assert_eq!(items(&pool, "a").await.len(), 1);
    // The same torrent found in another site, and another torrent.
    save_episode(&pool, "two", "aa").await;
    save_episode(&pool, "two", "bb").await;
    assert_eq!(items(&pool, "a").await.len(), 1);

    sql(&pool, "UPDATE download_items SET status = 'done'").await;
    save_episode(&pool, "one", "aa").await;
    let left = items(&pool, "a").await;
    assert_eq!((left.len(), left[0].status), (1, DownloadStatus::Done));
}

#[tokio::test]
async fn episodes_are_not_opened_as_chapters() {
    let pool = library("downloads_kinds", &[("a", "anime")]).await;
    save_episode(&pool, "site", "aa").await;
    sql(&pool, "UPDATE download_items SET status = 'done'").await;
    // Opening it as one would find no pages and mark it as broken.
    assert!(DownloadRepository::find_saved(&pool, "a", "site", 1.0, None).await.unwrap().is_none());
}
