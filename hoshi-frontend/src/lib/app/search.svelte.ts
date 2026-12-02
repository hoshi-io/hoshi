import type { ContentType } from "@/api/content/types";
import { normalizeFullContent, normalizeTrackerMedia, normalizeExtensionResult } from "@/utils/normalize";
import type { NormalizedCard } from "@/utils/normalize";
import { contentApi } from "@/api/content/content";
import { extensions } from "@/stores/extensions.svelte.js";
import { appConfig } from "@/stores/config.svelte.js";
import type { CoreError } from "@/api/client";
import type { DiscoverQuery } from "@/api/home/types";

/** Home sections store generic statuses; the search filters use each tracker's own values. */
const STATUS_BY_TRACKER: Record<string, Record<string, string>> = {
    anilist: { ongoing: "RELEASING", upcoming: "NOT_YET_RELEASED", completed: "FINISHED" },
    mangabaka: { ongoing: "releasing", upcoming: "upcoming", completed: "completed" },
    mangaupdates: { completed: "completed" },
};

/** Trackers that only cover some content types; the rest cover all of them. */
const TRACKER_TYPES: Record<string, ContentType[]> = {
    simkl: ["anime"],
    mangabaka: ["manga", "novel"],
    mangaupdates: ["manga", "novel"],
};

class SearchState {
    query = $state("");
    contentType = $state<ContentType>("anime");
    searchMode = $state<"tracker" | "extension">("tracker");

    availableExtensions = $derived(
        extensions.installed.filter(ext =>
            ext.ext_type === this.contentType &&
            (!ext.nsfw || !!appConfig.data?.general?.showAdultContent))
    );

    hasSearched = $state(false);
    error = $state<CoreError | null>(null);

    selectedExtension = $state<string>("");
    page = $state<number>(1);

    status = $state<string>("");
    genre = $state<string>("");
    format = $state<string>("");
    nsfw = $state<boolean>(false);
    tags = $state<string[]>([]);
    sort = $state<string>("");
    tracker = $state<"anilist" | "mal" | "kitsu" | "simkl" | "shikimori" | "mangabaka" | "mangaupdates">("anilist");

    extFilterValues = $state<Record<string, any>>({});

    availableTags = $state<{ name: string; category?: string | null; description?: string | null; isAdult: boolean }[]>([]);
    private tagsLoadedFor = "";

    async loadTags() {
        if (this.tagsLoadedFor === this.tracker) return;
        const tracker = this.tracker;
        try {
            const tags = await contentApi.getTags(tracker);
            if (tracker !== this.tracker) return;
            this.availableTags = tags ?? [];
            this.tagsLoadedFor = tracker;
        } catch (e) {
            console.warn("Could not load tags", e);
            this.availableTags = [];
        }
    }

    results = $state<NormalizedCard[]>([]);

    isLoading = $state(false);

    private searchToken = 0;

    displayResults = $derived(this.results);

    hasMore = $state(true);

    nextPage() {
        const isTrending =
            this.searchMode === "tracker" &&
            !this.query.trim() &&
            !this.sort &&
            !this.status &&
            !this.genre &&
            !this.format &&
            !this.nsfw &&
            this.tags.length === 0;

        if (isTrending) return;

        this.page += 1;

        if (this.searchMode === "tracker") {
            this.search();
        } else {
            this.extensionSearch();
        }
    }

    /**
     * Switches type and, in extension mode, the extension with it, before any
     * search runs: an effect would fix the extension only after the search had
     * already gone out to the previous type's extension.
     */
    setContentType(type: ContentType) {
        this.contentType = type;
        this.fallbackTracker();
        if (this.searchMode !== "extension") return;
        const exts = this.availableExtensions;
        if (exts.some(e => e.id === this.selectedExtension)) return;
        if (exts.length > 0) {
            this.selectExtension(exts[0].id);
        } else {
            this.selectExtension("");
            this.searchMode = "tracker";
        }
    }

    /** Filter values belong to one extension, so they're dropped on a switch. */
    selectExtension(extId: string) {
        if (this.selectedExtension !== extId) this.extFilterValues = {};
        this.selectedExtension = extId;
    }

    /** A tracker without this content type falls back to AniList. */
    private fallbackTracker() {
        if (TRACKER_TYPES[this.tracker]?.includes(this.contentType) === false) {
            this.tags = []; // tags belong to one tracker
            this.tracker = "anilist";
        }
    }

    updateContentType(type: ContentType) {
        this.contentType = type;
        this.fallbackTracker();
        this.results = [];
        this.page = 1;
        this.format = "";
        this.sort = "";
        this.hasMore = true;
        this.search();
    }

    /** Preselects an extension; the search page runs it on mount. */
    openExtension(extId: string, type: ContentType) {
        this.contentType = type;
        this.searchMode = "extension";
        this.selectedExtension = extId;
        this.query = "";
        this.clearFilters();
        this.results = [];
        this.page = 1;
        this.hasMore = true;
        this.hasSearched = false;
    }

    /** Preloads a home section's search; the search page runs it on mount. */
    openQuery(q: DiscoverQuery) {
        if (q.kind === "extension") {
            const type = extensions.installed.find(e => e.id === q.extension)?.ext_type;
            this.openExtension(q.extension, (type === "manga" || type === "novel" ? type : "anime") as ContentType);
            this.query = q.query ?? "";
            this.extFilterValues = { ...(q.filters ?? {}) };
            return;
        }

        this.contentType = q.contentType;
        this.searchMode = "tracker";
        this.tracker = q.tracker as typeof this.tracker;
        this.query = q.query ?? "";
        this.clearFilters();
        this.sort = q.sort ?? "";
        this.genre = q.genre ?? "";
        this.format = q.format ?? "";
        this.status = q.status ? (STATUS_BY_TRACKER[q.tracker]?.[q.status] ?? q.status) : "";
        this.tags = [...(q.tags ?? [])];
        this.nsfw = false;
        this.results = [];
        this.page = 1;
        this.hasMore = true;
        this.hasSearched = false;
    }

    clearFilters() {
        this.sort = "";
        this.status = "";
        this.genre = "";
        this.format = "";
        this.tags = [];
        this.extFilterValues = {};
    }

    async search() {
        const token = ++this.searchToken;
        this.isLoading = true;
        this.error = null;

        if (this.page === 1) {
            this.results = [];
            this.hasMore = true;
        }

        if (!this.query.trim() && !this.sort && !this.status && !this.genre && !this.format && !this.nsfw && this.tags.length === 0) {
            try {
                const res = await contentApi.getTrending(this.contentType, this.tracker);
                if (token !== this.searchToken) return; // a newer search has since started, drop this

                this.results = (res || []).map(normalizeFullContent);
            } catch (e) {
                if (token !== this.searchToken) return;
                this.error = e as CoreError;
            } finally {
                if (token === this.searchToken) this.isLoading = false;
            }
            return;
        }

        try {
            const res = await contentApi.search({
                type: this.contentType,
                nsfw: this.nsfw,
                status: this.status || undefined,
                query: this.query || undefined,
                limit: 16,
                offset: (this.page - 1) * 16,
                genre: this.genre || undefined,
                format: this.format || undefined,
                sort: this.sort || undefined,
                tracker: this.tracker,
                tags: this.tags.length > 0 ? this.tags : undefined,
            });

            if (token !== this.searchToken) return; // a newer search has since started, drop this

            const normalized = res.data.map(item =>
                normalizeTrackerMedia(item, this.tracker)
            );

            if (normalized.length < 16) {
                this.hasMore = false;
            }

            const unique = Array.from(
                new Map(normalized.map(item => [item.key, item])).values()
            );

            if (this.page === 1) {
                this.results = unique;
            } else {
                const existingIds = new Set(this.results.map(i => i.key));

                this.results = [
                    ...this.results,
                    ...unique.filter(i => !existingIds.has(i.key))
                ];
            }

            this.hasSearched = true;
        } catch (e) {
            if (token !== this.searchToken) return;
            this.error = e as CoreError;
            console.error(e);
        } finally {
            if (token === this.searchToken) this.isLoading = false;
        }
    }

    async extensionSearch() {
        const token = ++this.searchToken;
        this.isLoading = true;
        this.error = null;

        if (this.page === 1) {
            this.results = [];
            this.hasMore = true;
        }

        try {
            const cleanedFilters = Object.fromEntries(
                Object.entries(this.extFilterValues).filter(([_, v]) => {
                    if (Array.isArray(v)) return v.length > 0;
                    if (typeof v === "string") return v.trim() !== "";
                    return v !== null && v !== undefined && v !== false;
                })
            );

            // Read before the await: the selection may change while the request runs.
            const extId = this.selectedExtension;
            const type = this.contentType;
            const page = this.page;
            const res = await contentApi.searchExtension(extId, this.query, cleanedFilters, page);

            if (token !== this.searchToken) return; // a newer search has since started, drop this

            if (!res || res.length === 0) {
                this.hasMore = false;
            }

            const normalized = (res ?? []).map(item =>
                normalizeExtensionResult(item, extId, type)
            );

            if (page === 1) {
                this.results = normalized;
            } else {
                const existingIds = new Set(this.results.map(i => i.key));
                this.results = [...this.results, ...normalized.filter(i => !existingIds.has(i.key))];
            }

            this.hasSearched = true;
        } catch (e) {
            if (token !== this.searchToken) return;
            this.error = e as CoreError;
            console.error(e);
        } finally {
            if (token === this.searchToken) this.isLoading = false;
        }
    }
}

export const searchState = new SearchState();