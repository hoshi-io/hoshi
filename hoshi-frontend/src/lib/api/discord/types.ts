export type DiscordActivityKind = "watching" | "reading" | "browsing";

export interface DiscordActivity {
    kind: DiscordActivityKind;
    cid?: string | null;
    title: string;
    details: string;
    imageUrl?: string | null;
    startTime?: number | null;
    endTime?: number | null;
    progress?: number | null;
    total?: number | null;
    isNsfw: boolean;
}