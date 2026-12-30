import { page } from "$app/state";
import { afterNavigate, goto } from "$app/navigation";
import { tick, untrack } from "svelte";
import { toast } from "svelte-sonner";

import { contentApi } from "@/api/content/content";
import { primaryMetadata, type PlayResponse } from "@/api/content/types";
import { appConfig } from "@/stores/config.svelte.js";
import { progressApi } from "@/api/progress/progress";
import type { CoreError } from "@/api/client";
import {listStore} from "@/app/list.svelte";
import {invoke} from "@tauri-apps/api/core";
import { downloads } from "@/stores/downloads.svelte";
import { i18n } from "@/stores/i18n.svelte.js";
import { chapterHref, chapterNum, collapseByNumber, type ChapterLike } from "@/utils/chapterVariants";
import { fetchSavedChapters, isSavedOnly, savedChapterHref, savedDetailsHref } from "@/utils/savedChapters";

export type ChapterItem = ChapterLike;

/** Latest position save, awaited before reading positions back. */
let lastSave: Promise<unknown> = Promise.resolve();

export abstract class BaseReaderState {

    cid           = $derived((page.params as Record<string, string>).cid           ?? "");
    extension     = $derived((page.params as Record<string, string>).extension     ?? "");
    chapterNumber = $derived(Number((page.params as Record<string, string>).number ?? 0));
    /** Pinned version (language/scanlator) of this chapter number; empty = let the source pick. */
    variantId     = $derived(page.url.searchParams.get("v") ?? "");
    /** Opened from "Downloaded": the list, Next and Prev only have saved chapters, from any extension. */
    savedOnly     = $derived(isSavedOnly(page.url));
    detailsHref   = $derived(this.savedOnly ? savedDetailsHref(this.cid) : `/c/${this.cid}`);

    isLoading    = $state(true);
    error        = $state<CoreError | null>(null);
    title        = $state("");
    chapterTitle = $state("");
    coverImage   = $state<string | null>(null);
    isNsfw       = $state(false);
    /** Every version the extension returned (or every saved one), sorted by number. */
    rawChapters  = $state<ChapterItem[]>([]);

    /** Same fallback as the backend: the pinned version, else the first one with this number. */
    currentChapter = $derived(
        this.rawChapters.find(c => this.isCurrentNumber(c) && c.id === this.variantId)
        ?? this.rawChapters.find(c => this.isCurrentNumber(c))
    );
    /** One chapter per number, preferring the current chapter's language/scanlator. */
    allChapters = $derived(collapseByNumber(this.rawChapters, this.currentChapter));

    private currentChapterIndex = $derived(
        this.allChapters.findIndex(c => chapterNum(c) === this.chapterNumber)
    );
    nextChapter = $derived(
        this.currentChapterIndex >= 0 ? this.allChapters[this.currentChapterIndex + 1] ?? null : null
    );
    prevChapter = $derived(
        this.currentChapterIndex > 0 ? this.allChapters[this.currentChapterIndex - 1] : null
    );

    protected abstract readonly baseRoute: string;

    /** Saved chapters name their extension: two of them can have the same number. */
    private isCurrentNumber(c: ChapterItem) {
        return chapterNum(c) === this.chapterNumber && (c.extension ?? this.extension) === this.extension;
    }

    chapterHref(ch: ChapterItem) {
        if (this.savedOnly) return savedChapterHref(this.baseRoute, this.cid, ch);
        return chapterHref(this.baseRoute, this.cid, this.extension, ch, this.rawChapters);
    }

    private hasUpdatedList     = $state(false);
    private hasMarkedCompleted = $state(false);

    showSettings = $state(false);
    abstract get isEmpty(): boolean;

    constructor() {
        $effect(() => {
            invoke('enter_fullscreen').catch((e) => console.error("Failed to enter fullscreen", e));

            return () => {
                invoke('exit_fullscreen').catch(() => {});
            };
        });

        $effect(() => {
            const flush = () => this.flushPosition();
            window.addEventListener("pagehide", flush);
            document.addEventListener("visibilitychange", flush);
            return () => {
                window.removeEventListener("pagehide", flush);
                document.removeEventListener("visibilitychange", flush);
                flush();
            };
        });

        $effect(() => {
            this.chapterNumber;
            untrack(() => {
                this.hasUpdatedList = false;
                this.hasMarkedCompleted = false;
            });
        });

        // The page is created again for every chapter, so only the router knows the previous one.
        afterNavigate(({ from, to }) => {
            const left = from?.params as Record<string, string> | null | undefined;
            if (!this.savedOnly || !left || from?.route.id !== to?.route.id || left.cid !== this.cid) return;
            void this.noticeSkipped({ cid: left.cid, extension: left.extension, number: left.number });
        });

        // A chapter that finishes downloading while reading becomes available as the next one.
        $effect(() => {
            if (!this.savedOnly || downloads.version === 0) return;
            let stale = false;
            fetchSavedChapters(this.cid)
                .then(list => { if (!stale) this.rawChapters = list; })
                .catch(e => console.error("Failed to reload the saved chapters", e));
            return () => { stale = true; };
        });

        // Trigger load when route params change
        $effect(() => {
            const currentId = `${this.cid}-${this.extension}-${this.chapterNumber}-${this.variantId}`;
            if (this.cid && this.extension && !isNaN(this.chapterNumber)) {
                untrack(() => this.load(currentId));
            }
        });
    }

    // Tracks last-loaded ID to avoid duplicate fetches
    private loadedId = $state("");

    private async load(currentId: string) {
        if (this.loadedId === currentId) return;
        this.loadedId = currentId;
        this.flushPosition();
        if (page.url.searchParams.has("next") && await this.openNextChapter()) return;
        await this.loadChapter(this.cid, this.extension, this.chapterNumber);
    }

    /** Next only goes through saved chapters: say which ones it jumped over. */
    private async noticeSkipped(from: { cid: string; extension: string; number: string }) {
        const { href } = page.url;
        const between = (c: ChapterItem) => chapterNum(c) > Number(from.number) && chapterNum(c) < this.chapterNumber;
        try {
            const [saved, all] = await Promise.all([
                fetchSavedChapters(from.cid),
                contentApi.getItems(from.cid, from.extension, { savedFallback: true }),
            ]);
            // Something saved in between = picked from the list, not Next.
            if (page.url.href !== href || saved.some(between)) return;
            const skipped = (Array.isArray(all) ? all as ChapterItem[] : []).filter(between).map(chapterNum);
            if (skipped.length === 0) return;
            const first = Math.min(...skipped);
            const last = Math.max(...skipped);
            toast.info(first === last
                ? i18n.t("downloads.skipped_one", { num: first })
                : i18n.t("downloads.skipped_many", { from: first, to: last }));
        } catch (e) {
            console.error("Failed to check for skipped chapters", e);
        }
    }

    /**
     * `?next` (continue cards for a finished chapter): open whichever chapter
     * follows this one in the source, so gaps and .5 chapters are handled.
     * Returns false when caught up, so the finished chapter opens instead.
     */
    private async openNextChapter(): Promise<boolean> {
        const from = this.chapterNumber;
        try {
            const res = await contentApi.getItems(this.cid, this.extension, { savedFallback: true });
            const items: ChapterLike[] = Array.isArray(res) ? res : (res as any)?.data ?? [];
            const next = collapseByNumber(items)
                .filter(c => chapterNum(c) > from)
                .sort((a, b) => chapterNum(a) - chapterNum(b))[0];
            if (next) {
                await goto(chapterHref(this.baseRoute, this.cid, this.extension, next, items), { replaceState: true });
                return true;
            }
        } catch {}

        const url = new URL(page.url);
        url.searchParams.delete("next");
        await goto(url.pathname + url.search, { replaceState: true, noScroll: true, keepFocus: true });
        return false;
    }

    /** `stale` lets the caller's newer load win: nothing is applied once it returns true. */
    protected async fetchShared(
        currentCid: string, currentExt: string, currentChapterNum: number,
        stale: () => boolean = () => false,
    ) {
        const [contentRes, itemsRes] = await Promise.all([
            contentApi.get_by_cid(currentCid),
            this.savedOnly
                ? fetchSavedChapters(currentCid)
                : contentApi.getItems(currentCid, currentExt, { savedFallback: true }),
        ]);
        if (stale()) return contentRes;

        this.isNsfw = contentRes.content.nsfw;

        const meta = primaryMetadata(contentRes);
        this.title      = meta?.title ?? "";
        this.coverImage = meta?.coverImage ?? null;

        const rawItems: any[] = Array.isArray(itemsRes) ? itemsRes : (itemsRes as any)?.data ?? [];
        this.rawChapters = rawItems.sort((a, b) => chapterNum(a) - chapterNum(b));
        this.chapterTitle = this.currentChapter?.title || "";

        return contentRes;
    }
    protected abstract loadChapter(cid: string, ext: string, chapterNum: number): Promise<void>;

    // ---- reading position ----
    /**
     * Share of the chapter (0..1) before the top of the view: images for manga, characters for novels.
     * Not a page number: it has to survive another layout, pages per view, font or window size.
     */
    protected position = 0;
    /** Chapter the position belongs to; the route may already point at the next one. */
    private opened: { cid: string; chapter: number; extension: string } | null = null;
    private unsaved = false;
    private saveTimer: ReturnType<typeof setTimeout> | undefined;

    /** Where to open a chapter. Finishing it resets this to the start. */
    protected async savedPosition(cid: string, chapter: number): Promise<number> {
        try {
            await lastSave;
            const { chapterProgress } = await progressApi.getContentProgress(cid);
            const row = chapterProgress.find(p => Math.abs(p.chapter - chapter) < 1e-6);
            return row?.position ?? 0;
        } catch {
            return 0;
        }
    }

    /** Records the chapter as opened, at `position`. */
    protected markOpened(cid: string, chapter: number, extension: string) {
        this.opened = { cid, chapter, extension };
        this.unsaved = false;
        progressApi
            .updateChapterProgress({ ...this.opened, position: this.position })
            .catch(e => console.error("History sync failed", e));
    }

    protected recordPosition(position: number) {
        if (this.isLoading || !this.opened) return;
        this.position = Math.min(1, Math.max(0, position));
        if (this.hasMarkedCompleted) return;
        this.unsaved = true;
        clearTimeout(this.saveTimer);
        this.saveTimer = setTimeout(() => this.flushPosition(), 1000);
    }

    private flushPosition() {
        clearTimeout(this.saveTimer);
        if (!this.unsaved || !this.opened) return;
        this.unsaved = false;
        lastSave = progressApi
            .updateChapterProgress({ ...this.opened, position: this.position })
            .catch(e => console.error("Position save failed", e));
    }

    /** Where our own scroll left the container, to tell it apart from the user's. */
    private ownScrollTop = -1;

    /** Scroll layouts: false for the event our own restore caused. */
    protected isUserScroll(el: HTMLElement): boolean {
        if (Math.abs(el.scrollTop - this.ownScrollTop) <= 1) return false;
        this.ownScrollTop = -1;
        return true;
    }

    /**
     * Scroll layouts: goes to `position` and stays there while the content changes height
     * (images loading above, font size). `target` is the scrollTop for the current position.
     */
    protected keepScrollPosition(containerId: string, target: (el: HTMLElement) => number) {
        let observer: ResizeObserver | undefined;
        let cancelled = false;
        tick().then(() => {
            const el = document.getElementById(containerId);
            if (cancelled || !el) return;
            const apply = () => {
                if (this.position <= 0) return;
                const top = target(el);
                if (Math.abs(el.scrollTop - top) <= 1) return;
                el.scrollTop = top;
                this.ownScrollTop = el.scrollTop;
            };
            el.scrollTop = 0;
            apply();
            observer = new ResizeObserver(apply);
            observer.observe(el);
            if (el.firstElementChild) observer.observe(el.firstElementChild);
        });
        return () => {
            cancelled = true;
            observer?.disconnect();
        };
    }

    // ---- next chapter preload ----
    // play_content caches results in the backend, so asking once is enough:
    // opening the next chapter is then served from that cache.
    private prefetchedKey = "";

    /** Hook for readers that can warm more than the backend cache (manga pages). */
    protected onPrefetched(_res: PlayResponse): void {}

    private prefetchNext() {
        const next = this.nextChapter;
        if (!next || this.isLoading || this.error) return;

        // Same variant rule as the next-chapter link, so the cached item is the one that opens.
        const variant = new URL(this.chapterHref(next), "http://x").searchParams.get("v") ?? "";
        const num = chapterNum(next);
        const extension = (next.extension as string | undefined) ?? this.extension;
        const key = `${this.cid}|${extension}|${num}|${variant}`;
        if (this.prefetchedKey === key) return;
        this.prefetchedKey = key;

        contentApi.play(this.cid, extension, num, { itemId: variant || undefined })
            .then(res => this.onPrefetched(res))
            .catch(() => {});
    }

    handleProgress(ratio: number) {
        if (ratio >= 0.5) this.prefetchNext();

        if (!this.hasMarkedCompleted && ratio >= 0.9) {
            this.hasMarkedCompleted = true;
            this.unsaved = false;
            progressApi
                .updateChapterProgress({ cid: this.cid, chapter: this.chapterNumber, completed: true, position: 0, extension: this.extension })
                .catch(e => console.error("History completion sync failed", e));
        }

        if (!this.hasUpdatedList && ratio >= 0.8 && appConfig.data?.content.autoUpdateProgress) {
            this.hasUpdatedList = true;
            // Trackers count whole chapters: reading 10.5 means 10 are done.
            // (The chapter history above keeps the exact 10.5.)
            listStore
                .autoUpdateProgress(this.cid, Math.floor(this.chapterNumber))
                .catch(e => console.error("List sync failed", e));
        }
    }

    /** Set by `retry`: skip the backend's cached chapter, which may be the broken one. */
    private refreshNext = false;

    protected playChapter(cid: string, ext: string, chapter: number) {
        const refresh = this.refreshNext;
        this.refreshNext = false;
        return contentApi.play(cid, ext, chapter, { itemId: this.variantId || undefined, refresh });
    }

    retry() {
        this.loadedId = "";
        this.flushPosition();
        this.refreshNext = true;
        this.loadChapter(this.cid, this.extension, this.chapterNumber);
    }
}