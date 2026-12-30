import { untrack } from "svelte";
import { goto } from "$app/navigation";
import { buildTauriProxyUrl } from "@/api/proxy";
import { appConfig } from "@/stores/config.svelte.js";
import { layoutState } from "@/stores/layout.svelte.js";
import type { MangaConfig } from "@/api/config/types";

import { BaseReaderState } from "./reader.svelte";
import { ReaderZoom } from "./readerZoom.svelte";

/** Second tap within this time and distance: a double tap. */
const DOUBLE_TAP_MS = 280;
const DOUBLE_TAP_PX = 40;

export type ImageEntry = {
    url: string;
    id: string;
    proxyParams?: { url: string; referer?: string; origin?: string; userAgent?: string };
};

export class MangaReaderState extends BaseReaderState {
    images      = $state<ImageEntry[]>([]);
    imageStatus = $state<Record<string, "loading" | "loaded" | "error">>({});
    /** Width / height of every loaded page: rows and spreads are sized from it. */
    private imageRatio = $state<Record<string, number>>({});

    currentGroupIndex = $state(0);
    animDir           = $state(1);
    skipAnimation     = $state(false);
    showOverlay       = $state(false);
    /** Scroll layout: the row at the middle of the viewport. */
    scrollRow         = $state(0);

    touchStartX = $state(0);
    touchStartY = $state(0);
    isSwiping   = $state(false);

    zoom = new ReaderZoom();
    private lastTap: { time: number; x: number; y: number } | null = null;
    private tapTimer: ReturnType<typeof setTimeout> | undefined;

    private mangaConfig  = $derived(appConfig.data?.manga);
    layout       = $derived(this.mangaConfig?.layout       ?? "scroll");
    /** Always one on phone-sized screens: two pages side by side are too small to read. */
    pagesPerView = $derived(layoutState.isCompact ? 1 : this.mangaConfig?.pagesPerView ?? 1);
    direction    = $derived(this.mangaConfig?.direction    ?? "ltr");
    fitMode      = $derived(this.mangaConfig?.fitMode      ?? "width");
    gapX         = $derived(this.mangaConfig?.gapX         ?? 0);
    gapY         = $derived(this.mangaConfig?.gapY         ?? 0);

    groupedImages = $derived.by(() => {
        if (this.pagesPerView === 1)
            return this.images.map(img => [img, null] as [ImageEntry, null]);

        const groups: [ImageEntry | null, ImageEntry | null][] = [];
        for (let i = 0; i < this.images.length; i += 2) {
            const img1 = this.images[i];
            const img2 = this.images[i + 1] ?? null;
            groups.push(this.direction === "rtl" ? [img2, img1] : [img1, img2]);
        }
        return groups;
    });

    get isEmpty(): boolean {
        return !this.isLoading && !this.error && this.images.length === 0;
    }

    protected readonly baseRoute = "/read";

    currentProgress = $derived(
        this.groupedImages.length > 0
            ? `${this.currentGroupIndex + 1} / ${this.groupedImages.length}`
            : null
    );

    /** Bumped per chapter load so a slower, older load can't overwrite a newer one. */
    private loadToken = 0;
    private scrollRaf = 0;

    constructor() {
        super();

        $effect(() => {
            const handler = this.handleKeyDown.bind(this);
            window.addEventListener("keydown", handler);
            return () => window.removeEventListener("keydown", handler);
        });

        // Go to the reading position on load and when the layout changes.
        // Before the progress effect: an old page index must not count as progress in the new layout.
        $effect(() => {
            const { layout } = this;
            void this.pagesPerView;
            if (this.isLoading || this.images.length === 0) return;
            return untrack(() => {
                if (layout !== "paged") return this.keepScrollPosition("reader-main-container", (el) => this.scrollTarget(el));
                this.skipAnimation = true;
                this.currentGroupIndex = this.positionRow().row;
            });
        });

        // Progress on page turn (paged mode)
        $effect(() => {
            if (this.layout === "paged" && this.groupedImages.length > 0) {
                const ratio = (this.currentGroupIndex + 1) / this.groupedImages.length;
                this.handleProgress(ratio);
            }
        });

        // Preload next images
        $effect(() => {
            this.preloadNextImages(this.currentGroupIndex);
        });

        $effect(() => () => {
            cancelAnimationFrame(this.scrollRaf);
            clearTimeout(this.tapTimer);
        });

        // Zoomed in, the page gets the whole screen.
        $effect(() => {
            if (this.zoom.active) this.showOverlay = false;
        });

        // These lay the pages out again.
        $effect(() => {
            void [this.fitMode, this.pagesPerView, this.direction, this.gapX, this.gapY];
            untrack(() => this.zoom.reset());
        });
    }

    private handleKeyDown(e: KeyboardEvent) {
        if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;

        if (e.ctrlKey || e.metaKey || e.altKey) return;

        switch (e.key) {
            case " ":
            case "PageDown":
            case "PageUp":
                if (this.layout !== "paged") return;
                e.preventDefault();
                this.turnPage(e.key === "PageUp" || (e.key === " " && e.shiftKey) ? "prev" : "next");
                break;
            case "ArrowRight":
                e.preventDefault();
                this.turnPage(this.direction === "rtl" ? "prev" : "next");
                break;
            case "ArrowLeft":
                e.preventDefault();
                this.turnPage(this.direction === "rtl" ? "next" : "prev");
                break;
        }
    }

    protected async loadChapter(currentCid: string, currentExt: string, currentChapterNum: number) {
        const token = ++this.loadToken;
        const stale = () => token !== this.loadToken;

        this.isLoading = true;
        this.error = null;
        this.skipAnimation = true;
        this.currentGroupIndex = 0;
        this.scrollRow = 0;
        this.animDir = 1;
        this.imageStatus = {};
        this.imageRatio = {};
        this.images = [];
        document.getElementById("reader-main-container")?.scrollTo(0, 0);

        try {
            const [, playRes, position] = await Promise.all([
                this.fetchShared(currentCid, currentExt, currentChapterNum, stale),
                this.playChapter(currentCid, currentExt, currentChapterNum),
                this.savedPosition(currentCid, currentChapterNum),
            ]);
            if (stale()) return;
            this.position = position;

            if (playRes.type.toLowerCase() !== "reader") {
                throw { key: "reader.no_data" } as import("@/api/client").CoreError;
            }

            this.images = this.imagesOf(playRes.data);

            if (this.images.length === 0) {
                throw { key: "reader.no_images" } as import("@/api/client").CoreError;
            }

            this.markOpened(currentCid, currentChapterNum, currentExt);
        } catch (e: any) {
            if (!stale()) this.error = e;
        } finally {
            if (!stale()) this.isLoading = false;
        }
    }

    async updateMangaConfig(patch: Partial<MangaConfig>) {
        if (!appConfig.data?.manga) return;
        // Optimistically apply the patch locally so the UI reacts immediately
        // without waiting for the API round-trip. The store write will reconcile.
        const merged = { ...appConfig.data.manga, ...patch };
        // Mutate the store's data in place so $derived values re-derive right away.
        appConfig.data = { ...appConfig.data, manga: merged };

        try {
            await appConfig.update({ manga: merged });
        } catch (err) {
            console.error("Error updating config:", err);
            // On failure, reload config to restore truth
            appConfig.load().catch(() => {});
        }
    }

    setImgStatus(id: string, status: "loading" | "loaded" | "error") {
        this.imageStatus[id] = status;
    }

    setImgLoaded(id: string, img: HTMLImageElement) {
        if (img.naturalWidth > 0 && img.naturalHeight > 0) this.imageRatio[id] = img.naturalWidth / img.naturalHeight;
        this.setImgStatus(id, "loaded");
    }

    /** A usual manga page until the image loads. */
    ratioOf(img: { id: string }) {
        return this.imageRatio[img.id] ?? 2 / 3;
    }

    /**
     * CSS width of a row, sized as one block so two pages touch, match in height and never get cut.
     * `cqw` and `cqh`: size of the reader area around the row.
     */
    rowWidth(group: (ImageEntry | null)[]) {
        const pages = group.filter((img): img is ImageEntry => img !== null);
        // Scroll: a last page without a pair keeps the size of the others.
        const alone = this.layout === "scroll" && this.pagesPerView === 2 && pages.length === 1;
        const max = alone ? `calc(50cqw - ${this.gapX / 2}px)` : "100cqw";
        if (this.layout === "scroll" && this.fitMode === "width") return max;
        const height = this.layout === "paged" ? 100 : 90;
        const ratio = pages.reduce((sum, img) => sum + this.ratioOf(img), 0);
        return `min(${max}, ${height}cqh * ${ratio} + ${(pages.length - 1) * this.gapX}px)`;
    }

    /** Action: a cached image can load before onload is attached; without this it stays invisible. */
    handleImgMount = (node: HTMLImageElement, id: string) => {
        if (node.complete && node.naturalWidth > 0) this.setImgLoaded(id, node);
        return {
            update: (newId: string) => {
                if (node.complete && node.naturalWidth > 0) this.setImgLoaded(newId, node);
            },
        };
    };

    private imagesOf(data: any): ImageEntry[] {
        const rawImages = Array.isArray(data) ? data : (data?.pages || data?.images || []);
        const globalHeaders = data?.headers ?? {};
        return rawImages.map((img: string | { url: string; headers?: Record<string, string> }): ImageEntry => {
            const rawUrl = typeof img === "string" ? img : img.url;
            const headers = {
                ...globalHeaders,
                ...(typeof img !== "string" && img.headers ? img.headers : {}),
            };
            const proxyParams = { url: rawUrl, ...this.extractHeaders(headers) };
            return { url: buildTauriProxyUrl(proxyParams), id: rawUrl, proxyParams };
        });
    }

    /** Next chapter preloaded: also fetch its first pages so it opens without waiting. */
    protected onPrefetched(res: import("@/api/content/types").PlayResponse) {
        if (res.type?.toLowerCase() !== "reader") return;
        for (const img of this.imagesOf(res.data).slice(0, 3)) {
            new Image().src = img.url;
        }
    }

    /** Warms the webview cache for the next pages (same proxy URL the <img> uses). */
    private preloadNextImages(currentIndex: number) {
        for (let i = currentIndex + 1; i <= currentIndex + 2; i++) {
            const group = this.groupedImages[i];
            if (!group) continue;
            group.forEach(img => {
                if (!img) return;
                const imgEl = new Image();
                imgEl.src = img.url;
            });
        }
    }

    /** Row holding `position` (counted in images, so it fits any pages per view) and how far into it. */
    private positionRow() {
        const image = this.position * this.images.length;
        const last = Math.max(0, this.groupedImages.length - 1);
        const row = Math.min(last, Math.floor(image / this.pagesPerView + 1e-6));
        const first = row * this.pagesPerView;
        const inRow = Math.min(this.pagesPerView, this.images.length - first) || 1;
        return { row, within: Math.min(1, Math.max(0, (image - first) / inRow)) };
    }

    private positionOf(row: number, within = 0) {
        const first = row * this.pagesPerView;
        const inRow = Math.min(this.pagesPerView, this.images.length - first);
        return (first + within * inRow) / this.images.length;
    }

    private scrollTarget(el: HTMLElement) {
        const { row, within } = this.positionRow();
        const rect = el.querySelectorAll<HTMLElement>(".scroll-row")[row]?.getBoundingClientRect();
        if (!rect) return 0;
        return el.scrollTop + rect.top - el.getBoundingClientRect().top + within * rect.height;
    }

    /** Scroll-layout progress. Unloaded pages have no height, so a row only counts once loaded and in view. */
    onScroll(e: Event) {
        if (this.layout !== "scroll" || this.isLoading || this.images.length === 0) return;
        const container = e.currentTarget as HTMLElement;
        cancelAnimationFrame(this.scrollRaf);
        this.scrollRaf = requestAnimationFrame(() => {
            const rows = container.querySelectorAll<HTMLElement>(".scroll-row");
            if (rows.length === 0) return;
            const view = container.getBoundingClientRect();
            const viewBottom = view.bottom;
            const viewMiddle = view.top + view.height / 2;

            if (this.isUserScroll(container)) {
                let top = 0;
                for (let i = 0; i < rows.length; i++) {
                    if (rows[i].getBoundingClientRect().top > view.top) break;
                    top = i;
                }
                const rect = rows[top].getBoundingClientRect();
                const within = rect.height > 0 ? (view.top - rect.top) / rect.height : 0;
                this.recordPosition(this.positionOf(top, Math.min(1, Math.max(0, within))));
            }

            let row = 0;
            for (let i = 0; i < rows.length; i++) {
                if (rows[i].getBoundingClientRect().top > viewMiddle) break;
                row = i;
            }
            this.scrollRow = row;

            let seen = 0;
            for (let i = 0; i < rows.length; i++) {
                const rect = rows[i].getBoundingClientRect();
                if (rect.top >= viewBottom) break;
                // Rows above the view may never load when the chapter opened further down.
                const loaded = rect.bottom <= view.top || (this.groupedImages[i] ?? []).every(
                    img => !img || this.imageStatus[img.id] === "loaded"
                );
                if (!loaded) break;
                seen = i + 1;
            }
            this.handleProgress(seen / rows.length);
        });
    }

    handleTouchStart(e: TouchEvent) {
        this.touchStartX = e.changedTouches[0].screenX;
        this.touchStartY = e.changedTouches[0].screenY;
    }

    handleTouchEnd(e: TouchEvent) {
        if (this.layout !== "paged" || this.zoom.active || this.zoom.handled) return;
        const touchEndX = e.changedTouches[0].screenX;
        const touchEndY = e.changedTouches[0].screenY;
        const diffX = this.touchStartX - touchEndX;
        const diffY = this.touchStartY - touchEndY;

        if (Math.abs(diffX) > 50 && Math.abs(diffX) > Math.abs(diffY)) {
            this.isSwiping = true;
            setTimeout(() => (this.isSwiping = false), 300);
            this.turnPage(diffX > 0
                ? (this.direction === "rtl" ? "prev" : "next")
                : (this.direction === "rtl" ? "next" : "prev")
            );
        }
    }

    /** Paged: the sides turn pages and the middle shows the bars. Double tap zooms (not on the sides: that's two page turns). */
    handleZoneClick(e: MouseEvent) {
        if (this.isSwiping || this.zoom.handled) return;
        const paged = this.layout === "paged";

        if (paged && !this.zoom.active) {
            const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
            const x = (e.clientX - rect.left) / rect.width;
            if (x < 0.3 || x > 0.7) {
                const forward = x > 0.7;
                this.turnPage(forward === (this.direction === "rtl") ? "prev" : "next");
                return;
            }
        }

        const last = this.lastTap;
        clearTimeout(this.tapTimer);
        if (last && e.timeStamp - last.time < DOUBLE_TAP_MS && Math.hypot(e.clientX - last.x, e.clientY - last.y) < DOUBLE_TAP_PX) {
            this.lastTap = null;
            this.zoom.toggle(e.clientX, e.clientY);
            return;
        }
        this.lastTap = { time: e.timeStamp, x: e.clientX, y: e.clientY };
        // Once it's clear there is no second tap.
        if (paged) this.tapTimer = setTimeout(() => (this.showOverlay = !this.showOverlay), DOUBLE_TAP_MS);
    }

    /** Jump to a page (row in scroll layout) from the progress rail. */
    seekPage(index: number) {
        const i = Math.min(Math.max(0, index), this.groupedImages.length - 1);
        if (this.layout === "paged") {
            this.skipAnimation = false;
            this.updatePageWithDir(i);
            return;
        }
        const rows = document.querySelectorAll<HTMLElement>("#reader-main-container .scroll-row");
        rows[i]?.scrollIntoView({ block: "start" });
    }

    updatePageWithDir(newIndex: number) {
        if (newIndex === this.currentGroupIndex) return;
        const isForward = newIndex > this.currentGroupIndex;
        const fromRight = this.direction === "rtl" ? !isForward : isForward;
        this.animDir = fromRight ? 1 : -1;
        this.currentGroupIndex = newIndex;
        this.recordPosition(this.positionOf(newIndex));
    }

    turnPage(dir: "next" | "prev") {
        if (this.layout === "scroll") return;
        this.skipAnimation = false;

        if (dir === "next") {
            if (this.currentGroupIndex < this.groupedImages.length - 1) {
                this.updatePageWithDir(this.currentGroupIndex + 1);
            } else {
                this.skipAnimation = true;
                if (this.nextChapter)
                    goto(this.chapterHref(this.nextChapter));
            }
        } else {
            if (this.currentGroupIndex > 0) {
                this.updatePageWithDir(this.currentGroupIndex - 1);
            } else {
                this.skipAnimation = true;
                if (this.prevChapter)
                    goto(this.chapterHref(this.prevChapter));
            }
        }
        document.getElementById("reader-main-container")?.scrollTo(0, 0);
    }

    private extractHeaders(headers: Record<string, string>) {
        return {
            referer:   headers["referer"]    ?? headers["Referer"]    ?? undefined,
            origin:    headers["origin"]     ?? headers["Origin"]     ?? undefined,
            userAgent: headers["user-agent"] ?? headers["User-Agent"] ?? undefined,
        };
    }
}