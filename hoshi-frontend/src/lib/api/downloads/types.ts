import type { FullContent } from "@/api/content/types";

export type DownloadStatus = "queued" | "downloading" | "paused" | "failed" | "done";

/** Why something queued isn't downloading. "watching" only holds episodes. */
export type WaitReason = "offline" | "noWifi" | "lowDisk" | "watching";

export interface DownloadItem {
    id: number;
    cid: string;
    extension: string;
    /** Id in the extension's chapter list, or the file inside the torrent. */
    itemId: string;
    number: number;
    title: string;
    status: DownloadStatus;
    filesDone: number;
    /** Unknown until the extension answers. */
    filesTotal: number | null;
    sizeBytes: number;
    /** Episodes only: a chapter's isn't known until it's saved. */
    totalBytes: number | null;
    /** Translation key, only when failed. */
    error: string | null;
}

export interface DownloadTitle {
    cid: string;
    contentType: string;
    title: string;
    titleI18n: Record<string, string>;
    coverImage: string | null;
    nsfw: boolean;
}

export interface DownloadQueueState {
    waiting: WaitReason | null;
    /** By cid. */
    titles: Record<string, DownloadTitle>;
    items: DownloadItem[];
}

export interface SavedTitle extends DownloadTitle {
    content: FullContent;
    /** `saved://` link of the copy on disk, to load through the image proxy. */
    savedCover: string | null;
    itemCount: number;
    sizeBytes: number;
    lastSavedAt: number;
}

/** Saved chapters and episodes the profile has already read or watched. */
export interface FinishedDownloads {
    ids: number[];
    sizeBytes: number;
}

/** The torrent some episodes are saved from. */
export interface TorrentToSave {
    extName: string;
    contentId: string;
    title: string;
    magnet: string;
    isPack: boolean;
}

export interface EpisodeToSave {
    number: number;
    title: string;
    fileIndex: number;
    filePath: string;
    sizeBytes: number;
}

export interface EnqueueResult {
    queued: number;
    /** Saved already, or on their way. */
    skipped: number;
}

export type DownloadEvent =
    | {
        type: "progress"; id: number; cid: string; filesDone: number; filesTotal: number | null; sizeBytes: number;
        /** Episodes only, in bytes per second. */
        speed: number | null;
    }
    /** Something was added, removed, finished, failed or paused. */
    | { type: "changed" }
    | { type: "waiting"; reason: WaitReason | null };
