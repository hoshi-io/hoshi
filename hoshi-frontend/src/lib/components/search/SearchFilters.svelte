<script lang="ts">
    import { Label } from "@/components/ui/label";
    import { Button } from "@/components/ui/button";
    import { Switch } from "@/components/ui/switch";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { searchState } from "@/app/search.svelte.js";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";
    import {ANIME_FORMATS, MANGA_FORMATS, TRACKER_FILTERS} from "@/utils/search.js";
    import ExtensionFilterFields from "@/components/search/ExtensionFilterFields.svelte";

    let {
        searchMode,
        tracker,
        status = $bindable(),
        genre = $bindable(),
        format = $bindable(),
        nsfw = $bindable(),
        extFiltersSchema,
        extFilterValues = $bindable(),
        onChange,
        onClear
    }: {
        searchMode: "tracker" | "extension";
        tracker: "anilist" | "mal" | "kitsu" | "simkl" | "shikimori" | "mangabaka" | "mangaupdates";
        status: string;
        genre: string;
        format: string;
        nsfw: boolean;
        extFiltersSchema: Record<string, any>;
        extFilterValues: Record<string, any>;
        onChange: () => void;
        onClear: () => void;
    } = $props();


    let activeFilters = $derived(
        tracker in TRACKER_FILTERS
            ? TRACKER_FILTERS[tracker as keyof typeof TRACKER_FILTERS]
            : TRACKER_FILTERS.anilist
    );

    let filteredFormats = $derived(
        activeFilters.formats.filter((f: any) => {
            if (searchState.contentType === "anime") {
                return !MANGA_FORMATS.includes(f.value);
            } else {
                return !ANIME_FORMATS.includes(f.value);
            }
        })
    );

    function handleFilterChange() {
        searchState.page = 1;
        onChange();
    }

    function handleFormatChange(newFormat: string) {
        format = newFormat;

        if (MANGA_FORMATS.includes(newFormat) && searchState.contentType !== "manga") {
            searchState.setContentType("manga");
        } else if (ANIME_FORMATS.includes(newFormat) && searchState.contentType !== "anime") {
            searchState.setContentType("anime");
        }

        handleFilterChange();
    }

    let tagFilter = $state("");

    let supportsTags = $derived(tracker === "anilist" || tracker === "mangabaka");

    let tags = $derived(searchState.tags);

    let visibleTags = $derived.by(() => {
        const needle = tagFilter.trim().toLowerCase();
        const pool = searchState.availableTags.filter(t =>
            (nsfw || !t.isAdult || tags.includes(t.name)) &&
            (needle === "" || t.name.toLowerCase().includes(needle))
        );
        const selected = pool.filter(t => tags.includes(t.name));
        const rest = pool.filter(t => !tags.includes(t.name));
        // Thousands of tags exist on some trackers; cap what is rendered.
        return [...selected, ...rest.slice(0, 300)];
    });

    const toggleTag = (name: string) => {
        searchState.tags = tags.includes(name)
            ? tags.filter(t => t !== name)
            : [...tags, name];
        handleFilterChange();
    };

    $effect(() => {
        const _t = tracker;
        status = "";
        genre = "";
        format = "";
        tagFilter = "";

        if (tracker == "kitsu") {
            nsfw = false;
        }

        if (tracker === "anilist" || tracker === "mangabaka") {
            searchState.loadTags();
        }
    });
</script>

<div class="space-y-6 w-full">
    {#if searchMode === "tracker" && tracker != "simkl"}
        <div class="space-y-5">
            <div class="space-y-2.5">
                <Label class="text-sm font-bold text-foreground/90">{i18n.t('search.status')}</Label>
                <ResponsiveSelect
                        bind:value={status}
                        items={[
            { value: "", label: i18n.t('search.any_status') },
            ...activeFilters.status.map((st: { value: any; label: string; }) => ({ value: st.value, label: i18n.t(st.label) }))
        ]}
                        onValueChange={handleFilterChange}
                        placeholder={i18n.t('search.any_status')}
                        class="bg-muted/50 border border-input h-11 rounded-sm font-semibold"
                />
            </div>

            {#if tracker !== "mangabaka"}
                <div class="space-y-2.5">
                    <Label class="text-sm font-bold text-foreground/90">{i18n.t('search.genre')}</Label>
                    <ResponsiveSelect
                            bind:value={genre}
                            items={[
            { value: "", label: i18n.t('search.any_genre') },
            ...activeFilters.genres.map((gen: { value: any; label: string; }) => ({ value: gen.value, label: i18n.t(gen.label) }))
        ]}
                            onValueChange={handleFilterChange}
                            placeholder={i18n.t('search.any_genre')}
                            class="bg-muted/50 border border-input h-11 rounded-sm font-semibold"
                    />
                </div>
            {/if}

            <div class="space-y-2.5">
                <Label class="text-sm font-bold text-foreground/90">{i18n.t('search.format')}</Label>
                <ResponsiveSelect
                        bind:value={format}
                        items={[
            { value: "", label: i18n.t('search.any_format') },
            ...filteredFormats.map((form: { value: any; label: string; }) => ({ value: form.value, label: i18n.t(form.label) }))
        ]}
                        onValueChange={handleFormatChange}
                        placeholder={i18n.t('search.any_format')}
                        class="bg-muted/50 border border-input h-11 rounded-sm font-semibold"
                />
            </div>

            {#if supportsTags}
                <div class="space-y-2.5">
                    <Label class="text-sm font-bold text-foreground/90">{i18n.t('content.tags')}</Label>
                    <input
                            type="text"
                            bind:value={tagFilter}
                            placeholder={i18n.t('search.filter_tags')}
                            class="w-full bg-muted/50 border border-input h-11 rounded-sm px-3 text-sm font-semibold outline-none focus:ring-1 focus:ring-border"
                    />
                    <div class="flex flex-wrap gap-2 max-h-36 overflow-y-auto p-2 rounded-sm border border-input bg-muted/5 [scrollbar-width:thin]">
                        {#each visibleTags as tag, i (tag.name + "|" + i)}
                            {@const isSelected = tags.includes(tag.name)}
                            <button
                                    type="button"
                                    title={tag.description ?? ""}
                                    class="px-3 py-1.5 rounded-sm text-xs font-bold transition-all border
{isSelected
    ? 'bg-primary text-primary-foreground border-primary'
    : 'bg-muted/50 text-foreground/70 border-transparent hover:border-border'}"
                                    onclick={() => toggleTag(tag.name)}
                            >
                                {tag.name}
                                {#if isSelected}
                                    <span class="ml-1 opacity-70">✕</span>
                                {/if}
                            </button>
                        {/each}
                    </div>
                </div>
            {/if}

            {#if tracker === 'anilist' || tracker === 'mal' || tracker === 'shikimori' || tracker === 'mangabaka' || tracker === 'mangaupdates'}
                <div class="flex items-center space-x-3 pt-2">
                    <Switch id="nsfw-mode" bind:checked={nsfw} onCheckedChange={handleFilterChange} />
                    <Label for="nsfw-mode" class="text-sm font-bold text-foreground/90">{i18n.t('search.nsfw_only')}</Label>
                </div>
            {/if}
        </div>

    {:else if searchMode === "extension" && Object.keys(extFiltersSchema).length > 0}
        <ExtensionFilterFields schema={extFiltersSchema} bind:values={extFilterValues} onchange={handleFilterChange} />
    {/if}

    <div class="pt-6 border-t border-border/40">
        <Button type="button" variant="secondary" class="w-full h-11 rounded-sm font-bold hover:bg-destructive hover:text-destructive-foreground transition-colors" onclick={onClear}>
            {i18n.t('search.clear_filters')}
        </Button>
    </div>
</div>