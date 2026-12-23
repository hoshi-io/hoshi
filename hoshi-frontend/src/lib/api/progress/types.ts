import type {ContentUnit} from "@/api/content/types";

export type ContentType = "anime" | "manga" | "novel";

export interface AnimeProgress {
    id: number;
    userId: number;
    cid: string;
    episode: number;
    timestampSeconds: number;
    episodeDurationSeconds?: number | null;
    completed: boolean;
    extension?: string | null;
    lastAccessed: number;
}

export interface ChapterProgress {
    id: number;
    userId: number;
    cid: string;
    chapter: number;
    completed: boolean;
    /** How far into the chapter the reader was, 0..1. */
    position?: number | null;
    extension?: string | null;
    lastAccessed: number;
}

export interface UpdateAnimeProgressBody {
    cid: string;
    episode: number;
    timestampSeconds: number;
    episodeDurationSeconds?: number;
    completed?: boolean;
    extension?: string;
}

export interface UpdateChapterProgressBody {
    cid: string;
    chapter: number;
    /** Missing = keep what is stored. */
    completed?: boolean;
    position?: number;
    extension?: string;
}

export interface ContinueItem {
    cid: string;
    contentType: ContentType;
    title: string;
    titleI18n: Record<string, string>;
    coverImage?: string | null;
    nsfw: boolean;
    episode?: number | null;
    timestampSeconds?: number | null;
    episodeDurationSeconds?: number | null;
    chapter?: number | null;
    unit?: ContentUnit | null;
    extension?: string | null;
    /** `chapter` was finished: continue with the chapter after it. */
    nextChapter?: boolean;
    lastAccessed: number;
}

export interface ContinueWatchingResponse {
    items: ContinueItem[];
}

export interface ProgressResponse {
    success: boolean;
}

export interface ContentProgressResponse {
    cid: string;
    animeProgress: AnimeProgress[];
    chapterProgress: ChapterProgress[];
    lastExtension?: string | null;
}