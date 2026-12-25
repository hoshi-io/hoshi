import type { ContentType } from "@/api/content/types";
import type { searchState } from "@/app/search.svelte.js";

export type SearchTracker = typeof searchState.tracker;
export type SelectSource = (mode: "tracker" | "extension", extId: string, tracker?: SearchTracker) => void;

/** The trackers the search page offers, in display order. Without `types`, a tracker covers every content type. */
export const SEARCH_TRACKERS: { id: SearchTracker; name: string; domain: string; types?: ContentType[] }[] = [
    { id: "anilist", name: "AniList", domain: "anilist.co" },
    { id: "mal", name: "MyAnimeList", domain: "myanimelist.net" },
    { id: "kitsu", name: "Kitsu", domain: "kitsu.io" },
    { id: "shikimori", name: "Shikimori", domain: "shikimori.io" },
    { id: "mangabaka", name: "MangaBaka", domain: "mangabaka.org", types: ["manga", "novel"] },
    { id: "mangaupdates", name: "MangaUpdates", domain: "mangaupdates.com", types: ["manga", "novel"] },
    { id: "simkl", name: "SIMKL", domain: "simkl.com", types: ["anime"] },
];

export const faviconUrl = (domain: string) => `https://www.google.com/s2/favicons?domain=${domain}&sz=64`;

/** Extension names by id; ones that share a name also get their source. */
export function extensionNames(extensions: { id: string; name: string; source?: string | null }[]): Map<string, string> {
    const counts = new Map<string, number>();
    for (const ext of extensions) counts.set(ext.name, (counts.get(ext.name) ?? 0) + 1);
    return new Map(extensions.map(ext =>
        [ext.id, (counts.get(ext.name) ?? 0) > 1 && ext.source ? `${ext.name} (${ext.source})` : ext.name]
    ));
}
