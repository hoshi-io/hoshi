<script lang="ts">
    import type { AiringEntry } from "@/api/schedule/types";
    import { scheduleStore, monthGrid } from "@/app/schedule.svelte.js";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { viewPrefs } from "@/stores/viewPrefs.svelte";
    import { getCardTitle, getCardShouldBlur, normalizeFullContent } from "@/utils/normalize";
    import SmartImage from "@/components/common/SmartImage.svelte";
    import CardWrapper from "@/components/card/CardWrapper.svelte";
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

    // A compact month grid plus the picked day's list: stacked on narrow screens, side by side on wide ones.
    let selectedKey = $state(todayKey);
    const allDays = $derived(weeks.flat());
    const selectedDay = $derived(
        allDays.find(d => d.key === selectedKey && !d.outside)
        ?? allDays.find(d => !d.outside && d.isToday)
        ?? allDays.find(d => !d.outside && d.items.length)
        ?? allDays.find(d => !d.outside)
    );

    // Same breakpoint as the side-by-side layout (lg): cards beside the calendar, rows under it.
    let innerWidth = $state(0);
    const wide = $derived(innerWidth >= 1024);

    let now = $state(Date.now());
    $effect(() => {
        const id = setInterval(() => (now = Date.now()), 60_000);
        return () => clearInterval(id);
    });

    const comingUp = $derived(
        isCurrentMonth
            ? scheduleStore.filteredMonthEntries
                .filter(e => ms(e.airingAt) > now)
                .sort((a, b) => a.airingAt - b.airingAt)
                .slice(0, 5)
            : []
    );

    function countdown(at: number) {
        const rtf = new Intl.RelativeTimeFormat(i18n.locale, { numeric: "auto" });
        const minutes = Math.max(1, Math.round((at - now) / 60_000));
        if (minutes < 60) return rtf.format(minutes, "minute");
        if (minutes < 24 * 60) return rtf.format(Math.round(minutes / 60), "hour");
        return rtf.format(Math.round(minutes / (24 * 60)), "day");
    }

    $effect(() => {
        scheduleStore.month;
        viewPrefs.data.weekStart;
        untrack(() => scheduleStore.loadMonth());
    });
</script>

<svelte:window bind:innerWidth />

<div in:fade={{ duration: 300 }}>
    {#if scheduleStore.monthError}
        <div class="flex flex-col items-center gap-3 rounded-sm border border-dashed border-destructive/30 bg-destructive/5 py-16 text-center">
            <p class="font-semibold text-destructive">{i18n.t(scheduleStore.monthError.key)}</p>
            <Button variant="outline" size="sm" class="rounded-sm" onclick={() => scheduleStore.loadMonth(true)}>{i18n.t("reader.retry")}</Button>
        </div>
    {:else}
        <div class="lg:grid lg:grid-cols-[320px_minmax(0,1fr)] lg:items-start lg:gap-10 xl:grid-cols-[360px_minmax(0,1fr)] xl:gap-12">
            <div class="mx-auto w-full max-w-md space-y-3 lg:sticky lg:top-24 lg:mx-0 lg:max-w-none">
                <div class="flex items-center gap-2">
                    <Button variant="ghost" size="icon" class="size-9 rounded-sm" title={monthLabel(-1)} aria-label={monthLabel(-1)} onclick={() => scheduleStore.shiftMonth(-1)}>
                        <CaretLeft class="size-4" />
                    </Button>
                    <h2 class="min-w-0 flex-1 truncate text-center text-lg font-bold capitalize tracking-tight">{monthLabel(0)}</h2>
                    <Button variant="ghost" size="icon" class="size-9 rounded-sm" title={monthLabel(1)} aria-label={monthLabel(1)} onclick={() => scheduleStore.shiftMonth(1)}>
                        <CaretRight class="size-4" />
                    </Button>
                </div>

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

                <div class="flex h-9 items-center justify-center gap-2">
                    {#if !isCurrentMonth}
                        <Button variant="outline" size="sm" class="h-8 rounded-sm" onclick={() => { selectedKey = todayKey; scheduleStore.goToToday(); }}>
                            {i18n.t("schedule.today")}
                        </Button>
                    {/if}
                    {#if scheduleStore.monthLoading}
                        <Spinner class="size-4 text-muted-foreground" />
                    {/if}
                </div>

                {#if wide && comingUp.length}
                    <div class="space-y-1 border-t border-border/40 pt-4">
                        <p class="pb-1 text-[11px] font-bold uppercase tracking-widest text-muted-foreground">{i18n.t("schedule.coming_up")}</p>
                        {#each comingUp as entry (`${entry.trackerId}-${entry.episode}`)}
                            {@const card = normalizeFullContent(entry.fullContent)}
                            {@const at = ms(entry.airingAt)}
                            <a href={card.href} class="flex items-center gap-3 rounded-sm p-1.5 transition-colors hover:bg-muted/40">
                                <div class="relative h-14 w-10 shrink-0 overflow-hidden rounded-sm bg-muted">
                                    <SmartImage src={card.cover} alt="" imageHeaders={card.imageHeaders} shouldBlur={getCardShouldBlur(card)} />
                                </div>
                                <div class="min-w-0 flex-1">
                                    <p class="truncate text-sm font-semibold">{getCardTitle(card)}</p>
                                    <p class="mt-0.5 truncate text-xs text-muted-foreground tabular-nums">
                                        {i18n.t("schedule.episode_number", { num: entry.episode })} · {countdown(at)}
                                    </p>
                                </div>
                                <span class="shrink-0 text-xs font-semibold tabular-nums text-primary">{viewPrefs.formatTime(at)}</span>
                            </a>
                        {/each}
                    </div>
                {/if}
            </div>

            {#if selectedDay}
                <div class="mt-2 border-t border-border/40 pt-4 lg:mt-0 lg:border-t-0 lg:pt-0">
                    <h3 class="pb-3 text-sm font-semibold capitalize text-muted-foreground lg:pb-5 lg:pt-3 lg:text-2xl lg:font-bold lg:tracking-tight lg:text-foreground">
                        {selectedDay.date.toLocaleDateString(i18n.locale, { weekday: "long", month: "long", day: "numeric" })}
                    </h3>

                    {#if !selectedDay.items.length}
                        <p class="py-6 text-center text-sm text-muted-foreground lg:py-16">{i18n.t("schedule.nothing_airing")}</p>
                    {:else if wide}
                        <div class="grid grid-cols-3 gap-4 xl:grid-cols-4 2xl:grid-cols-6">
                            {#each selectedDay.items as entry (`${entry.trackerId}-${entry.episode}`)}
                                {@const at = ms(entry.airingAt)}
                                <CardWrapper {...normalizeFullContent(entry.fullContent)} disablePreview={true}>
                                    {#snippet overlay()}
                                        <div class="flex w-full items-end justify-between px-2 pb-2" style="padding-top: 2rem;">
                                            <span class="text-[10px] font-black uppercase tracking-wider text-white">
                                                {i18n.t("schedule.episode_number", { num: entry.episode })}
                                            </span>
                                            <span class="rounded-sm px-2 py-1 text-[10px] font-bold backdrop-blur-sm {at <= now ? 'bg-black/60 text-white/80' : 'bg-primary/90 text-primary-foreground'}">
                                                {viewPrefs.formatTime(at)}
                                            </span>
                                        </div>
                                    {/snippet}
                                </CardWrapper>
                            {/each}
                        </div>
                    {:else}
                        <div class="space-y-1">
                            {#each selectedDay.items as entry (`${entry.trackerId}-${entry.episode}`)}
                                {@const card = normalizeFullContent(entry.fullContent)}
                                {@const at = ms(entry.airingAt)}
                                <a href={card.href} class="flex items-center gap-3 rounded-sm p-1.5 transition-colors active:bg-muted/50">
                                    <div class="relative h-16 w-11 shrink-0 overflow-hidden rounded-sm bg-muted">
                                        <SmartImage src={card.cover} alt="" imageHeaders={card.imageHeaders} shouldBlur={getCardShouldBlur(card)} />
                                    </div>
                                    <div class="min-w-0 flex-1">
                                        <p class="line-clamp-2 text-sm font-semibold leading-snug">{getCardTitle(card)}</p>
                                        <p class="mt-0.5 text-xs text-muted-foreground tabular-nums">
                                            {i18n.t("schedule.episode_number", { num: entry.episode })}
                                        </p>
                                    </div>
                                    <span class="shrink-0 text-xs font-semibold tabular-nums {at <= now ? 'text-muted-foreground' : 'text-primary'}">{viewPrefs.formatTime(at)}</span>
                                </a>
                            {/each}
                        </div>
                    {/if}
                </div>
            {/if}
        </div>
    {/if}
</div>
