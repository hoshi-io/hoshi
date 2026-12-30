<script lang="ts">
    import { page } from "$app/state";
    import type { FullContent } from "@/api/content/types";
    import type { AnimeProgress } from "@/api/progress/types";
    import { extensions } from "@/stores/extensions.svelte.js";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { useTitleDownloads } from "@/stores/titleDownloads.svelte";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";
    import DownloadButton from "@/components/downloads/DownloadButton.svelte";
    import SaveEpisodes from "@/components/downloads/SaveEpisodes.svelte";
    import {useEpisodeList} from "@/components/content/episodeGrid.svelte.js";
    import EpisodeCard from "@/components/card/EpisodeCard.svelte";
    import Check from 'phosphor-svelte/lib/CheckIcon';
    import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon';
    import type { ResumeTarget } from "@/app/content.svelte";
    import { downloadStatusText } from "@/utils/savedEpisodes";
    import { isSavedOnly } from "@/utils/savedChapters";

    let { content, epsOrChapters, duration, progress = [], isMovie = false, resume = $bindable(null) }: {
        content: FullContent,
        epsOrChapters?: number | null,
        duration?: number | null,
        progress?: AnimeProgress[],
        /** Nothing to list, only whether it's saved. */
        isMovie?: boolean,
        resume?: ResumeTarget | null,
    } = $props();

    const cid = $derived(content.content.cid);

    const own = useTitleDownloads(() => cid);
    const downloadOf = $derived(new Map(own.items?.map(d => [d.number, d])));
    const saved = $derived(new Set(own.items?.filter(d => d.status === "done").map(d => d.number)));
    const watched = $derived(new Set(progress.filter(p => p.completed).map(p => p.episode)));
    /** Episodes come from torrents only. */
    const canSave = $derived(extensions.torrent.length > 0);

    let downloadedOnly = $state(false);
    let openedUrl = "";
    $effect(() => {
        if (!own.items) return;
        // Coming from the downloads popup. Once per visit: it can still be turned off after.
        if (openedUrl !== page.url.href) {
            openedUrl = page.url.href;
            downloadedOnly = isSavedOnly(page.url);
        }
        if (saved.size === 0) downloadedOnly = false;
    });

    const list = useEpisodeList({
        cid: () => cid,
        units: () => content.contentUnits,
        total: () => epsOrChapters,
        duration: () => duration,
        progress: () => progress,
        only: () => downloadedOnly ? saved : null,
        enabled: () => !isMovie,
    });

    // Without thumbnails (most extension-only shows) the cards would be empty boxes.
    const compact = $derived(!list.episodes.some(ep => ep.thumbnail));

    $effect(() => {
        resume = list.episodes.length
            ? { number: list.resumeEpisode, href: list.resumeHref, started: progress.length > 0 }
            : null;
    });

    const arcItems = $derived(
        list.arcs?.map((arc, i) => ({ value: String(i), label: arc.label })) ?? []
    );

    let saver = $state<ReturnType<typeof SaveEpisodes>>();

    /** The first one left to watch and save: its torrent decides where the list starts. */
    function saveSeveral() {
        const next = list.episodes.find(ep => !watched.has(ep.number) && !saved.has(ep.number));
        return saver?.show(next?.number ?? list.resumeEpisode, true);
    }
</script>

{#snippet saveButton(number: number, className: string)}
    {@const item = downloadOf.get(number)}
    {#if item || canSave}
        <DownloadButton
                {item}
                saveLabel={i18n.t('downloads.save_episode')}
                onSave={() => saver?.show(number, false)}
                class={className}
        />
    {/if}
{/snippet}

{#if isMovie}
    {@const item = downloadOf.get(1)}
    {#if item}
        <div class="flex w-fit max-w-full items-center gap-2 rounded-sm border border-border/40 bg-muted/20 py-0.5 pl-4 pr-1">
            <span class="min-w-0 truncate text-sm font-medium" title={downloadStatusText(item)}>{downloadStatusText(item)}</span>
            {@render saveButton(1, "size-9")}
        </div>
    {:else if canSave}
        <button
                type="button"
                onclick={() => saver?.show(1, false)}
                class="flex h-10 w-fit items-center gap-3 rounded-sm border border-input bg-muted/50 px-4 text-sm font-medium outline-none transition-colors hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring"
        >
            <DownloadSimple class="size-4.5" />
            {i18n.t('downloads.save_episode')}
        </button>
    {/if}
{:else}
<div class="space-y-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
        <h2 class="text-base md:text-lg font-bold tracking-tight">
            {i18n.t('content.episodes_title')}
            {#if epsOrChapters}
                <span class="text-muted-foreground/50 font-medium">· {epsOrChapters}</span>
            {/if}
        </h2>

        <div class="flex flex-wrap items-center gap-2">
            {#if saved.size > 0}
                <button
                        type="button"
                        aria-pressed={downloadedOnly}
                        onclick={() => (downloadedOnly = !downloadedOnly)}
                        class="h-8 rounded-sm border px-3 text-xs font-medium outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring
                               {downloadedOnly ? 'border-primary bg-primary text-primary-foreground' : 'border-input bg-muted/50 hover:bg-muted'}"
                >
                    {i18n.t('downloads.source')}<span class="tabular-nums opacity-60">&nbsp;· {saved.size}</span>
                </button>
            {/if}
            {#if canSave && !downloadedOnly && list.episodes.length > 1}
                <button
                        type="button"
                        onclick={saveSeveral}
                        class="flex h-8 shrink-0 items-center gap-2 rounded-sm border border-input bg-muted/50 px-3 text-xs font-medium outline-none transition-colors hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring"
                >
                    <DownloadSimple class="size-4" />
                    {i18n.t('downloads.save_several')}
                </button>
            {/if}
            {#if list.arcs}
                <ResponsiveSelect
                        bind:value={() => String(list.selectedArc), (v) => (list.selectedArc = Number(v))}
                        items={arcItems}
                        placeholder="..."
                        class="w-auto min-w-[7rem] h-8 text-xs rounded-sm"
                />
            {/if}
        </div>
    </div>

    {#if compact}
    <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-6 lg:grid-cols-8 xl:grid-cols-10 gap-2">
        {#each list.visible as row (row.number)}
            <div class="relative">
                <a
                        href={row.href}
                        title={row.title ?? row.label}
                        class="relative flex h-16 flex-col justify-center overflow-hidden rounded-md border px-3 transition-colors hover:bg-muted/50
                               {row.isResume ? 'border-primary/60 bg-primary/10' : 'border-border/40 bg-muted/20'}
                               {row.completed ? 'opacity-50' : ''}"
                >
                    <span class="flex items-center gap-1.5 text-sm font-bold tabular-nums">
                        {row.number}
                        {#if row.completed}<Check class="size-3.5 text-primary" weight="bold" />{/if}
                    </span>
                    {#if row.title}
                        <span class="truncate text-xs text-muted-foreground">{row.title}</span>
                    {:else if row.tag}
                        <span class="truncate text-xs font-semibold text-primary">{row.tag}</span>
                    {/if}
                    {#if row.pct}
                        <span class="absolute inset-x-0 bottom-0 h-0.5 bg-primary" style="width: {row.pct}%"></span>
                    {/if}
                </a>
                <div class="absolute right-0.5 top-0.5">{@render saveButton(row.number, "size-8")}</div>
            </div>
        {/each}
    </div>
    {:else}
    <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-x-3 gap-y-6">
        {#each list.visible as row (row.number)}
            <div class="@container relative">
                <EpisodeCard
                        stacked
                        nativeImg
                        playOnHover
                        href={row.href}
                        image={row.thumbnail}
                        alt={row.title ?? `${i18n.t('content.eps_short')} ${row.number}`}
                        episode={row.label}
                        episodeTitle={row.title}
                        tag={row.tag}
                        subtext={row.timestamp}
                        badge={row.duration}
                        progress={row.pct ?? 0}
                        completed={row.completed}
                        highlight={row.isResume}
                        placeholder={String(row.number)}
                />
                <!-- On the "Episode 5" line, right under the 16:9 image. -->
                <div class="absolute -right-1 top-[calc(56.25cqw+0.125rem)]">{@render saveButton(row.number, "size-8")}</div>
            </div>
        {/each}
    </div>
    {/if}
</div>
{/if}

<SaveEpisodes bind:this={saver} {content} {watched} {downloadOf} />
