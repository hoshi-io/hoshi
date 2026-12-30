import type { FullContent } from "@/api/content/types";

/** What the search box starts with. Empty when there's no title to go by. */
export function torrentQuery(content: FullContent | null, episode: number, batch = false): string {
    const anilist = content?.metadata.find(m => m.sourceName?.toLowerCase() === "anilist");
    const title = anilist?.titleI18n?.romaji || anilist?.title || "";
    if (!title) return "";
    if (batch) return `${title} batch`;
    if (anilist?.epsOrChapters === 1) return title;
    // Releases write it with two digits, and a lone "5" matches almost anything.
    return `${title} ${String(episode).padStart(2, "0")}`;
}
