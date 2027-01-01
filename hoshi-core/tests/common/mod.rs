use std::path::Path;

use hoshi_core::db::DatabaseManager;
use hoshi_core::paths::AppPaths;
use sqlx::SqlitePool;

/// An empty database in the build folder, one per test.
pub async fn database(test: &str) -> SqlitePool {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    DatabaseManager::new(&AppPaths::from_base(dir)).await.unwrap().pool().clone()
}

/// With a profile (1) and those titles.
#[allow(dead_code)]
pub async fn library(test: &str, titles: &[(&str, &str)]) -> SqlitePool {
    let pool = database(test).await;
    sql(&pool, "INSERT INTO User (id, username) VALUES (1, 'test')").await;
    for (cid, kind) in titles {
        sql(&pool, &format!("INSERT INTO content (cid, type, nsfw, created_at, updated_at) VALUES ('{cid}', '{kind}', 0, 0, 0)")).await;
    }
    pool
}

#[allow(dead_code)]
pub async fn sql(pool: &SqlitePool, query: &str) {
    sqlx::query(query).execute(pool).await.unwrap();
}
