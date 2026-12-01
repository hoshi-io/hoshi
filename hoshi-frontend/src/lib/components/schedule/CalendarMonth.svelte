<script lang="ts">
    import type { AiringEntry } from "@/api/schedule/types";
    import { scheduleStore, monthGrid } from "@/app/schedule.svelte.js";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { layoutState } from "@/stores/layout.svelte.js";
    import { viewPrefs } from "@/stores/viewPrefs.svelte";
    import { getCardTitle, getCardShouldBlur, normalizeFullContent } from "@/utils/normalize";
    import SmartImage from "@/components/common/SmartImage.svelte";
    import CalendarDayCell from "@/components/schedule/CalendarDayCell.svelte";
    import { Button } from "@/components/ui/button";
    import { Spinner } from "@/components/ui/spinner";
    import CaretLeft from "phosphor-svelte/lib/CaretLeftIcon";
    import CaretRight from "phosphor-svelte/lib/CaretRightIcon";
    import { fade } from "svelte/transition";
    import { untrack } from "svelte";

    const ms = (ts: number) => (ts > 1e11 ? ts : ts * 1000);

    function dayKey(d: Date) {
        return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    }

    const todayKey = dayKey(new Date());

    const weeks = $derived.by(() => {
        const { year, month } = scheduleStore.month;
        const [start, end] = monthGrid(year, month, viewPrefs.data.weekStart);

        const byDay: Record<string, AiringEntry[]> = {};
        for (const e of scheduleStore.filteredMonthEntries) {
            (byDay[dayKey(new Date(ms(e.airingAt)))] ??= []).push(e);
        }

        const rows = [];
        const cursor = new Date(start);
        while (cursor < end) {
            const days = [];
            for (let i = 0; i < 7; i++) {
                const date = new Date(cursor);
                const key = dayKey(date);
                days.push({
                    key,
                    date,
                    isToday: key === todayKey,
                    outside: date.getMonth() !== month,
                    items: (byDay[key] ?? []).sort((a, b) => a.airingAt - b.airingAt),
                });
                cursor.setDate(cursor.getDate() + 1);
            }
            rows.push(days);
        }
        return rows;
    });

    const weekdayNames = $derived(
        Array.from({ length: 7 }, (_, i) =>
            // 2024-01-07 was a Sunday.
            new Date(2024, 0, 7 + ((viewPrefs.data.weekStart + i) % 7)).toLocaleDateString(i18n.locale, { weekday: "short" })
        )
    );

    const monthLabel = (delta: number) =>
        new Date(scheduleStore.month.year, scheduleStore.month.month + delta, 1)
            .toLocaleDateString(i18n.locale, { month: "long", year: "numeric" });

    const isCurrentMonth = $derived.by(() => {
        const now = new Date();
        return scheduleStore.month.year === now.getFullYear() && scheduleStore.month.month === now.getMonth();
    });

    // Mobile: a compact month grid plus the picked day's list below it.
    let selectedKey = $state(todayKey);
    const allDays = $derived(weeks.flat());
    const selectedDay = $derived(
        allDays.find(d => d.key === selectedKey && !d.outside)
        ?? allDays.find(d => !d.outside && d.isToday)
        ?? allDays.find(d => !d.outside && d.items.length)
        ?? allDays.find(d => !d.outside)
    );

    // Desktop: the grid takes the rest of the viewport, so the page itself never scrolls.
    // The page's bottom padding (pb-16) is left out of the height.
    const PAGE_BOTTOM = 64;
    let gridWrap: HTMLDivElement | undefined = $state();
    let gridHeight = $state(0);

    function measure() {
        if (!gridWrap) return;
        const top = gridWrap.getBoundingClientRect().top + window.scrollY;
        gridHeight = Math.max(0, window.innerHeight - top - PAGE_BOTTOM);
    }

    $effect(() => {
        if (!gridWrap) return;
        measure();
        window.addEventListener("resize", measure);
        return () => window.removeEventListener("resize", measure);
    });

    $effect(() => {
        scheduleStore.month;
        viewPrefs.data.weekStart;
        untrack(() => scheduleStore.loadMonth());
    });
</script>

<div class="space-y-4 lg:pl-16" in:fade={{ duration: 300 }}>
    <div class="flex items-center gap-2">
        <Button variant="ghost" size="icon" class="size-9 rounded-sm" title={monthLabel(-1)} aria-label={monthLabel(-1)} onclick={() => scheduleStore.shiftMonth(-1)}>
            <CaretLeft class="size-4" />
        </Button>
        <h2 class="min-w-0 flex-1 truncate text-center text-lg font-bold capitalize tracking-tight sm:flex-none sm:min-w-48">{monthLabel(0)}</h2>
        <Button variant="ghost" size="icon" class="size-9 rounded-sm" title={monthLabel(1)} aria-label={monthLabel(1)} onclick={() => scheduleStore.shiftMonth(1)}>
            <CaretRight class="size-4" />
        </Button>
        {#if !isCurrentMonth}
            <Button variant="outline" size="sm" class="h-9 rounded-sm" onclick={() => { selectedKey = todayKey; scheduleStore.goToToday(); }}>
                {i18n.t("schedule.today")}
            </Button>
        {/if}
        {#if scheduleStore.monthLoading}
            <Spinner class="size-4 text-muted-foreground" />
        {/if}
    </div>

    {#if scheduleStore.monthError}
        <div class="flex flex-col items-center gap-3 rounded-sm border border-dashed border-destructive/30 bg-destructive/5 py-16 text-center">
            <p class="font-semibold text-destructive">{i18n.t(scheduleStore.monthError.key)}</p>
            <Button variant="outline" size="sm" class="rounded-sm" onclick={() => scheduleStore.loadMonth(true)}>{i18n.t("reader.retry")}</Button>
        </div>
    {:else if layoutState.isMobile}
        <div class="grid grid-cols-7 gap-1 transition-opacity {scheduleStore.monthLoading ? 'opacity-50' : ''}">
            {#each weekdayNames as name, i (i)}
                <div class="pb-1 text-center text-[10px] font-bold uppercase tracking-wider text-muted-foreground">{name}</div>
            {/each}
            {#each allDays as day (day.key)}
                {@const selected = selectedDay?.key === day.key}
                <button
                        type="button"
                        disabled={day.outside}
                        onclick={() => (selectedKey = day.key)}
                        aria-pressed={selected}
                        class="flex aspect-square flex-col items-center justify-center gap-1 rounded-sm text-sm tabular-nums transition-colors
                               {day.outside ? 'opacity-30' : 'hover:bg-muted/40'}
                               {selected ? 'bg-primary/10 ring-1 ring-inset ring-primary/40' : ''}"
                >
                    <span class="grid size-7 place-items-center rounded-full font-semibold {day.isToday ? 'bg-primary text-primary-foreground' : ''}">
                        {day.date.getDate()}
                    </span>
                    <span class="h-3 text-[9px] font-semibold leading-none text-muted-foreground">
                        {day.items.length || ""}
                    </span>
                </button>
            {/each}
        </div>

        {#if selectedDay}
            <div class="space-y-1 border-t border-border/40 pt-4">
                <p class="pb-2 text-sm font-semibold capitalize text-muted-foreground">
                    {selectedDay.date.toLocaleDateString(i18n.locale, { weekday: "long", month: "long", day: "numeric" })}
                </p>
                {#each selectedDay.items as entry (`${entry.trackerId}-${entry.episode}`)}
                    {@const card = normalizeFullContent(entry.fullContent)}
                    {@const at = ms(entry.airingAt)}
                    <a href={card.href} class="flex items-center gap-3 rounded-sm p-1.5 transition-colors active:bg-muted/50 {at <= Date.now() ? 'opacity-60' : ''}">
                        <div class="relative h-16 w-11 shrink-0 overflow-hidden rounded-sm bg-muted">
                            <SmartImage src={card.cover} alt="" imageHeaders={card.imageHeaders} shouldBlur={getCardShouldBlur(card)} />
                        </div>
                        <div class="min-w-0 flex-1">
                            <p class="line-clamp-2 text-sm font-semibold leading-snug">{getCardTitle(card)}</p>
                            <p class="mt-0.5 text-xs text-muted-foreground tabular-nums">
                                {i18n.t("schedule.episode_number", { num: entry.episode })}
                            </p>
                        </div>
                        <span class="shrink-0 text-xs font-semibold tabular-nums text-muted-foreground">{viewPrefs.formatTime(at)}</span>
                    </a>
                {:else}
                    <p class="py-6 text-center text-sm text-muted-foreground">{i18n.t("schedule.nothing_airing")}</p>
                {/each}
            </div>
        {/if}
    {:else}
        <div bind:this={gridWrap} class="overflow-x-auto" style:height={gridHeight ? `${gridHeight}px` : undefined}>
            <div
                    class="grid h-full min-h-[32rem] min-w-[980px] grid-cols-7 gap-px overflow-hidden rounded-sm border border-border/50 bg-border/50 transition-opacity {scheduleStore.monthLoading ? 'opacity-50' : ''}"
                    style:grid-template-rows="auto repeat({weeks.length}, minmax(0, 1fr))"
            >
                {#each weekdayNames as name, i (i)}
                    <div class="bg-muted/40 px-3 py-2 text-[11px] font-bold uppercase tracking-widest text-muted-foreground">{name}</div>
                {/each}
                {#each allDays as day (day.key)}
                    <CalendarDayCell date={day.date} items={day.items} isToday={day.isToday} outside={day.outside} />
                {/each}
            </div>
        </div>
    {/if}
</div>
