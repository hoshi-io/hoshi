<script lang="ts">
    import { onMount, tick } from 'svelte';
    import RefreshCw from 'phosphor-svelte/lib/ArrowsClockwiseIcon';
    import ArrowUp from 'phosphor-svelte/lib/ArrowUpIcon';
    import { torrentApi } from '@/api/torrent/torrent';
    import type { FoundTorrent } from '@/api/torrent/types';
    import type { WatchState } from '@/app/watch.svelte.js';
    import { i18n } from '@/stores/i18n.svelte.js';
    import { Spinner } from '@/components/ui/spinner';
    import { bySeeders, torrentSize, torrentTags } from '@/utils/torrentTags';

    let {
        pageState,
        onpick
    }: {
        pageState: WatchState;
        onpick: () => void;
    } = $props();

    // No text input on TV: it always runs the usual searches for the episode.
    const query = pageState.torrentSearchQuery();

    let results = $state.raw<FoundTorrent[]>([]);
    /** Also other episodes. */
    let all = $state(false);
    let loading = $state(false);
    let error = $state<string | null>(null);
    let searched = $state(false);
    let list = $state<HTMLElement>();
    let seq = 0;

    const fitting = $derived(results.filter(t => t.fits));
    const shown = $derived(all || fitting.length === 0 ? results : fitting);

    async function search() {
        if (!pageState.selectedExtension) {
            searched = true;
            return;
        }
        const mine = ++seq;
        loading = true;
        error = null;
        try {
            const res = await torrentApi.search(pageState.selectedExtension, pageState.cid, pageState.epNumber, null);
            if (mine !== seq) return;
            results = res.sort(bySeeders);
        } catch (e: any) {
            if (mine !== seq) return;
            error = e?.key ? i18n.t(e.key) : i18n.t('error.system.unknown');
            results = [];
        } finally {
            if (mine === seq) {
                loading = false;
                searched = true;
            }
        }
    }

    onMount(() => {
        void search();
    });

    async function showAll() {
        all = true;
        await tick();
        // The button is gone now, and the remote needs something focused.
        list?.querySelector<HTMLElement>('[data-sn]')?.focus();
    }

    function pick(t: FoundTorrent) {
        onpick();
        void pageState.chooseTorrent(t);
    }
</script>

<div class="space-y-4">
    <div class="flex items-center justify-between gap-3">
        <p class="min-w-0 flex-1 truncate text-sm font-semibold text-white/60">{query}</p>
        <button
                type="button"
                data-sn
                disabled={loading}
                onclick={search}
                class="flex h-11 shrink-0 items-center gap-2 rounded-lg bg-white/10 px-4 text-sm font-bold outline-none
                       focus:bg-white focus:text-black focus:ring-4 focus:ring-primary/60 disabled:opacity-40"
        >
            <RefreshCw class="size-4" />
            {i18n.t('watch.torrent_search')}
        </button>
    </div>

    {#if loading}
        <div class="flex justify-center py-10"><Spinner class="size-10 animate-spin text-primary" /></div>
    {:else if error}
        <p class="py-8 text-center text-base text-destructive">{error}</p>
    {:else if searched && results.length === 0}
        <p class="py-8 text-center text-base text-white/60">{i18n.t('watch.torrent_no_results')}</p>
    {:else}
        <ul bind:this={list} class="flex flex-col gap-2">
            {#each shown as t (t.id)}
                {@const tags = torrentTags(t)}
                <li>
                    <button
                            type="button"
                            data-sn
                            onclick={() => pick(t)}
                            class="flex w-full items-center gap-4 rounded-lg bg-white/5 p-4 text-left outline-none focus:bg-white focus:text-black focus:ring-4 focus:ring-primary/60"
                    >
                        <span class="w-16 shrink-0 text-center text-base font-bold tabular-nums">{t.parsed.resolution ?? '—'}</span>
                        <span class="min-w-0 flex-1">
                            <span class="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm">
                                {#if t.parsed.group}<span class="max-w-full truncate text-base font-semibold">{t.parsed.group}</span>{/if}
                                {#if tags.pack}
                                    <span class="rounded bg-primary px-2 py-0.5 font-bold text-primary-foreground">{tags.pack}</span>
                                {:else if tags.episode}
                                    <span class="font-semibold">{tags.episode}</span>
                                {/if}
                                {#each tags.details as tag (tag)}<span class="opacity-70">{tag}</span>{/each}
                            </span>
                            <span class="mt-1 line-clamp-2 text-sm leading-snug break-words opacity-70">{t.title}</span>
                        </span>
                        <span class="flex shrink-0 flex-col items-end gap-1 text-sm tabular-nums">
                            {#if torrentSize(t)}<span class="font-semibold">{torrentSize(t)}</span>{/if}
                            {#if t.seeders != null}
                                <span class="flex items-center gap-1 opacity-70"><ArrowUp weight="bold" class="size-3.5" />{t.seeders}</span>
                            {/if}
                        </span>
                    </button>
                </li>
            {/each}
            {#if shown.length < results.length}
                <li>
                    <button
                            type="button"
                            data-sn
                            onclick={showAll}
                            class="w-full rounded-lg bg-white/5 p-4 text-center text-base font-semibold outline-none focus:bg-white focus:text-black focus:ring-4 focus:ring-primary/60"
                    >
                        {i18n.t('content.show_all')} · {results.length}
                    </button>
                </li>
            {/if}
        </ul>
    {/if}
</div>