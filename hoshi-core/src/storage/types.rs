use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageStats {
    pub free_bytes: u64,
    pub total_bytes: u64,
    pub cache: CacheStats,
    pub saved: SavedStats,
}

/// Chapters saved for offline reading, from every profile.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedStats {
    pub used_bytes: i64,
    pub item_count: i64,
    /// Part of `used_bytes` the asking profile doesn't have.
    pub other_profiles_bytes: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub used_bytes: u64,
    pub entry_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CacheEntryState {
    /// Being streamed right now. Cannot be deleted.
    Active,
    Seeding,
    Cached,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheFile {
    pub path: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheEntry {
    pub key: String,
    pub name: String,
    pub size_bytes: u64,
    pub last_used_ms: u64,
    pub state: CacheEntryState,
    pub files: Vec<CacheFile>,
    /// Shows and episodes this entry played (filled in by `StorageService::list_cache`).
    pub used_by: Vec<CacheUsage>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheUsage {
    pub cid: String,
    pub title: String,
    pub episodes: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheDeleteResult {
    pub freed_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheClearResult {
    pub removed: usize,
    pub skipped: usize,
    pub freed_bytes: u64,
}
