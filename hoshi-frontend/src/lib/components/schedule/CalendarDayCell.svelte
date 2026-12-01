<script lang="ts">
    import type { AiringEntry } from "@/api/schedule/types";
    import SmartImage from "@/components/common/SmartImage.svelte";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { viewPrefs } from "@/stores/viewPrefs.svelte";
    import { getCardTitle, getCardShouldBlur, normalizeFullContent } from "@/utils/normalize";

    let { date, items, isToday, outside }: {
        date: Date,
        items: AiringEntry[],
        isToday: boolean,
        outside: boolean,
    } = $props();

    // Entries past the cell's fold render as it is scrolled, so busy days stay cheap.
    const STEP = 6;
    let shown = $state(STEP);
    const visible = $derived(items.slice(0, shown));

    let list: HTMLDivElement | undefined = $state();

    function fill() {
        if (list && shown < items.length && list.scrollTop + list.clientHeight >= list.scrollHeight - 64) shown += STEP;
    }

    // A tall cell can show more than one step without scrolling, so keep filling until it overflows.
    $effect(() => {
        visible;
        requestAnimationFrame(fill);
    });

    $effect(() => {
        if (!list) return;
        const ro = new ResizeObserver(fill);
        ro.observe(list);
        return () => ro.disconnect();
    });

    const ms = (ts: number) => (ts > 1e11 ? ts : ts * 1000);
</script>

<div class="flex min-h-0 flex-col bg-background p-2 {outside ? 'opacity-40' : ''}">
    <div class="mb-1.5 flex shrink-0 items-center gap-2">
        <span class="grid size-7 place-items-center rounded-full text-sm font-bold tabular-nums
                     {isToday ? 'bg-primary text-primary-foreground' : 'text-foreground/80'}">
            {date.getDate()}
        </span>
        {#if items.length}
            <span class="text-[10px] font-semibold text-muted-foreground">{items.length}</span>
        {/if}
    </div>
    <!-- Busy days scroll inside the cell. -->
    <div bind:this={list} class="thin-scrollbar min-h-0 flex-1 space-y-1.5 overflow-y-auto overscroll-contain pr-0.5" onscroll={fill}>
        {#each visible as entry (`${entry.trackerId}-${entry.episode}`)}
            {@const card = normalizeFullContent(entry.fullContent)}
            {@const at = ms(entry.airingAt)}
            <a href={card.href} class="flex items-center gap-2 rounded-sm p-1 transition-colors hover:bg-muted/50 {at <= Date.now() ? 'opacity-60' : ''}">
                <div class="relative h-12 w-8 shrink-0 overflow-hidden rounded-sm bg-muted">
                    <SmartImage src={card.cover} alt="" imageHeaders={card.imageHeaders} shouldBlur={getCardShouldBlur(card)} />
                </div>
                <div class="min-w-0">
                    <p class="line-clamp-2 text-xs font-semibold leading-tight">{getCardTitle(card)}</p>
                    <p class="mt-0.5 text-[10px] font-medium text-muted-foreground tabular-nums">
                        {i18n.t("schedule.episode_number", { num: entry.episode })} · {viewPrefs.formatTime(at)}
                    </p>
                </div>
            </a>
        {/each}
    </div>
</div>

<style>
    .thin-scrollbar {
        scrollbar-width: thin;
        scrollbar-color: color-mix(in srgb, var(--foreground) 20%, transparent) transparent;
    }
</style>
