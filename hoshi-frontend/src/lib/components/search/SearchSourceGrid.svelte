<script lang="ts">
    import { slide } from "svelte/transition";
    import { cubicOut } from "svelte/easing";
    import Plug from 'phosphor-svelte/lib/PlugIcon';
    import Database from 'phosphor-svelte/lib/DatabaseIcon';
    import Blocks from 'phosphor-svelte/lib/CubeIcon';
    import ChevronRight from 'phosphor-svelte/lib/CaretRightIcon';
    import { untrack } from "svelte";
    import { searchState } from "@/app/search.svelte.js";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { SEARCH_TRACKERS, extensionNames, faviconUrl, type SelectSource } from "@/utils/searchSources";

    let {
        isMobile = false,
        expanded = false,
        availableExtensions = [],
        onSelectSource
    }: {
        /** Taller rows for touch. */
        isMobile?: boolean;
        /** Extensions start open, in one list with the trackers: whatever is around it scrolls. */
        expanded?: boolean;
        availableExtensions: any[];
        onSelectSource: SelectSource;
    } = $props();

    const slideMs = typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 250;

    // The filter drawer starts with both closed, so its filters aren't pushed far down.
    let trackersOpen = $state(untrack(() => expanded || !isMobile));
    let extensionsOpen = $state(untrack(() => expanded));

    let sortedExtensions = $derived(
        [...availableExtensions].sort((a, b) =>
            (a.name || "").localeCompare(b.name || "")
        )
    );
    const displayNames = $derived(extensionNames(sortedExtensions));
    const trackers = $derived(SEARCH_TRACKERS.filter(t => !t.types || t.types.includes(searchState.contentType)));

    const rowClasses = $derived(`flex items-center gap-3 px-2 w-full group outline-none rounded-md transition-colors text-sm font-medium ${isMobile ? "h-11" : "h-9"}`);
    const activeRow = "bg-primary/10 text-primary";
    const inactiveRow = "text-foreground/80 hover:bg-muted/50 hover:text-foreground";
</script>

<div class="space-y-4 w-full select-none">
    <div class="space-y-1">
        <button
                type="button"
                onclick={() => trackersOpen = !trackersOpen}
                aria-expanded={trackersOpen}
                class="flex items-center justify-between w-full px-1 py-1.5 text-xs font-bold text-muted-foreground hover:text-foreground transition-colors uppercase tracking-wider"
        >
            <span class="flex items-center gap-2">
                <Database class="w-3.5 h-3.5" /> {i18n.t('content.trackers')}
            </span>
            <ChevronRight class="w-4 h-4 transition-transform duration-200 {trackersOpen ? 'rotate-90' : ''}" />
        </button>

        {#if trackersOpen}
            <div class="space-y-0.5" transition:slide={{ duration: slideMs, easing: cubicOut }}>
                {#each trackers as tracker (tracker.id)}
                    {@const active = searchState.searchMode === 'tracker' && searchState.tracker === tracker.id}
                    <button
                            type="button"
                            onclick={() => onSelectSource('tracker', '', tracker.id)}
                            class="{rowClasses} {active ? activeRow : inactiveRow}"
                    >
                        <img src={faviconUrl(tracker.domain)} alt="" class="w-5 h-5 rounded-sm object-contain {active ? '' : 'grayscale opacity-70 group-hover:grayscale-0 group-hover:opacity-100'}" />
                        <span class="truncate">{tracker.name}</span>
                    </button>
                {/each}
            </div>
        {/if}
    </div>

    {#if availableExtensions.length > 0}
        {#if availableExtensions.length > 0}
            <div class="space-y-1">
                <button
                        type="button"
                        onclick={() => extensionsOpen = !extensionsOpen}
                        aria-expanded={extensionsOpen}
                        class="flex items-center justify-between w-full px-1 py-1.5 text-xs font-bold text-muted-foreground hover:text-foreground transition-colors uppercase tracking-wider"
                >
                <span class="flex items-center gap-2">
                    <Blocks class="w-3.5 h-3.5" /> {i18n.t('content.extensions')}
                </span>
                    <ChevronRight class="w-4 h-4 transition-transform duration-200 {extensionsOpen ? 'rotate-90' : ''}" />
                </button>


                {#if extensionsOpen}
                    <div class="space-y-0.5 {expanded ? '' : 'max-h-[300px] overflow-y-auto'} scrollbar-thin scrollbar-thumb-border scrollbar-track-transparent" transition:slide={{ duration: slideMs, easing: cubicOut }}>
                        {#each sortedExtensions as ext}
                            <div class="{rowClasses} pr-1.5 justify-between {searchState.searchMode === 'extension' && searchState.selectedExtension === ext.id ? activeRow : inactiveRow}">

                                <button
                                        type="button"
                                        onclick={() => onSelectSource('extension', ext.id)}
                                        class="flex items-center gap-3 flex-1 min-w-0 h-full outline-none text-left"
                                >
                                    {#if ext.icon}
                                        <img src={ext.icon} class="w-5 h-5 shrink-0 rounded-sm object-contain {searchState.searchMode === 'extension' && searchState.selectedExtension === ext.id ? '' : 'grayscale opacity-70 group-hover:grayscale-0 group-hover:opacity-100'}" alt={displayNames.get(ext.id) ?? ext.name} />
                                    {:else}
                                        <Plug class="w-5 h-5 shrink-0 {searchState.searchMode === 'extension' && searchState.selectedExtension === ext.id ? 'text-primary' : 'text-muted-foreground'}" />
                                    {/if}
                                    <span class="truncate">{displayNames.get(ext.id) ?? ext.name}</span>
                                </button>
                            </div>
                        {/each}
                    </div>
                {/if}
            </div>
        {/if}
    {/if}
</div>

<style>
    .scrollbar-thin::-webkit-scrollbar { width: 4px; }
    .scrollbar-thin::-webkit-scrollbar-track { background: transparent; }
    .scrollbar-thin::-webkit-scrollbar-thumb { background-color: hsl(var(--border) / 0.5); border-radius: 20px; }
    .scrollbar-thin:hover::-webkit-scrollbar-thumb { background-color: hsl(var(--border)); }
</style>