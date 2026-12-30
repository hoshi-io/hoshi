import { formatBytes } from "@/app/storage.svelte.js";
import type { FoundTorrent } from "@/api/torrent/types";
import { i18n } from "@/stores/i18n.svelte.js";

const SOURCES = { bd: "BD", web: "WEB", dvd: "DVD", tv: "TV" };

const pickerText = (key: string) => i18n.t(`torrent_picker.${key}`);

/** "S1", "S1–S3" or "S2 · 1–12": what a pack covers. */
function packContents({ season, seasons, episodeRange }: FoundTorrent["parsed"]): string {
    return [
        seasons ? `S${seasons[0]}–S${seasons[1]}` : season ? `S${season}` : null,
        episodeRange ? `${episodeRange[0]}–${episodeRange[1]}` : null,
    ].filter(Boolean).join(" · ");
}

/** What the title says, in the order it's shown. */
export function torrentTags({ parsed }: FoundTorrent) {
    const episode = parsed.episode === null ? null : i18n.t("content.episode_title", { num: parsed.episode });
    return {
        pack: parsed.isBatch ? [pickerText("pack"), packContents(parsed)].filter(Boolean).join(" ") : null,
        episode: episode && parsed.season ? `S${parsed.season} · ${episode}` : episode,
        details: [
            parsed.multiAudio ? pickerText("multi_audio") : parsed.dualAudio ? pickerText("dual_audio") : null,
            parsed.dub ? pickerText("dubbed") : null,
            parsed.multiSub ? pickerText("multi_subs") : null,
            parsed.source && SOURCES[parsed.source],
            parsed.codec?.toUpperCase(),
        ].filter((tag): tag is string => !!tag),
    };
}

export const torrentSize = (t: FoundTorrent) => t.sizeBytes ? formatBytes(t.sizeBytes) : t.size ?? null;

export const bySeeders = (a: FoundTorrent, b: FoundTorrent) => (b.seeders ?? 0) - (a.seeders ?? 0);
