use serde_json::Value;
use sqlx::SqlitePool;
use tracing::warn;

use crate::content::repositories::cache::CacheRepository;

/// Remembers what was already asked about an entry, so opening it again doesn't ask again.
pub struct Lookups;

impl Lookups {
    pub const AFTER_ERROR: i64 = 10 * 60;
    pub const ACTIVE: i64 = 24 * 60 * 60;
    pub const FINISHED: i64 = 30 * 24 * 60 * 60;

    const KIND: &'static str = "lookup";

    fn key(what: &str, cid: &str) -> String {
        format!("lookup:{what}:{cid}")
    }

    pub async fn is_due(pool: &SqlitePool, what: &str, cid: &str) -> bool {
        !matches!(CacheRepository::get(pool, &Self::key(what, cid)).await, Ok(Some(_)))
    }

    /// Not due again for `seconds`.
    pub async fn done(pool: &SqlitePool, what: &str, cid: &str, seconds: i64) {
        if let Err(e) = CacheRepository::set(pool, &Self::key(what, cid), cid, Self::KIND, &Value::Bool(true), seconds).await {
            warn!(cid = %cid, what, error = ?e, "Failed to remember a lookup");
        }
    }

    pub async fn forget(pool: &SqlitePool, cid: &str) {
        if let Err(e) = CacheRepository::delete_by_type(pool, cid, Self::KIND).await {
            warn!(cid = %cid, error = ?e, "Failed to forget an entry's lookups");
        }
    }
}
