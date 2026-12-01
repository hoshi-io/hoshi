<script lang="ts">
    import { fly } from "svelte/transition";
    import { cubicOut } from "svelte/easing";
    import Plug from 'phosphor-svelte/lib/PlugIcon';
    import Database from 'phosphor-svelte/lib/DatabaseIcon';
    import Blocks from 'phosphor-svelte/lib/CubeIcon';
    import ChevronRight from 'phosphor-svelte/lib/CaretRightIcon';
    import { searchState } from "@/app/search.svelte.js";

    let {
        isMobile = false,
        availableExtensions = [],
        onSelectSource
    }: {
        isMobile?: boolean;
        availableExtensions: any[];
        onSelectSource: (mode: "tracker" | "extension", extId: string, tracker: "anilist" | "mal" | "kitsu" | "simkl" | "shikimori" | "mangabaka" | "mangaupdates", isMobile: boolean) => void;
    } = $props();

    let trackersOpen = $state(true);
    let extensionsOpen = $state(false);

    let sortedExtensions = $derived(
        [...availableExtensions].sort((a, b) =>
            (a.name || "").localeCompare(b.name || "")
        )
    );

    let displayNames = $derived((() => {
        const nameCounts = new Map<string, number>();
        for (const ext of sortedExtensions) {
            nameCounts.set(ext.name, (nameCounts.get(ext.name) ?? 0) + 1);
        }

        const map = new Map<string, string>();
        for (const ext of sortedExtensions) {
            const isDuplicate = (nameCounts.get(ext.name) ?? 0) > 1;
            map.set(ext.id, isDuplicate && ext.source ? `${ext.name} (${ext.source})` : ext.name);
        }
        return map;
    })());

    function getTrackerFavicon(trackerName: string) {
        const domains: Record<string, string> = {
            'anilist': 'anilist.co',
            'mal': 'myanimelist.net',
            'kitsu': 'kitsu.io',
            'simkl': 'simkl.com',
            'shikimori': 'shikimori.io',
            'mangabaka': 'mangabaka.org',
            'mangaupdates': 'mangaupdates.com'
        };

        const domain = domains[trackerName.toLowerCase()] || 'google.com';
        return `https://www.google.com/s2/favicons?domain=${domain}&sz=64`;
    }

    const rowClasses = "flex items-center gap-3 px-2 py-1.5 w-full group outline-none rounded-md transition-colors text-sm font-medium";
    const activeRow = "bg-primary/10 text-primary";
    const inactiveRow = "text-foreground/80 hover:bg-muted/50 hover:text-foreground";
</script>

<div class="space-y-4 w-full select-none">
    <div class="space-y-1">
        <button
                type="button"
                onclick={() => trackersOpen = !trackersOpen}
                class="flex items-center justify-between w-full px-1 py-1.5 text-xs font-bold text-muted-foreground hover:text-foreground transition-colors uppercase tracking-wider"
        >
            <span class="flex items-center gap-2">
                <Database class="w-3.5 h-3.5" /> Trackers
            </span>
            <ChevronRight class="w-4 h-4 transition-transform duration-200 {trackersOpen ? 'rotate-90' : ''}" />
        </button>

        {#if trackersOpen}
            <div class="space-y-0.5" in:fly={{ y: -8, duration: 200, easing: cubicOut }}>
                <button
                        type="button"
                        onclick={() => onSelectSource('tracker', '', 'anilist', isMobile)}
                        class="{rowClasses} {searchState.searchMode === 'tracker' && searchState.tracker === 'anilist' ? activeRow : inactiveRow}"
                >
                    <img src={getTrackerFavicon('anilist')} alt="AniList" class="w-5 h-5 rounded-sm object-contain {searchState.searchMode === 'tracker' && searchState.tracker === 'anilist' ? '' : 'grayscale opacity-70 group-hover:grayscale-0 group-hover:opacity-100'}" />
                    <span class="truncate">AniList</span>
                </button>

                <button
                        type="button"
                        onclick={() => onSelectSource('tracker', '', 'mal', isMobile)}
                        class="{rowClasses} {searchState.searchMode === 'tracker' && searchState.tracker === 'mal' ? activeRow : inactiveRow}"
                >
                    <img src={getTrackerFavicon('mal')} alt="MyAnimeList" class="w-5 h-5 rounded-sm object-contain {searchState.searchMode === 'tracker' && searchState.tracker === 'mal' ? '' : 'grayscale opacity-70 group-hover:grayscale-0 group-hover:opacity-100'}" />
                    <span class="truncate">MyAnimeList</span>
                </button>

                <button
                        type="button"
                        onclick={() => onSelectSource('tracker', '', 'kitsu', isMobile)}
                        class="{rowClasses} {searchState.searchMode === 'tracker' && searchState.tracker === 'kitsu' ? activeRow : inactiveRow}"
                >
                    <img src={getTrackerFavicon('kitsu')} alt="Kitsu" class="w-5 h-5 rounded-sm object-contain {searchState.searchMode === 'tracker' && searchState.tracker === 'kitsu' ? '' : 'grayscale opacity-70 group-hover:grayscale-0 group-hover:opacity-100'}" />
                    <span class="truncate">Kitsu</span>
                </button>

                <button
                        type="button"
                        onclick={() => onSelectSource('tracker', '', 'shikimori', isMobile)}
                        class="{rowClasses} {searchState.searchMode === 'tracker' && searchState.tracker === 'shikimori' ? activeRow : inactiveRow}"
                >
                    <img src={getTrackerFavicon('shikimori')} alt="Shikimori" class="w-5 h-5 rounded-sm object-contain {searchState.searchMode === 'tracker' && searchState.tracker === 'shikimori' ? '' : 'grayscale opacity-70 group-hover:grayscale-0 group-hover:opacity-100'}" />
                    <span class="truncate">Shikimori</span>
                </button>

                {#if searchState.contentType !== "anime"}
                    <button
                            type="button"
                            onclick={() => onSelectSource('tracker', '', 'mangabaka', isMobile)}
                            class="{rowClasses} {searchState.searchMode === 'tracker' && searchState.tracker === 'mangabaka' ? activeRow : inactiveRow}"
                    >
                        <img src={getTrackerFavicon('mangabaka')} alt="MangaBaka" class="w-5 h-5 rounded-sm object-contain {searchState.searchMode === 'tracker' && searchState.tracker === 'mangabaka' ? '' : 'grayscale opacity-70 group-hover:grayscale-0 group-hover:opacity-100'}" />
                        <span class="truncate">MangaBaka</span>
                    </button>

                    <button
                            type="button"
                            onclick={() => onSelectSource('tracker', '', 'mangaupdates', isMobile)}
                            class="{rowClasses} {searchState.searchMode === 'tracker' && searchState.tracker === 'mangaupdates' ? activeRow : inactiveRow}"
                    >
                        <img src={getTrackerFavicon('mangaupdates')} alt="MangaUpdates" class="w-5 h-5 rounded-sm object-contain {searchState.searchMode === 'tracker' && searchState.tracker === 'mangaupdates' ? '' : 'grayscale opacity-70 group-hover:grayscale-0 group-hover:opacity-100'}" />
                        <span class="truncate">MangaUpdates</span>
                    </button>
                {/if}

                {#if searchState.contentType === "anime"}
                    <button
                            type="button"
                            onclick={() => onSelectSource('tracker', '', 'simkl', isMobile)}
                            class="{rowClasses} {searchState.searchMode === 'tracker' && searchState.tracker === 'simkl' ? activeRow : inactiveRow}"
                    >
                        <img src={getTrackerFavicon('simkl')} alt="SIMKL" class="w-5 h-5 rounded-sm object-contain {searchState.searchMode === 'tracker' && searchState.tracker === 'simkl' ? '' : 'grayscale opacity-70 group-hover:grayscale-0 group-hover:opacity-100'}" />
                        <span class="truncate">SIMKL</span>
                    </button>
                {/if}
            </div>
        {/if}
    </div>

    {#if availableExtensions.length > 0}
        {#if availableExtensions.length > 0}
            <div class="space-y-1">
                <button
                        type="button"
                        onclick={() => extensionsOpen = !extensionsOpen}
                        class="flex items-center justify-between w-full px-1 py-1.5 text-xs font-bold text-muted-foreground hover:text-foreground transition-colors uppercase tracking-wider"
                >
                <span class="flex items-center gap-2">
                    <Blocks class="w-3.5 h-3.5" /> Extensions
                </span>
                    <ChevronRight class="w-4 h-4 transition-transform duration-200 {extensionsOpen ? 'rotate-90' : ''}" />
                </button>


                {#if extensionsOpen}
                    <div class="space-y-0.5 max-h-[300px] overflow-y-auto scrollbar-thin scrollbar-thumb-border scrollbar-track-transparent" in:fly={{ y: -8, duration: 200, easing: cubicOut }}>
                        {#each sortedExtensions as ext}
                            <div class="{rowClasses} pr-1.5 justify-between h-9 min-h-[36px] max-h-[36px] {searchState.searchMode === 'extension' && searchState.selectedExtension === ext.id ? activeRow : inactiveRow}">

                                <button
                                        type="button"
                                        onclick={() => onSelectSource('extension', ext.id, 'anilist', isMobile)}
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