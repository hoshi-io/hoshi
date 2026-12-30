export type DownloadStatus = "queued" | "downloading" | "paused" | "failed" | "done";

/** Why nothing is downloading even though something is queued. */
export type WaitReason = "offline" | "lowDisk";

export interface DownloadItem {
    id: number;
    cid: string;
    extension: string;
    /** Id in the extension's chapter list. */
    itemId: string;
    number: number;
    title: string;
    status: DownloadStatus;
    filesDone: number;
    /** Unknown until the extension answers. */
    filesTotal: number | null;
    sizeBytes: number;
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
    /** `saved://` link of the copy on disk, to load through the image proxy. */
    savedCover: string | null;
    itemCount: number;
    sizeBytes: number;
    lastSavedAt: number;
}

/** Saved chapters the profile has already read. */
export interface FinishedDownloads {
    ids: number[];
    sizeBytes: number;
}

export interface EnqueueResult {
    queued: number;
    /** Saved already, or on their way. */
    skipped: number;
}

export type DownloadEvent =
    | { type: "progress"; id: number; cid: string; filesDone: number; filesTotal: number | null; sizeBytes: number }
    /** Something was added, removed, finished, failed or paused. */
    | { type: "changed" }
    | { type: "waiting"; reason: WaitReason | null };
