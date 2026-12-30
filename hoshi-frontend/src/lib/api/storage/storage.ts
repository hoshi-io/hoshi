import { call } from "@/api/client";
import type { CacheEntry, ClearCacheResponse, DeleteCacheEntryResponse, StorageStats } from "./types";

export const storageApi = {
    getStats(): Promise<StorageStats> {
        return call<StorageStats>({
            tauri: { cmd: "get_storage_stats", args: {} },
        });
    },

    /** Every cached torrent with its files, state and last-used time. */
    listCache(): Promise<CacheEntry[]> {
        return call<CacheEntry[]>({
            tauri: { cmd: "list_storage_cache", args: {} },
        });
    },

    /** Fails if the entry is currently being streamed. */
    deleteCacheEntry(key: string): Promise<DeleteCacheEntryResponse> {
        return call<DeleteCacheEntryResponse>({
            tauri: { cmd: "delete_storage_cache_entry", args: { key } },
        });
    },

    /** Deletes everything that isn't currently being streamed. */
    clearCache(): Promise<ClearCacheResponse> {
        return call<ClearCacheResponse>({
            tauri: { cmd: "clear_storage_cache", args: {} },
        });
    },

    /** Absolute path of the cache folder (for "open in file manager"). */
    getCacheDir(): Promise<string> {
        return call<{ path: string }>({
            tauri: { cmd: "get_storage_cache_dir", args: {} },
        }).then(res => res.path);
    },
};
