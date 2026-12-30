<script lang="ts">
    import CaretRight from 'phosphor-svelte/lib/CaretRightIcon';
    import { downloadsApi } from "@/api/downloads/downloads";
    import type { FinishedDownloads, SavedTitle } from "@/api/downloads/types";
    import { formatBytes, t } from "@/app/storage.svelte.js";
    import ConfirmButton from "@/components/common/ConfirmButton.svelte";
    import ShowMoreToggle from "@/components/common/ShowMoreToggle.svelte";
    import SettingsSection from "@/components/settings/parts/SettingsSection.svelte";
    import { downloads } from "@/stores/downloads.svelte";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { displayTitle } from "@/utils/episodeRows.svelte";
    import { savedCount } from "@/utils/savedEpisodes";
    import SavedCover from "./SavedCover.svelte";
    import SavedTitleWindow from "./SavedTitleWindow.svelte";

    let { otherProfilesBytes }: { otherProfilesBytes: number } = $props();

    const SHOWN = 10;

    let showAll = $state(false);
    let finished = $state.raw<FinishedDownloads>({ ids: [], sizeBytes: 0 });
    const finishedIds = $derived(new Set(finished.ids));

    // Biggest first: this list is for freeing space.
    const titles = $derived([...downloads.saved].sort((a, b) => b.sizeBytes - a.sizeBytes));
    const visible = $derived(showAll ? titles : titles.slice(0, SHOWN));

    let open = $state(false);
    let selected = $state.raw<SavedTitle | null>(null);

    $effect(() => {
        if (!selected) return;
        const current = titles.find(title => title.cid === selected!.cid);
        // Once everything is deleted, the last known one stays while the window closes.
        if (current) selected = current;
        else open = false;
    });

    $effect(() => {
        void downloads.version;
        let stale = false;
        downloadsApi.getFinished()
            .then(res => { if (!stale) finished = res; })
            .catch(e => console.error("Failed to load finished downloads", e));
        return () => { stale = true; };
    });
</script>

<SettingsSection grouped variant="bare" class="mt-6 md:mt-10" title={i18n.t('downloads.source')}>
    {#if titles.length > 0}
        <!-- Rows inside the section's card on phones, small cards from there on. -->
        <div class="max-md:divide-y max-md:divide-border/40 md:grid md:grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] md:gap-3">
            {#each visible as title (title.cid)}
                <button
                        type="button"
                        onclick={() => { selected = title; open = true; }}
                        class="group flex w-full min-w-0 items-center gap-3 px-4 py-3 text-left outline-none transition-colors hover:bg-muted/60 focus-visible:bg-muted/60 active:bg-muted/60 md:rounded-sm md:border md:border-border/40 md:bg-muted/20 md:p-3"
                >
                    <SavedCover {title} class="w-11 md:w-12" imgClass="transition-transform duration-500 group-hover:scale-105" />
                    <span class="min-w-0 flex-1">
                        <span class="line-clamp-2 text-[15px] font-semibold leading-snug md:text-sm">{displayTitle(title.titleI18n, title.title)}</span>
                        <span class="mt-1 block truncate text-[13px] tabular-nums text-muted-foreground md:text-xs">
                            <bdi>{savedCount(title)}</bdi> · <bdi>{formatBytes(title.sizeBytes)}</bdi>
                        </span>
                    </span>
                    <CaretRight class="size-4 shrink-0 text-muted-foreground/50 md:hidden" />
                </button>
            {/each}
        </div>
    {/if}
    {#if otherProfilesBytes > 0}
        <p class="text-sm text-muted-foreground max-md:border-t max-md:border-border/40 max-md:px-4 max-md:py-3 max-md:first:border-t-0 md:mt-3">
            {t('other_profiles', { size: formatBytes(otherProfilesBytes) })}
        </p>
    {/if}

    {#if finished.ids.length > 0 || titles.length > SHOWN}
        <div class="flex justify-between gap-3 max-md:flex-col-reverse max-md:border-t max-md:border-border/40 max-md:px-4 max-md:py-3 md:mt-3 md:items-center">
            {#if finished.ids.length > 0}
                <ConfirmButton
                        label={t('delete_finished', { size: formatBytes(finished.sizeBytes) })}
                        onconfirm={() => downloads.remove(finished.ids)}
                />
            {/if}
            {#if titles.length > SHOWN}
                <div class="flex justify-center"><ShowMoreToggle bind:expanded={showAll} total={titles.length} /></div>
            {/if}
        </div>
    {/if}
</SettingsSection>

{#if selected}
    <SavedTitleWindow bind:open title={selected} {finishedIds} />
{/if}
