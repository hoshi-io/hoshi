import type { FullContent } from "@/api/content/types";
import type { DownloadItem, SavedTitle } from "@/api/downloads/types";
import { formatBytes } from "@/app/storage.svelte.js";
import { downloads, isEpisode } from "@/stores/downloads.svelte";
import { i18n } from "@/stores/i18n.svelte.js";
import { chapterLabel } from "@/utils/chapterTitle";

/** Source that plays or lists what is on disk, whichever extension it came from. */
export const DOWNLOADED = "@downloaded";

export const savedVideoUrl = (item: DownloadItem) => `saved://${item.id}/video`;

/** Episode names by number, leaving out the ones that only say "Episode 5". */
export function episodeTitles(content: FullContent | null): Map<number, string> {
    const titles = new Map<number, string>();
    for (const u of content?.contentUnits ?? []) {
        const title = u.title?.trim();
        if (u.contentType?.toLowerCase() !== "episode" || !title) continue;
        if (title.toLowerCase() !== `episode ${u.unitNumber}`) titles.set(u.unitNumber, title);
    }
    return titles;
}

/** Main line and optional second one, for a chapter or an episode. */
export function downloadLabel(item: DownloadItem): { title: string; subtitle: string | null } {
    if (!isEpisode(item)) return chapterLabel({ number: item.number, title: item.title });
    return { title: i18n.t("content.episode_title", { num: item.number }), subtitle: item.title || null };
}

/** "340 MB / 1.4 GB · 2 MB/s", "12 / 40", or null while nothing is known. */
export function downloadProgressText(item: DownloadItem): string | null {
    const { filesDone, filesTotal, sizeBytes, speed } = downloads.progressOf(item);
    if (!isEpisode(item)) return filesTotal ? `${filesDone} / ${filesTotal}` : null;
    const size = `${formatBytes(sizeBytes)} / ${formatBytes(item.totalBytes!)}`;
    return item.status === "downloading" && speed ? `${size} · ${formatBytes(speed)}/s` : size;
}

export function downloadStatusText(item: DownloadItem): string {
    const progress = downloadProgressText(item);
    switch (item.status) {
        case "failed": return i18n.t(item.error ?? "downloads.failed");
        case "downloading": return progress ?? i18n.t("downloads.downloading");
        case "paused": return [i18n.t("downloads.paused"), progress].filter(Boolean).join(" · ");
        case "done": return i18n.t("downloads.saved");
        default: return i18n.t("downloads.queued");
    }
}

export const savedCount = (title: SavedTitle) =>
    i18n.t(title.contentType === "anime" ? "downloads.episodes_count" : "downloads.chapters_count", { count: title.itemCount });
