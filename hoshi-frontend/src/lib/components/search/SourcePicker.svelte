<script lang="ts">
    import CaretDown from 'phosphor-svelte/lib/CaretDownIcon';
    import Plug from 'phosphor-svelte/lib/PlugIcon';
    import * as Drawer from "@/components/ui/drawer";
    import * as Popover from "@/components/ui/popover";
    import SearchSourceGrid from "@/components/search/SearchSourceGrid.svelte";
    import { searchState } from "@/app/search.svelte.js";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { layoutState } from "@/stores/layout.svelte.js";
    import { SEARCH_TRACKERS, extensionNames, faviconUrl, type SelectSource } from "@/utils/searchSources";

    // Shows where the search runs and changes it: a drawer on phones, a popover on tablets.
    let { onSelectSource, class: className = "" }: { onSelectSource: SelectSource; class?: string } = $props();

    let open = $state(false);

    const current = $derived.by(() => {
        if (searchState.searchMode === "extension") {
            const ext = searchState.availableExtensions.find(e => e.id === searchState.selectedExtension);
            if (ext) return { name: extensionNames(searchState.availableExtensions).get(ext.id) ?? ext.name, icon: ext.icon };
        }
        const tracker = SEARCH_TRACKERS.find(t => t.id === searchState.tracker) ?? SEARCH_TRACKERS[0];
        return { name: tracker.name, icon: faviconUrl(tracker.domain) };
    });

    const select: SelectSource = (...args) => {
        open = false;
        onSelectSource(...args);
    };

    const triggerClass = $derived(
        `flex h-10 min-w-0 items-center gap-2 rounded-sm border border-input bg-muted/50 px-3 text-sm font-semibold transition-colors hover:bg-muted active:bg-muted ${className}`
    );
    const triggerLabel = $derived(`${i18n.t('search.source')}: ${current.name}`);
</script>

{#snippet trigger()}
    {#if current.icon}
        <img src={current.icon} alt="" class="size-5 shrink-0 rounded-sm object-contain" />
    {:else}
        <Plug class="size-5 shrink-0 text-muted-foreground" />
    {/if}
    <span class="min-w-0 flex-1 truncate text-left">{current.name}</span>
    <CaretDown class="size-3.5 shrink-0 text-muted-foreground" weight="bold" />
{/snippet}

{#snippet list()}
    <SearchSourceGrid isMobile expanded availableExtensions={searchState.availableExtensions} onSelectSource={select} />
{/snippet}

{#if layoutState.isCompact}
    <Drawer.Root bind:open>
        <Drawer.Trigger class={triggerClass} aria-label={triggerLabel}>{@render trigger()}</Drawer.Trigger>
        <Drawer.Content class="max-h-[75vh] rounded-t-2xl border-border/50">
            <Drawer.Title class="px-5 pb-2 pt-4 text-lg font-bold tracking-tight">{i18n.t('search.source')}</Drawer.Title>
            <div class="min-h-0 flex-1 overflow-y-auto px-4 pb-[max(1.5rem,env(safe-area-inset-bottom))]">
                {@render list()}
            </div>
        </Drawer.Content>
    </Drawer.Root>
{:else}
    <Popover.Root bind:open>
        <Popover.Trigger class={triggerClass} aria-label={triggerLabel}>{@render trigger()}</Popover.Trigger>
        <Popover.Content align="start" class="max-h-[60vh] overflow-y-auto p-3">
            {@render list()}
        </Popover.Content>
    </Popover.Root>
{/if}
