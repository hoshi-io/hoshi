import { downloadsApi } from "@/api/downloads/downloads";
import type { DownloadItem } from "@/api/downloads/types";
import { extensions } from "@/stores/extensions.svelte.js";
import { chapterNum, type ChapterLike } from "@/utils/chapterVariants";

/** `?source=downloaded`: the details page or reader only shows saved chapters. */
export const isSavedOnly = (url: URL) => url.searchParams.get("source") === "downloaded";

export const savedDetailsHref = (cid: string) => `/c/${cid}?source=downloaded`;

/** Always with the extension the chapter came from: its progress is kept under that one. */
export function savedChapterHref(base: string, cid: string, ch: ChapterLike) {
    return `${base}/${cid}/${ch.extension}/${chapterNum(ch)}?v=${encodeURIComponent(ch.id ?? "")}&source=downloaded`;
}

export const extensionName = (id: string) => extensions.installed.find(e => e.id === id)?.name ?? id;

/** The saved ones as a chapter list. The source is named when they come from several. */
export function toSavedChapters(items: DownloadItem[]): ChapterLike[] {
    const saved = items.filter(d => d.status === "done");
    const several = new Set(saved.map(d => d.extension)).size > 1;
    return saved.map(d => ({
        id: d.itemId,
        number: d.number,
        title: d.title,
        extension: d.extension,
        scanlators: several ? [extensionName(d.extension)] : null,
    }));
}

export const fetchSavedChapters = async (cid: string) => toSavedChapters(await downloadsApi.getTitle(cid));
