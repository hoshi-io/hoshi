import type { CacheEntry, StorageStats } from "@/api/storage/types";
import { storageApi } from "@/api/storage/storage";
import { i18n } from "@/stores/i18n.svelte.js";
import { openPath } from "@tauri-apps/plugin-opener";

export const GIB = 1024 ** 3;

export const t = (key: string, params?: Record<string, unknown>) =>
    i18n.t(`settings.storage_section.${key}`, params as Record<string, string | number>);

export function formatBytes(bytes: number): string {
    if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
    const units = ["B", "KB", "MB", "GB", "TB"];
    const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
    const value = bytes / 1024 ** i;
    return `${value >= 100 || i === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[i]}`;
}

export const bytesToGib = (b: number) => Math.round((b / GIB) * 100) / 100;

export const formatDate = (ms: number) => (ms > 0 ? new Date(ms).toLocaleDateString(undefined, { dateStyle: "medium" }) : "—");

/** Preset options, plus the saved value if it isn't one of them, so a value set elsewhere still shows. */
export function withCurrent(presets: number[], current: number, label: (n: number) => string) {
    const values = presets.includes(current) ? presets : [...presets, current].sort((a, b) => a - b);
    return values.map((v) => ({ value: String(v), label: label(v) }));
}

export const TTL_PRESETS = [0, 3600, 6 * 3600, 86400, 3 * 86400, 7 * 86400, 30 * 86400];

export function ttlLabel(seconds: number): string {
    if (seconds === 0) return t("ttl_none");
    if (seconds % 86400 === 0) return t("ttl_days", { num: seconds / 86400 });
    if (seconds % 3600 === 0) return t("ttl_hours", { num: seconds / 3600 });
    return t("ttl_minutes", { num: Math.max(1, Math.round(seconds / 60)) });
}

export const stateLabel = (state: CacheEntry["state"]) => t(`state_${state}`);

export function stateClass(state: CacheEntry["state"]): string {
    switch (state) {
        case "active": return "bg-primary/15 text-primary";
        case "seeding": return "bg-emerald-500/15 text-emerald-500";
        default: return "bg-muted text-muted-foreground";
    }
}

/** Cache stats and entries, deleting and clearing them. */
export class StorageState {
    stats = $state<StorageStats | null>(null);
    entries = $state<CacheEntry[]>([]);
    loading = $state(false);
    loadFailed = $state(false);
    actionFailed = $state(false);
    busyKey = $state<string | null>(null);
    clearing = $state(false);
    confirmClear = $state(false);
    expanded = $state<Record<string, boolean>>({});
    sortedEntries = $derived([...this.entries].sort((a, b) => b.lastUsedMs - a.lastUsedMs));

    private confirmTimer: ReturnType<typeof setTimeout> | null = null;

    usedPct(maxBytes: number): number {
        return this.stats && maxBytes > 0 ? Math.min(100, (this.stats.cache.usedBytes / maxBytes) * 100) : 0;
    }

    refresh = async () => {
        this.loading = true;
        try {
            const [s, list] = await Promise.all([storageApi.getStats(), storageApi.listCache()]);
            this.stats = s;
            this.entries = list;
            this.loadFailed = false;
        } catch (e) {
            console.error("Failed to load storage", e);
            this.loadFailed = true;
        } finally {
            this.loading = false;
        }
    };

    /** Only the numbers, for when a saved chapter comes or goes. */
    refreshStats = async () => {
        try {
            this.stats = await storageApi.getStats();
        } catch (e) {
            console.error("Failed to load storage stats", e);
        }
    };

    deleteEntry = async (key: string) => {
        this.busyKey = key;
        this.actionFailed = false;
        try {
            await storageApi.deleteCacheEntry(key);
        } catch (e) {
            console.error("Failed to delete cache entry", e);
            this.actionFailed = true;
        } finally {
            this.busyKey = null;
            await this.refresh();
        }
    };

    /** First press arms the button for 3s, the second one clears. */
    clear = async () => {
        if (!this.confirmClear) {
            this.confirmClear = true;
            if (this.confirmTimer) clearTimeout(this.confirmTimer);
            this.confirmTimer = setTimeout(() => (this.confirmClear = false), 3000);
            return;
        }
        if (this.confirmTimer) clearTimeout(this.confirmTimer);
        this.confirmClear = false;
        this.clearing = true;
        this.actionFailed = false;
        try {
            await storageApi.clearCache();
        } catch (e) {
            console.error("Failed to clear cache", e);
            this.actionFailed = true;
        } finally {
            this.clearing = false;
            await this.refresh();
        }
    };

    openFolder = async () => {
        try {
            await openPath(await storageApi.getCacheDir());
        } catch (e) {
            console.error("Failed to open cache folder", e);
        }
    };

    toggleExpanded = (key: string) => {
        this.expanded[key] = !this.expanded[key];
    };

    destroy() {
        if (this.confirmTimer) clearTimeout(this.confirmTimer);
    }
}
