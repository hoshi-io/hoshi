<script lang="ts">
    import CheckCircle from 'phosphor-svelte/lib/CheckCircleIcon';
    import { goto } from "$app/navigation";
    import { downloadsApi } from "@/api/downloads/downloads";
    import type { DownloadItem, SavedTitle } from "@/api/downloads/types";
    import { formatBytes, t } from "@/app/storage.svelte.js";
    import ConfirmButton from "@/components/common/ConfirmButton.svelte";
    import ResponsiveWindow from "@/components/common/ResponsiveWindow.svelte";
    import { Button } from "@/components/ui/button";
    import { downloads } from "@/stores/downloads.svelte";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { displayTitle } from "@/utils/episodeRows.svelte";
    import { extensionName, savedDetailsHref } from "@/utils/savedChapters";
    import { downloadLabel, savedCount } from "@/utils/savedEpisodes";
    import SavedCover from "./SavedCover.svelte";

    let { open = $bindable(false), title, finishedIds }: {
        open: boolean;
        title: SavedTitle;
        finishedIds: Set<number>;
    } = $props();

    let items = $state.raw<DownloadItem[]>([]);
    const several = $derived(new Set(items.map(i => i.extension)).size > 1);

    $effect(() => {
        if (!open) return;
        void downloads.version;
        let stale = false;
        downloadsApi.getTitle(title.cid)
            .then(list => { if (!stale) items = list.filter(i => i.status === "done"); })
            .catch(e => console.error("Failed to load saved chapters", e));
        return () => { stale = true; };
    });

    function showDetails() {
        open = false;
        void goto(savedDetailsHref(title.cid));
    }
</script>

<ResponsiveWindow
        bind:open
        title={displayTitle(title.titleI18n, title.title)}
        class="h-auto max-h-[min(44rem,85dvh)] sm:max-w-lg"
>
    <div class="flex items-center gap-4 px-4 pb-4">
        <SavedCover {title} class="w-16" />
        <div class="min-w-0 space-y-3">
            <p class="text-sm text-muted-foreground tabular-nums">
                <bdi>{savedCount(title)}</bdi> · <bdi>{formatBytes(title.sizeBytes)}</bdi>
            </p>
            <Button class="h-9 rounded-sm" onclick={showDetails}>{i18n.t('content.details')}</Button>
        </div>
    </div>

    <ul class="min-h-0 flex-1 overflow-y-auto overscroll-contain border-t border-border/40 py-1">
        {#each items as item (item.id)}
            {@const { title: main, subtitle } = downloadLabel(item)}
            {@const meta = [subtitle, several ? extensionName(item.extension) : null].filter(Boolean).join(" · ")}
            <li class="flex min-h-12 items-center gap-3 py-1 pl-4 pr-2">
                <span class="min-w-0 flex-1">
                    <span class="block truncate text-sm font-medium">{main}</span>
                    {#if meta}<span class="block truncate text-xs text-muted-foreground">{meta}</span>{/if}
                </span>
                {#if finishedIds.has(item.id)}
                    <span class="shrink-0 text-muted-foreground" title={t('finished')}>
                        <CheckCircle class="size-4" aria-label={t('finished')} />
                    </span>
                {/if}
                <span class="shrink-0 text-xs tabular-nums text-muted-foreground">{formatBytes(item.sizeBytes)}</span>
                <ConfirmButton iconOnly label={t('delete_entry')} onconfirm={() => downloads.remove([item.id])} />
            </li>
        {/each}
    </ul>

    <div class="flex justify-end border-t border-border/40 px-4 pt-3 pb-[max(0.75rem,env(safe-area-inset-bottom))]">
        <!-- Leaves what is still in the queue. -->
        <ConfirmButton
                label="{t('delete_entry')} ({formatBytes(title.sizeBytes)})"
                disabled={items.length === 0}
                onconfirm={() => downloads.remove(items.map(i => i.id))}
        />
    </div>
</ResponsiveWindow>
