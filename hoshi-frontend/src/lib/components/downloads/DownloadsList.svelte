<script lang="ts">
    import Pause from 'phosphor-svelte/lib/PauseIcon';
    import Play from 'phosphor-svelte/lib/PlayIcon';
    import ArrowClockwise from 'phosphor-svelte/lib/ArrowClockwiseIcon';
    import X from 'phosphor-svelte/lib/XIcon';
    import WifiSlash from 'phosphor-svelte/lib/WifiSlashIcon';
    import HardDrive from 'phosphor-svelte/lib/HardDriveIcon';
    import { buildTauriProxyUrl } from '@/api/proxy';
    import type { DownloadItem } from '@/api/downloads/types';
    import ShowMoreToggle from '@/components/common/ShowMoreToggle.svelte';
    import { formatBytes } from '@/app/storage.svelte';
    import { downloads } from '@/stores/downloads.svelte';
    import { i18n } from '@/stores/i18n.svelte.js';
    import { chapterLabel } from '@/utils/chapterTitle';
    import { displayTitle, shouldBlurNsfw } from '@/utils/episodeRows.svelte';
    import { savedDetailsHref } from '@/utils/savedChapters';

    let { onNavigate }: { onNavigate?: () => void } = $props();

    const RECENT = 10;
    /** Chapters listed per title until it's expanded. */
    const SHOWN = 3;

    const queue = $derived(downloads.queue);
    const recent = $derived(downloads.saved.slice(0, RECENT));
    const canPause = $derived(queue.items.some(i => i.status === 'queued' || i.status === 'downloading'));
    const canResume = $derived(queue.items.some(i => i.status === 'paused'));

    /** One block per title, in the order they download. */
    const groups = $derived.by(() => {
        const byCid = new Map<string, DownloadItem[]>();
        for (const item of queue.items) {
            const items = byCid.get(item.cid);
            if (items) items.push(item);
            else byCid.set(item.cid, [item]);
        }
        return [...byCid].map(([cid, items]) => {
            const title = queue.titles[cid];
            // Failed ones need the user, so they aren't left among the hidden.
            items.sort((a, b) => Number(isUrgent(b)) - Number(isUrgent(a)));
            return { cid, items, title: title ? displayTitle(title.titleI18n, title.title) : '—' };
        });
    });
    const isUrgent = (item: DownloadItem) => item.status === 'downloading' || item.status === 'failed';

    let expanded = $state<Record<string, boolean>>({});

    /** Title whose whole queue is cancelled by the next press, within 3 s. */
    let cancelling = $state<string | null>(null);
    let timer: ReturnType<typeof setTimeout> | undefined;
    $effect(() => () => clearTimeout(timer));

    function cancelAll(cid: string, items: DownloadItem[]) {
        clearTimeout(timer);
        if (cancelling === cid) {
            cancelling = null;
            void downloads.remove(items.map(i => i.id));
            return;
        }
        cancelling = cid;
        timer = setTimeout(() => (cancelling = null), 3000);
    }

    function statusText(item: DownloadItem) {
        const { filesDone, filesTotal } = downloads.progressOf(item);
        const progress = filesTotal ? `${filesDone} / ${filesTotal}` : null;
        switch (item.status) {
            case 'failed': return i18n.t(item.error ?? 'downloads.failed');
            case 'downloading': return progress ?? i18n.t('downloads.downloading');
            case 'paused': return [i18n.t('downloads.paused'), progress].filter(Boolean).join(' · ');
            default: return i18n.t('downloads.queued');
        }
    }

    const actionClass = 'rounded-sm p-1.5 text-muted-foreground outline-none transition-colors hover:bg-muted/60 hover:text-foreground focus-visible:bg-muted/60';
    const headingClass = 'text-xs font-semibold text-muted-foreground';
</script>

{#snippet action(Icon: typeof X, label: string, onclick: () => void)}
    <button type="button" {onclick} aria-label={label} title={label} class={actionClass}>
        <Icon class="size-3.5" />
    </button>
{/snippet}

<div class="min-h-0 flex-1 overflow-y-auto overscroll-contain">
    {#if queue.items.length > 0}
        <section class="p-3">
            <div class="flex min-h-7 items-center justify-between gap-2">
                <h3 class={headingClass}>{i18n.t('downloads.queue')} · {queue.items.length}</h3>
                {#if canPause || canResume}
                    <button
                            type="button"
                            onclick={() => canPause ? downloads.pause() : downloads.resume()}
                            class="flex items-center gap-1.5 rounded-sm px-2 py-1 text-xs font-semibold text-muted-foreground outline-none transition-colors hover:bg-muted/60 hover:text-foreground focus-visible:bg-muted/60"
                    >
                        {#if canPause}<Pause class="size-3.5" />{:else}<Play class="size-3.5" />{/if}
                        {i18n.t(canPause ? 'downloads.pause_all' : 'downloads.resume_all')}
                    </button>
                {/if}
            </div>

            {#if queue.waiting}
                {@const Icon = queue.waiting === 'offline' ? WifiSlash : HardDrive}
                <p class="mt-2 flex items-start gap-2 rounded-sm bg-muted/50 px-2.5 py-2 text-xs leading-snug text-muted-foreground">
                    <Icon class="mt-px size-4 shrink-0" />
                    {i18n.t(queue.waiting === 'offline' ? 'downloads.waiting_offline' : 'downloads.waiting_low_disk')}
                </p>
            {/if}

            {#each groups as group (group.cid)}
                <div class="mt-3">
                    <div class="flex items-center gap-2">
                        <a
                                href="/c/{group.cid}"
                                draggable="false"
                                onclick={() => onNavigate?.()}
                                class="min-w-0 flex-1 truncate text-sm font-semibold outline-none hover:text-primary focus-visible:text-primary"
                        >
                            {group.title}
                        </a>
                        {#if group.items.length > 1}
                            {@const armed = cancelling === group.cid}
                            <button
                                    type="button"
                                    onclick={() => cancelAll(group.cid, group.items)}
                                    class="shrink-0 rounded-sm px-2 py-1 text-xs font-semibold outline-none transition-colors
                                           {armed ? 'bg-destructive text-destructive-foreground' : 'text-muted-foreground hover:bg-muted/60 hover:text-foreground focus-visible:bg-muted/60'}"
                            >
                                {i18n.t(armed ? 'downloads.confirm_cancel' : 'downloads.cancel_all')}
                            </button>
                        {/if}
                    </div>
                    <ul>
                        {#each expanded[group.cid] ? group.items : group.items.slice(0, SHOWN) as item (item.id)}
                            {@const { filesDone, filesTotal } = downloads.progressOf(item)}
                            {@const ids = [item.id]}
                            <li class="flex items-center gap-1 py-1">
                                <div class="min-w-0 flex-1">
                                    <p class="truncate text-xs font-medium">{chapterLabel({ number: item.number, title: item.title }).title}</p>
                                    <p class="truncate text-[11px] {item.status === 'failed' ? 'text-destructive' : 'text-muted-foreground'}" title={statusText(item)}>
                                        {statusText(item)}
                                    </p>
                                    {#if filesTotal && item.status !== 'failed' && item.status !== 'queued'}
                                        <div class="mt-1 h-1 overflow-hidden rounded-full bg-primary/15">
                                            <div
                                                    class="h-full rounded-full transition-[width] duration-300 {item.status === 'paused' ? 'bg-muted-foreground/40' : 'bg-primary'}"
                                                    style="width: {(100 * filesDone) / filesTotal}%"
                                            ></div>
                                        </div>
                                    {/if}
                                </div>
                                {#if item.status === 'failed'}
                                    {@render action(ArrowClockwise, i18n.t('downloads.retry'), () => downloads.retry(ids))}
                                {:else if item.status === 'paused'}
                                    {@render action(Play, i18n.t('downloads.resume'), () => downloads.resume(ids))}
                                {:else}
                                    {@render action(Pause, i18n.t('downloads.pause'), () => downloads.pause(ids))}
                                {/if}
                                {@render action(X, i18n.t('downloads.cancel'), () => downloads.remove(ids))}
                            </li>
                        {/each}
                    </ul>
                    {#if group.items.length > SHOWN}
                        <div class="-ml-2 flex">
                            <ShowMoreToggle bind:expanded={() => !!expanded[group.cid], v => (expanded[group.cid] = v)} total={group.items.length} />
                        </div>
                    {/if}
                </div>
            {/each}
        </section>
    {/if}

    {#if recent.length > 0}
        <section class="p-1.5 {queue.items.length > 0 ? 'border-t border-border/40' : ''}">
            <div class="flex items-center justify-between gap-2 pl-1.5 pb-1">
                <h3 class={headingClass}>{i18n.t('downloads.source')}</h3>
                <a
                        href="/settings?tab=storage"
                        draggable="false"
                        onclick={() => onNavigate?.()}
                        class="rounded-sm px-2 py-1 text-xs font-semibold text-muted-foreground outline-none transition-colors hover:bg-muted/60 hover:text-foreground focus-visible:bg-muted/60"
                >
                    {i18n.t('home.see_all')}
                </a>
            </div>
            <ul>
                {#each recent as title (title.cid)}
                    <li>
                        <a
                                href={savedDetailsHref(title.cid)}
                                draggable="false"
                                onclick={() => onNavigate?.()}
                                class="flex items-center gap-3 rounded-sm p-1.5 outline-none transition-colors hover:bg-muted/40 focus-visible:bg-muted/40"
                        >
                            <span class="aspect-2/3 w-8 shrink-0 overflow-hidden rounded-sm bg-muted">
                                {#if title.savedCover}
                                    <img
                                            src={buildTauriProxyUrl({ url: title.savedCover })}
                                            alt=""
                                            class="size-full object-cover {shouldBlurNsfw(title.nsfw) ? 'blur-sm' : ''}"
                                    />
                                {/if}
                            </span>
                            <span class="min-w-0">
                                <span class="line-clamp-2 text-sm font-medium leading-snug">{displayTitle(title.titleI18n, title.title)}</span>
                                <span class="block truncate text-[11px] text-muted-foreground">
                                    <bdi>{i18n.t('downloads.chapters_count', { count: title.itemCount })}</bdi> · <bdi>{formatBytes(title.sizeBytes)}</bdi>
                                </span>
                            </span>
                        </a>
                    </li>
                {/each}
            </ul>
        </section>
    {/if}
</div>
