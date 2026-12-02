import { scheduleApi } from "@/api/schedule/schedule";
import type { AiringEntry } from "@/api/schedule/types";
import type { CoreError } from "@/api/client";
import { i18n } from "@/stores/i18n.svelte.js";
import type { NormalizedCard } from "@/utils/normalize";
import { normalizeFullContent } from "@/utils/normalize";
import { listStore } from "@/app/list.svelte.js";
import { viewPrefs } from "@/stores/viewPrefs.svelte";

export type ScheduleGroup = {
    key: string;
    header: string;
    isToday: boolean;
    items: Array<{
        card: NormalizedCard;
        episode: number;
        airingAt: number;
        trackerId: string;
    }>;
};

export type RecentlyAiredItem = {
    card: NormalizedCard;
    episode: number;
    airingAt: number;
    trackerId: string;
    hasUnit: boolean;
    unitTitle?: string;
};

function getMs(ts: number) {
    return ts > 1e11 ? ts : ts * 1000;
}

function toCard(entry: AiringEntry): NormalizedCard {
    return normalizeFullContent(entry.fullContent);
}

function hasSyncedUnit(entry: AiringEntry): boolean {
    return entry.fullContent.contentUnits?.some(
        u => u.unitNumber === entry.episode && u.contentType === "episode"
    ) ?? false;
}

function buildGroups(entries: AiringEntry[]): ScheduleGroup[] {
    const todayStr    = new Date().toDateString();
    const tomorrowStr = new Date(Date.now() + 86_400_000).toDateString();

    function getDayLabel(d: Date) {
        const s = d.toDateString();
        if (s === todayStr)    return i18n.t("schedule.today");
        if (s === tomorrowStr) return i18n.t("schedule.tomorrow");
        return d.toLocaleDateString(i18n.locale, { weekday: "long", month: "long", day: "numeric" });
    }

    const groups: Record<string, AiringEntry[]> = {};
    for (const e of entries) {
        const d   = new Date(getMs(e.airingAt));
        const key = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
        (groups[key] ??= []).push(e);
    }

    return Object.keys(groups).sort().map(key => {
        const sorted = groups[key].sort((a, b) => a.airingAt - b.airingAt);
        const d      = new Date(getMs(sorted[0].airingAt));
        return {
            key,
            header:  getDayLabel(d),
            isToday: d.toDateString() === todayStr,
            items:   sorted.map(e => ({
                card:      toCard(e),
                episode:   e.episode,
                airingAt:  e.airingAt,
                trackerId: e.trackerId,
            })),
        };
    });
}

function currentMonth() {
    const d = new Date();
    return { year: d.getFullYear(), month: d.getMonth() };
}

/** First and last instant of the weeks covering a month (`end` is exclusive). */
export function monthGrid(year: number, month: number, weekStart: number): [Date, Date] {
    const first = new Date(year, month, 1);
    const start = new Date(year, month, 1 - ((first.getDay() - weekStart + 7) % 7));
    const last  = new Date(year, month + 1, 0);
    const end   = new Date(year, month + 1, 1 + ((weekStart + 6 - last.getDay() + 7) % 7));
    return [start, end];
}

class ScheduleStore {
    entries   = $state<AiringEntry[]>([]);
    isLoading = $state(false);
    error     = $state<CoreError | null>(null);
    myListOnly = $state(false);

    filteredEntries = $derived(this.applyFilter(this.entries));

    /** Calendar view: the month on screen and the entries for its whole grid (outside days included). */
    month        = $state(currentMonth());
    monthEntries = $state<AiringEntry[]>([]);
    monthLoading = $state(false);
    monthError   = $state<CoreError | null>(null);
    filteredMonthEntries = $derived(this.applyFilter(this.monthEntries));
    private loadedMonth = "";

    private applyFilter(entries: AiringEntry[]) {
        if (!this.myListOnly) return entries;
        return entries.filter(e => {
            const entry = listStore.entries.find(le => le.cid === e.fullContent.content.cid);
            return entry?.status === "CURRENT" || entry?.status === "PLANNING";
        });
    }

    upcoming = $derived(this.filteredEntries.filter(e => getMs(e.airingAt) > Date.now()));
    aired    = $derived(this.filteredEntries.filter(e => getMs(e.airingAt) <= Date.now()));

    groups = $derived(buildGroups(this.upcoming));

    recentlyAired = $derived<RecentlyAiredItem[]>(
        [...this.aired]
            .sort((a, b) => b.airingAt - a.airingAt)
            .map(e => ({
                card:      toCard(e),
                episode:   e.episode,
                airingAt:  e.airingAt,
                trackerId: e.trackerId,
                hasUnit:   hasSyncedUnit(e),
            }))
    );

    /** The fetched window, so changing "days ahead" refetches. */
    private loadedDaysAhead = 0;

    /** Startup has several callers at once; they share one request. */
    private inflight: Promise<void> | null = null;

    load(force = false): Promise<void> {
        const daysAhead = viewPrefs.data.scheduleDaysAhead;
        const same = daysAhead === this.loadedDaysAhead;
        if (!force && same && this.inflight) return this.inflight;
        if (!force && same && this.entries.length > 0) return Promise.resolve();
        this.loadedDaysAhead = daysAhead;

        const run = this.fetch(daysAhead).finally(() => {
            if (this.inflight === run) this.inflight = null;
        });
        this.inflight = run;
        return run;
    }

    private async fetch(daysAhead: number) {
        this.isLoading = true;
        this.error = null;

        try {
            const entries = await scheduleApi.get({ daysBack: 2, daysAhead });
            if (daysAhead === this.loadedDaysAhead) this.entries = entries;
        } catch (err) {
            if (daysAhead !== this.loadedDaysAhead) return;
            console.error("Failed to load schedule:", err);
            this.error = err as CoreError;
            this.entries = [];
        } finally {
            if (daysAhead === this.loadedDaysAhead) this.isLoading = false;
        }
    }

    async loadMonth(force = false) {
        const { year, month } = this.month;
        const [start, end] = monthGrid(year, month, viewPrefs.data.weekStart);
        const key = `${year}-${month}-${viewPrefs.data.weekStart}`;
        if (!force && key === this.loadedMonth && !this.monthError) return;
        this.loadedMonth = key;

        // The window is relative to now, so past or future months give negative offsets.
        const now = Date.now() / 1000;
        const daysBack  = Math.ceil((now - start.getTime() / 1000) / 86_400);
        const daysAhead = Math.ceil((end.getTime() / 1000 - now) / 86_400);

        this.monthLoading = true;
        this.monthError = null;
        try {
            const entries = await scheduleApi.get({ daysBack, daysAhead });
            if (this.loadedMonth === key) this.monthEntries = entries;
        } catch (err) {
            console.error("Failed to load schedule month:", err);
            if (this.loadedMonth === key) {
                this.monthError = err as CoreError;
                this.monthEntries = [];
            }
        } finally {
            if (this.loadedMonth === key) this.monthLoading = false;
        }
    }

    shiftMonth(delta: number) {
        const d = new Date(this.month.year, this.month.month + delta, 1);
        this.month = { year: d.getFullYear(), month: d.getMonth() };
        this.loadMonth();
    }

    goToToday() {
        this.month = currentMonth();
        this.loadMonth();
    }

    toggleMyList() { this.myListOnly = !this.myListOnly; }
}

export const scheduleStore = new ScheduleStore();