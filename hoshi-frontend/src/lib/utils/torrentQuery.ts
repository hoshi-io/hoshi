import type { FullContent } from "@/api/content/types";

/** What the torrent search starts with. Empty when there's no title to go by. */
export function torrentQuery(content: FullContent | null, episode: number, batch = false): string {
    const anilist = content?.metadata.find(m => m.sourceName?.toLowerCase() === "anilist");
    const title = anilist?.titleI18n?.romaji || anilist?.title || "";
    if (!title) return "";
    return batch ? `${title} batch` : `${title} ${episode}`;
}
