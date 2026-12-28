export type ListStatus =
    | "CURRENT"
    | "COMPLETED"
    | "PLANNING"
    | "PAUSED"
    | "DROPPED"
    | "REPEATING";

export interface ListEntry {
    id?: number | null;
    userId: number;
    cid: string;
    status: ListStatus;
    progress: number;
    score?: number | null;
    startDate?: string | null;
    endDate?: string | null;
    repeatCount: number;
    notes?: string | null;
    isPrivate: boolean;
    createdAt: string;
    updatedAt: string;
}

export type ChangeSource = "LOCAL" | "REMOTE_SYNC" | "IMPORT";

export interface EntrySource {
    tracker: string;
    remoteId: string;
    syncedAt?: string | null;
    status?: string | null;
    progress?: number | null;
    score?: number | null;
    startDate?: string | null;
    endDate?: string | null;
    repeatCount?: number | null;
}

export interface ListEntryChange {
    id?: number | null;
    entryId: number;
    userId: number;
    changedAt: string;
    source: ChangeSource;
    tracker?: string | null;
    field: string;
    oldValue?: string | null;
    newValue: string;
}

export interface EntryHistoryResponse {
    changes: ListEntryChange[];
}

export interface EnrichedListEntry extends ListEntry {
    title: string;
    titleI18n?: Record<string, string>;
    coverImage?: string | null;
    contentType: string;
    nsfw: boolean;
    totalUnits?: number | null;
    /** The content's own score, not the user's. */
    rating?: number | null;
    trackerIds: Record<string, string>;
    externalIds: unknown;
    hasExtensionSource: boolean;
    sources: EntrySource[];
}

export interface ScoreDistribution {
    score: number;
    count: number;
}

export interface UserStats {
    // Status counts
    totalEntries: number;
    watching: number;
    completed: number;
    planning: number;
    paused: number;
    dropped: number;
    repeating: number;

    // Progress totals
    totalEpisodes: number;
    totalChapters: number;

    // Scoring
    meanScore?: number | null;
    scoreDistribution: ScoreDistribution[];

    // Activity
    daysSinceLastActivity?: number | null;

    // Completion
    completionRate?: number | null;
    totalRewatches: number;
    entriesWithNotes: number;
    privateEntries: number;
}

/** Fields left out keep their stored value; `null` clears a nullable one. */
export interface UpsertEntryBody {
    cid: string;
    status: ListStatus;
    progress?: number;
    score?: number | null;
    startDate?: string | null;
    endDate?: string | null;
    repeatCount?: number;
    notes?: string | null;
    isPrivate?: boolean;
    /** Automatic progress: ignored unless it's ahead of the stored one. */
    raiseOnly?: boolean;
}

export interface FilterQuery {
    status?: ListStatus;
    contentType?: string;
}

export interface ListResponse {
    results: EnrichedListEntry[];
}

export interface SingleEntryResponse {
    found: boolean;
    entry?: EnrichedListEntry | null;
}

export interface UpsertEntryResponse {
    changes: number;
    isNew: boolean;
}

export interface BatchItemError {
    cid: string;
    error: string;
}

export interface BatchWriteResponse {
    batchId: string;
    applied: number;
    enqueued: number;
    errors: BatchItemError[];
}

export interface BatchHandle {
    batchId: string;
    enqueued: number;
}

export interface BatchStatus {
    batchId: string;
    total: number;
    pending: number;
    running: number;
    done: number;
    failed: number;
    skipped: number;
    finished: boolean;
}

export interface BatchIssue {
    cid: string;
    tracker: string;
    op: "UPSERT" | "DELETE";
    status: "FAILED" | "SKIPPED";
    /** Skip reason key (no_mapping, entry_missing, not_connected, ...) or the failure message. */
    reason: string | null;
}

export type SyncPauseReason = "offline" | "auth_expired" | "rate_limited";

export interface TrackerSyncStatus {
    tracker: string;
    pending: number;
    running: number;
    failed: number;
    pausedReason: SyncPauseReason | null;
}

export interface SyncStatus {
    trackers: TrackerSyncStatus[];
}