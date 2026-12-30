<script lang="ts">
    import { downloadsApi } from "@/api/downloads/downloads";
    import type { FinishedDownloads } from "@/api/downloads/types";
    import { formatBytes, t } from "@/app/storage.svelte.js";
    import ConfirmButton from "@/components/common/ConfirmButton.svelte";
    import ShowMoreToggle from "@/components/common/ShowMoreToggle.svelte";
    import SettingsSection from "@/components/settings/parts/SettingsSection.svelte";
    import { downloads } from "@/stores/downloads.svelte";
    import { i18n } from "@/stores/i18n.svelte.js";
    import SavedTitleRow from "./SavedTitleRow.svelte";

    let { otherProfilesBytes }: { otherProfilesBytes: number } = $props();

    const SHOWN = 10;

    let showAll = $state(false);
    let finished = $state.raw<FinishedDownloads>({ ids: [], sizeBytes: 0 });
    const finishedIds = $derived(new Set(finished.ids));

    // Biggest first: this list is for freeing space.
    const titles = $derived([...downloads.saved].sort((a, b) => b.sizeBytes - a.sizeBytes));
    const visible = $derived(showAll ? titles : titles.slice(0, SHOWN));

    $effect(() => {
        void downloads.version;
        let stale = false;
        downloadsApi.getFinished()
            .then(res => { if (!stale) finished = res; })
            .catch(e => console.error("Failed to load finished downloads", e));
        return () => { stale = true; };
    });
</script>

<SettingsSection class="mt-10" title={i18n.t('downloads.source')} description={t('saved_desc')}>
    <div class="mt-4 rounded-sm border border-border/40 divide-y divide-border/40 overflow-hidden">
        {#each visible as title (title.cid)}
            <SavedTitleRow {title} {finishedIds} />
        {/each}
        {#if otherProfilesBytes > 0}
            <p class="px-4 py-3 text-sm text-muted-foreground">
                {t('other_profiles', { size: formatBytes(otherProfilesBytes) })}
            </p>
        {/if}
    </div>

    {#if finished.ids.length > 0 || titles.length > SHOWN}
        <div class="mt-3 flex flex-wrap items-center justify-between gap-3">
            {#if finished.ids.length > 0}
                <ConfirmButton
                        label={t('delete_finished', { size: formatBytes(finished.sizeBytes) })}
                        onconfirm={() => downloads.remove(finished.ids)}
                />
            {/if}
            {#if titles.length > SHOWN}
                <ShowMoreToggle bind:expanded={showAll} total={titles.length} />
            {/if}
        </div>
    {/if}
</SettingsSection>
