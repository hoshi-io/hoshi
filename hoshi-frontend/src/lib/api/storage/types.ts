export type CacheEntryState = "active" | "seeding" | "cached";

export interface CacheFile {
    path: string;
    size: number;
}

export interface CacheUsage {
    cid: string;
    title: string;
    episodes: number[];
}

export interface CacheEntry {
    key: string;
    name: string;
    sizeBytes: number;
    lastUsedMs: number;
    state: CacheEntryState;
    files: CacheFile[];
    /** Shows and episodes this entry played. */
    usedBy: CacheUsage[];
}

export interface StorageStats {
    /** Free space on the volume holding the app's data. */
    freeBytes: number;
    totalBytes: number;
    cache: {
        usedBytes: number;
        entryCount: number;
    };
}

export interface DeleteCacheEntryResponse {
    freedBytes: number;
}

export interface ClearCacheResponse {
    removed: number;
    /** Entries left alone (in use, or deletion failed). */
    skipped: number;
    freedBytes: number;
}
