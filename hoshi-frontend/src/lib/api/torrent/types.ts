export interface TorrentSearchResult {
    id: string;
    title: string;
    magnet?: string | null;
    /** Direct playable link (debrid) instead of a magnet. */
    url?: string | null;
    seeders?: number | null;
    leechers?: number | null;
    size?: string | null;
    resolution?: string | null;
    releaseGroup?: string | null;
}

export interface TorrentChoice {
    torrentId: string;
    title: string;
    magnet: string;
    isPack: boolean;
    /** Saved for this exact episode; otherwise a pack saved for another episode of the show. */
    exact: boolean;
}

/** What can be saved from a torrent. */
export interface TorrentEpisodes {
    magnet: string;
    isPack: boolean;
    episodes: { number: number; fileIndex: number; filePath: string; sizeBytes: number }[];
}

export interface TorrentStreamInfo {
    sessionId: string;
    url: string;
    totalSize: number;
}

export type TorrentState = "initializing" | "live" | "paused" | "error" | "unknown";

export interface TorrentLiveStats {
    state: TorrentState;
    progressBytes: number;
    totalBytes: number;
    /** Bytes per second. */
    downloadBps: number;
    /** Bytes per second. */
    uploadBps: number;
    peers: number;
}

export interface StopTorrentStreamResponse {
    ok: boolean;
    sessionId: string;
}

export type TorrentFilters = Record<string, unknown>;

export interface ParsedRelease {
    group: string | null;
    titleRaw: string;
    title: string;
    season: number | null;
    episode: number | null;
    episodeRange: [number, number] | null;
    version: number;
    resolution: string | null;
    codec: string | null;
    dualAudio: boolean;
    isBatch: boolean;
    isExtra: boolean;
}

export interface RankedTorrent {
    result: TorrentSearchResult;
    parsed: ParsedRelease;
    /** 0..1. >= 0.6 is eligible for auto-select; 0.4-0.6 is "ambiguous". */
    confidence: number;
    reason: string;
}

export interface TorrentTargetSummary {
    aliases: string[];
    season: number;
    episode: number;
    absoluteEpisode: number | null;
    totalEpisodes: number | null;
    queries: string[];
}