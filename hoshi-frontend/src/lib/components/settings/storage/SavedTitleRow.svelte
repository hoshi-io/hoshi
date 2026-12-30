<script lang="ts">
    import CaretRight from 'phosphor-svelte/lib/CaretRightIcon';
    import CheckCircle from 'phosphor-svelte/lib/CheckCircleIcon';
    import { downloadsApi } from "@/api/downloads/downloads";
    import type { DownloadItem, SavedTitle } from "@/api/downloads/types";
    import { formatBytes, t } from "@/app/storage.svelte.js";
    import ConfirmButton from "@/components/common/ConfirmButton.svelte";
    import { downloads } from "@/stores/downloads.svelte";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { chapterLabel } from "@/utils/chapterTitle";
    import { displayTitle } from "@/utils/episodeRows.svelte";
    import { extensionName, savedDetailsHref } from "@/utils/savedChapters";

    let { title, finishedIds }: { title: SavedTitle; finishedIds: Set<number> } = $props();

    let expanded = $state(false);
    let chapters = $state.raw<DownloadItem[]>([]);

    const name = $derived(displayTitle(title.titleI18n, title.title));
    const several = $derived(new Set(chapters.map(c => c.extension)).size > 1);

    const savedOnes = async () => (await downloadsApi.getTitle(title.cid)).filter(d => d.status === "done");

    $effect(() => {
        if (!expanded) return;
        void downloads.version;
        let stale = false;
        savedOnes()
            .then(list => { if (!stale) chapters = list; })
            .catch(e => console.error("Failed to load saved chapters", e));
        return () => { stale = true; };
    });

    /** Leaves what is still in the queue. */
    async function removeTitle() {
        await downloads.remove((await savedOnes()).map(c => c.id));
    }
</script>

<div>
    <!-- The whole row expands; the title and the delete button sit above that button. -->
    <div class="relative flex items-center gap-3 px-4 py-2.5 transition-colors hover:bg-muted/20">
        <button
                type="button"
                class="absolute inset-0 outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-primary/40"
                aria-expanded={expanded}
                aria-label={name}
                onclick={() => (expanded = !expanded)}
        ></button>
        <CaretRight class="pointer-events-none size-4 shrink-0 text-muted-foreground transition-transform duration-200 {expanded ? 'rotate-90' : ''}" />
        <div class="pointer-events-none min-w-0 flex-1">
            <p class="truncate text-sm font-medium">
                <a href={savedDetailsHref(title.cid)} class="pointer-events-auto relative hover:text-primary hover:underline">{name}</a>
            </p>
            <p class="truncate text-xs text-muted-foreground">{i18n.t('downloads.chapters_count', { count: title.itemCount })}</p>
        </div>
        <span class="pointer-events-none shrink-0 text-sm tabular-nums text-muted-foreground">{formatBytes(title.sizeBytes)}</span>
        <div class="relative">
            <ConfirmButton iconOnly label={t('delete_entry')} onconfirm={removeTitle} />
        </div>
    </div>

    {#if expanded && chapters.length > 0}
        <ul class="max-h-80 overflow-y-auto overscroll-contain border-t border-border/40 bg-muted/10 py-1 pl-11 pr-4">
            {#each chapters as chapter (chapter.id)}
                {@const { title: main, subtitle } = chapterLabel({ number: chapter.number, title: chapter.title })}
                {@const meta = [subtitle, several ? extensionName(chapter.extension) : null].filter(Boolean).join(" · ")}
                <li class="flex items-center gap-3 text-xs">
                    <span class="min-w-0 flex-1 truncate">
                        {main}{#if meta}<span class="text-muted-foreground"> · {meta}</span>{/if}
                    </span>
                    {#if finishedIds.has(chapter.id)}
                        <span class="shrink-0 text-muted-foreground" title={t('finished')}>
                            <CheckCircle class="size-3.5" aria-label={t('finished')} />
                        </span>
                    {/if}
                    <span class="shrink-0 tabular-nums text-muted-foreground">{formatBytes(chapter.sizeBytes)}</span>
                    <ConfirmButton iconOnly label={t('delete_entry')} onconfirm={() => downloads.remove([chapter.id])} />
                </li>
            {/each}
        </ul>
    {/if}
</div>
