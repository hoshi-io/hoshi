<script lang="ts">
    import EmptyState from "@/components/common/EmptyState.svelte";
    import { untrack } from "svelte";
    import type { ContentType } from "@/api/content/types";
    import { enabledContentTypes } from "@/utils/contentTypes";
    import { extensionsApi } from "@/api/extensions/extensions";
    import { auth } from "@/stores/auth.svelte.js";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { fade } from "@/utils/transitions";
    import { layoutState } from '@/stores/layout.svelte.js';
    import { searchState } from '@/app/search.svelte.js';

    import SearchFilters from "@/components/search/SearchFilters.svelte";
    import SearchSourceGrid from "@/components/search/SearchSourceGrid.svelte";
    import SourcePicker from "@/components/search/SourcePicker.svelte";
    import type { SelectSource } from "@/utils/searchSources";
    import * as Drawer from "@/components/ui/drawer";
    import { Input } from "@/components/ui/input";
    import { Button } from "@/components/ui/button";
    import Search from 'phosphor-svelte/lib/MagnifyingGlassIcon';
    import SearchX from 'phosphor-svelte/lib/MagnifyingGlassIcon';
    import ListFilter from 'phosphor-svelte/lib/FunnelIcon';
    import X from 'phosphor-svelte/lib/XIcon';
    import Tv from 'phosphor-svelte/lib/TelevisionIcon';
    import Book from 'phosphor-svelte/lib/BookIcon';
    import BookOpen from 'phosphor-svelte/lib/BookOpenIcon';
    import CardWrapper from "@/components/card/CardWrapper.svelte";
    import LazyCardGrid from "@/components/card/LazyCardGrid.svelte";
    import SegmentedControl from "@/components/settings/parts/SegmentedControl.svelte";
    import { Skeleton } from "@/components/ui/skeleton";

    let isDrawerOpen = $state(false);
    let extFiltersSchema = $state<Record<string, any>>({});

    let searchTimeout: ReturnType<typeof setTimeout> | null = null;

    const debouncedSearch = () => {
        if (searchTimeout) clearTimeout(searchTimeout);
        searchTimeout = setTimeout(() => {
            handleSearch();
        }, 800);
    };

    $effect(() => {
        // The search box takes the title's place in the mobile top bar.
        layoutState.title = "";
        layoutState.showBack = false;
        layoutState.headerAction = mobileHeaderAction;
        return () => { layoutState.headerAction = undefined; };
    });

    let started = false;

    // The first search waits for the profile. After that, this runs again whenever the extension list
    // or the settings load, and only searches if that changed the source.
    $effect(() => {
        const currentExts = searchState.availableExtensions;
        if (!auth.user) return;
        untrack(() => {
            let sourceChanged = false;
            if (searchState.searchMode === "extension" && (!searchState.selectedExtension || !currentExts.find(e => e.id === searchState.selectedExtension))) {
                sourceChanged = true;
                if (currentExts.length > 0) {
                    searchState.selectExtension(currentExts[0].id);
                } else {
                    searchState.selectExtension("");
                    searchState.searchMode = "tracker";
                }
            }

            if (sourceChanged || (!started && !searchState.hasSearched)) handleSearch();
            started = true;
        });
    });

    $effect(() => {
        const extId = searchState.searchMode === "extension" ? searchState.selectedExtension : "";
        if (extId) {
            extensionsApi.getFilters(extId)
                .then(res => {
                    // Switched again while this was loading.
                    if (searchState.selectedExtension !== extId) return;
                    extFiltersSchema = res.filters || {};

                    Object.entries(extFiltersSchema).forEach(([key, filterDef]) => {
                        if (filterDef.type === 'boolean' && searchState.extFilterValues[key] === undefined) {
                            searchState.extFilterValues[key] = false;
                        }
                    });
                })
                .catch(() => { if (searchState.selectedExtension === extId) extFiltersSchema = {}; });
        } else {
            extFiltersSchema = {};
        }
    });

    const enabledTypes = $derived(enabledContentTypes());
    const typeEnabled = (t: ContentType) => enabledTypes.includes(t);

    // A type turned off in settings can't stay selected.
    $effect(() => {
        if (!enabledTypes.includes(searchState.contentType)) {
            untrack(() => searchState.setContentType(enabledTypes[0]));
        }
    });

    const handleSearch = () => {
        searchState.page = 1;
        if (searchTimeout) clearTimeout(searchTimeout);
        if (searchState.searchMode === "tracker") {
            searchState.search();
        } else {
            searchState.extensionSearch();
        }
    };

    const clearFilters = () => {
        searchState.clearFilters();
        handleSearch();
    };

    const selectSource: SelectSource = (mode, extId, tracker = "anilist") => {
        searchState.searchMode = mode;
        if (mode === "extension") searchState.selectExtension(extId);
        else {
            // tags belong to one tracker, so drop them before the search runs on the new one
            if (searchState.tracker !== tracker) searchState.tags = [];
            searchState.tracker = tracker;
        }
        handleSearch();
    };

    const hasFilters = $derived(
        !!(searchState.status || searchState.genre || searchState.format || searchState.nsfw || searchState.tags.length) ||
        Object.values(searchState.extFilterValues).some(v => Array.isArray(v) ? v.length > 0 : !!v)
    );

    const clearQuery = () => {
        searchState.query = "";
        handleSearch();
    };
</script>

<svelte:head>
    <title>{i18n.t('search.title')}</title>
</svelte:head>

{#snippet mobileHeaderAction()}
    <div class="flex w-full min-w-0 items-center gap-1 text-foreground" in:fade={{duration: 150}}>
        <form
                role="search"
                class="relative min-w-0 flex-1"
                onsubmit={(e) => {
                    e.preventDefault();
                    handleSearch();
                    // Puts the keyboard away, so the results are visible.
                    (document.activeElement as HTMLElement | null)?.blur();
                }}
        >
            <Search class="pointer-events-none absolute left-3.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input
                    type="text"
                    enterkeyhint="search"
                    placeholder={i18n.t('search.placeholder')}
                    aria-label={i18n.t('search.title')}
                    class="h-10 rounded-sm border-none bg-muted pl-10 pr-10 shadow-none focus-visible:ring-1 focus-visible:ring-primary/50 dark:bg-muted"
                    bind:value={searchState.query}
                    oninput={debouncedSearch}
            />
            {#if searchState.query}
                <button
                        type="button"
                        onclick={clearQuery}
                        aria-label={i18n.t('search.clear')}
                        class="absolute right-0 top-0 grid size-10 place-items-center text-muted-foreground"
                >
                    <X class="size-4" />
                </button>
            {/if}
        </form>

        <Drawer.Root bind:open={isDrawerOpen}>
            <Drawer.Trigger>
                <Button variant="ghost" size="icon" class="h-10 w-10 rounded-sm hover:bg-muted/50 relative">
                    {#if hasFilters}
                        <div class="absolute top-2 right-2 w-2 h-2 bg-primary rounded-full"></div>
                    {/if}
                    <ListFilter class="w-[22px] h-[22px]" />
                </Button>
            </Drawer.Trigger>
            <Drawer.Content class="h-[85vh] rounded-t-2xl border-border/50">
                <div class="w-full h-full flex flex-col overflow-hidden">
                    <div class="flex-1 p-6 overflow-y-auto hide-scrollbar flex flex-col gap-6 pb-[max(1.5rem,env(safe-area-inset-bottom))]">
                        <div class="flex items-center justify-between gap-3">
                            <h3 class="font-bold text-2xl tracking-tight flex items-center gap-2">
                                <ListFilter class="w-5 h-5 text-primary" />
                                {i18n.t('search.filters')}
                            </h3>
                            <button onclick={clearFilters} class="-mr-2 px-2 py-2 text-sm font-semibold text-primary/80 hover:text-primary">{i18n.t('search.clear')}</button>
                        </div>

                        <div class="space-y-4">
                            <SegmentedControl
                                    fluid
                                    label={i18n.t('search.type')}
                                    value={searchState.contentType}
                                    options={enabledTypes.map(t => ({ value: t, label: i18n.t(`search.${t}`) }))}
                                    onValueChange={(v) => { searchState.setContentType(v as ContentType); handleSearch(); }}
                            />
                            <SearchSourceGrid isMobile={true} availableExtensions={searchState.availableExtensions} onSelectSource={selectSource} />
                        </div>

                        <div class="space-y-3">
                            <SearchFilters
                                    searchMode={searchState.searchMode}
                                    tracker={searchState.tracker}
                                    bind:status={searchState.status}
                                    bind:genre={searchState.genre}
                                    bind:format={searchState.format}
                                    bind:nsfw={searchState.nsfw}
                                    {extFiltersSchema}
                                    bind:extFilterValues={searchState.extFilterValues}
                                    onChange={handleSearch}
                                    onClear={clearFilters}
                            />
                        </div>
                    </div>
                </div>
            </Drawer.Content>
        </Drawer.Root>
    </div>
{/snippet}

<div class="bg-background px-4 md:px-8 lg:pl-24 lg:pr-6 xl:pl-32 xl:pr-12 lg:pt-20 w-full max-w-[2000px] mx-auto space-y-10 pt-[max(0.5rem,calc(var(--mobile-top-h,6rem)_-_6rem_+_0.75rem))]">
    <section class="flex flex-col lg:flex-row gap-8 lg:gap-6 xl:gap-10 w-full items-start">

        <aside class="hidden lg:flex flex-col gap-5 w-[220px] xl:w-[280px] shrink-0 sticky top-18 max-h-[calc(100vh-6rem)] overflow-y-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden select-none">
            <div class="space-y-1.5 p-0.5">
                <form onsubmit={(e) => { e.preventDefault(); handleSearch(); }} class="relative w-full group">
                    <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-muted-foreground group-focus-within:text-primary transition-colors" />
                    <Input
                            type="text"
                            placeholder={i18n.t('search.placeholder', { type: i18n.t(searchState.contentType).toLowerCase() })}
                            class="pl-9 pr-9 h-10 text-sm rounded-sm border border-input bg-muted/50 focus-visible:ring-1 focus-visible:ring-primary/50 w-full shadow-sm"
                            bind:value={searchState.query}
                            oninput={debouncedSearch}
                    />
                    {#if searchState.query}
                        <button
                                type="button"
                                onclick={clearQuery}
                                class="absolute right-3 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground transition-colors"
                        >
                            <X class="w-4 h-4" />
                        </button>
                    {/if}
                </form>
            </div>

            <div class="space-y-1">
                <div class="flex flex-col gap-0.5">
                    {#if typeEnabled('anime')}
                    <button
                            onclick={() => { searchState.setContentType('anime'); handleSearch(); }}
                            class="flex items-center gap-2.5 px-3 py-2 rounded-md text-sm font-medium transition-all w-full {searchState.contentType === 'anime' ? 'bg-muted/30 text-primary font-semibold shadow-sm' : 'text-muted-foreground hover:text-foreground hover:bg-muted/20'}"
                    >
                        <Tv class="w-4 h-4" />
                        {i18n.t('search.anime')}
                    </button>
                    {/if}
                    {#if typeEnabled('manga')}
                    <button
                            onclick={() => { searchState.setContentType('manga'); handleSearch(); }}
                            class="flex items-center gap-2.5 px-3 py-2 rounded-md text-sm font-medium transition-all w-full {searchState.contentType === 'manga' ? 'bg-muted/30 text-primary font-semibold shadow-sm' : 'text-muted-foreground hover:text-foreground hover:bg-muted/20'}"
                    >
                        <Book class="w-4 h-4" />
                        {i18n.t('search.manga')}
                    </button>
                    {/if}
                    {#if typeEnabled('novel')}
                    <button
                            onclick={() => { searchState.setContentType('novel'); handleSearch(); }}
                            class="flex items-center gap-2.5 px-3 py-2 rounded-md text-sm font-medium transition-all w-full {searchState.contentType === 'novel' ? 'bg-muted/30 text-primary font-semibold shadow-sm' : 'text-muted-foreground hover:text-foreground hover:bg-muted/20'}"
                    >
                        <BookOpen class="w-4 h-4" />
                        {i18n.t('search.novel')}
                    </button>
                    {/if}
                </div>
            </div>

            <div class="border-t border-border/40"></div>

            <SearchSourceGrid
                    isMobile={false}
                    availableExtensions={searchState.availableExtensions}
                    onSelectSource={selectSource}
            />

            <div class="border-t border-border/40"></div>

            <div class="space-y-3">
                <SearchFilters
                        searchMode={searchState.searchMode}
                        tracker={searchState.tracker}
                        bind:status={searchState.status}
                        bind:genre={searchState.genre}
                        bind:format={searchState.format}
                        bind:nsfw={searchState.nsfw}
                        {extFiltersSchema}
                        bind:extFilterValues={searchState.extFilterValues}
                        onChange={handleSearch}
                        onClear={clearFilters}
                />
            </div>
        </aside>

        <div class="flex-1 min-w-0 w-full flex flex-col gap-5">
            <!-- On desktop the sidebar has both. -->
            <div class="flex w-full items-center gap-2 lg:hidden">
                <SourcePicker onSelectSource={selectSource} class={enabledTypes.length > 1 ? 'max-w-[42%] shrink-0' : ''} />
                {#if enabledTypes.length > 1}
                    <SegmentedControl
                            compact
                            class="min-w-0"
                            label={i18n.t('search.type')}
                            value={searchState.contentType}
                            options={enabledTypes.map(t => ({ value: t, label: i18n.t(`search.${t}`) }))}
                            onValueChange={(v) => { searchState.setContentType(v as ContentType); handleSearch(); }}
                    />
                {/if}
            </div>

            <div class="w-full">
                {#if searchState.isLoading && searchState.page === 1}
                    <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-4 xl:grid-cols-5 2xl:grid-cols-6 3xl:grid-cols-8 gap-x-4 gap-y-6 md:gap-x-5 md:gap-y-8">
                        {#each Array.from({ length: 12 }) as _, i}
                            <div class="flex flex-col gap-3 w-full">
                                <Skeleton class="aspect-[2/3] w-full rounded-sm bg-muted/20" />
                                <div class="space-y-2 px-1">
                                    <Skeleton class="h-3 w-1/3 bg-muted/40" />
                                    <Skeleton class="h-4 w-3/4 bg-muted/30" />
                                </div>
                            </div>
                        {/each}
                    </div>
                {:else if searchState.error}
                    <div class="flex min-h-[50vh] flex-col items-center justify-center text-center">
                        <h2 class="text-xl font-medium">
                            {i18n.t(searchState.error.key)}
                        </h2>

                        <Button
                                variant="outline"
                                class="mt-6"
                                onclick={handleSearch}
                        >
                            {i18n.t("content.retry")}
                        </Button>
                    </div>
                {:else if searchState.hasSearched && searchState.displayResults.length === 0}
                    <EmptyState icon={SearchX} class="min-h-[50vh]" title={i18n.t('search.empty_title')} description={i18n.t('search.empty_desc')} />
                {:else if searchState.displayResults.length > 0}
                    <LazyCardGrid
                            items={searchState.displayResults}
                            keyFn={(card) => card.key}
                            hasMore={searchState.hasMore}
                            isLoading={searchState.isLoading && searchState.page > 1}
                            onLoadMore={() => {
                                if (!searchState.isLoading) {
                                    searchState.nextPage();
                                }
                            }}
                    >
                        {#snippet cardContent(card)}
                            <CardWrapper {...card} disablePreview={true} />
                        {/snippet}
                    </LazyCardGrid>
                {/if}
            </div>
        </div>
    </section>
</div>