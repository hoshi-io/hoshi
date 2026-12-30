<script lang="ts">
    import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon';
    import type { DownloadItem } from "@/api/downloads/types";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";
    import ResponsiveWindow from "@/components/common/ResponsiveWindow.svelte";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { chapterLabel } from "@/utils/chapterTitle";
    import {
        ALL, chapterFacets, chapterNum, filterChapters, oneVersionEach, preferredLanguage, scanlatorLabel, type ChapterLike,
    } from "@/utils/chapterVariants";
    import SaveList, { type SaveRow } from "./SaveList.svelte";

    let { chapters, source, language: pageLanguage, scanlator: pageScanlator, readNumbers, downloadOf, onSave }: {
        /** Every version of every chapter of the source. */
        chapters: ChapterLike[];
        source: string;
        /** Filters of the page, which the window starts with. */
        language: string;
        scanlator: string;
        readNumbers: ReadonlySet<number>;
        downloadOf: (itemId: string) => DownloadItem | undefined;
        onSave: (ids: string[]) => Promise<boolean>;
    } = $props();

    let open = $state(false);
    let language = $state(ALL);
    let scanlator = $state(ALL);

    const languages = $derived(chapterFacets(chapters).languages);
    const inLanguage = $derived(filterChapters(chapters, { language }));
    const scanlators = $derived(chapterFacets(inLanguage).scanlators);

    // A scanlator can vanish when the language changes.
    $effect(() => {
        if (scanlator !== ALL && !scanlators.includes(scanlator)) scanlator = ALL;
    });

    const rows = $derived.by((): SaveRow[] => {
        const versions = filterChapters(inLanguage, { scanlator }).filter(c => c.id);
        const downloads = new Map<number, DownloadItem>();
        for (const c of versions) {
            const item = downloadOf(c.id!);
            // Of several versions, a saved one says it all.
            if (item && downloads.get(chapterNum(c))?.status !== "done") downloads.set(chapterNum(c), item);
        }
        return oneVersionEach(versions).map(c => {
            const number = chapterNum(c);
            const { title, subtitle } = chapterLabel(c);
            return {
                id: c.id!,
                number,
                title,
                meta: [subtitle, scanlatorLabel(c)].filter(Boolean).join(" · ") || null,
                read: readNumbers.has(number),
                item: downloads.get(number),
            };
        });
    });

    function show() {
        // One language at a time: otherwise "Next 5" could mix them.
        language = pageLanguage !== ALL || languages.length < 2 ? pageLanguage : preferredLanguage(chapters, i18n.locale);
        scanlator = pageScanlator;
        open = true;
    }

    /** The window stays open if it failed. */
    async function save(ids: string[]) {
        if (await onSave(ids)) open = false;
    }

    const selectClass = "w-auto min-w-28 max-w-56 bg-muted/50 border-input hover:bg-muted transition-colors rounded-sm font-medium text-xs h-8";
</script>

{#snippet filters()}
    <div class="flex flex-wrap items-center gap-2">
        {#if languages.length > 1}
            <div>
                <ResponsiveSelect
                        bind:value={language}
                        items={languages.map(l => ({ value: l, label: l.toUpperCase() }))}
                        class={selectClass}
                />
            </div>
        {/if}
        {#if scanlators.length > 1}
            <div>
                <ResponsiveSelect
                        bind:value={scanlator}
                        items={[{ value: ALL, label: i18n.t('content.all_scanlators') }, ...scanlators.map(s => ({ value: s, label: s }))]}
                        class={selectClass}
                />
            </div>
        {/if}
    </div>
{/snippet}

<button
        type="button"
        onclick={show}
        class="flex h-8 shrink-0 items-center gap-2 rounded-sm border border-input bg-muted/50 px-3 text-xs font-medium outline-none transition-colors hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring"
>
    <DownloadSimple class="size-4" />
    {i18n.t('downloads.save_several')}
</button>

<ResponsiveWindow
        bind:open
        description={source}
        title={i18n.t('downloads.save_several')}
>
    <SaveList {rows} filters={languages.length > 1 || scanlators.length > 1 ? filters : undefined} onSave={save} />
</ResponsiveWindow>
