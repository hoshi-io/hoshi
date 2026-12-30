<script lang="ts">
    import { onDestroy, onMount, untrack } from "svelte";
    import { platform } from "@tauri-apps/plugin-os";
    import { Input } from "@/components/ui/input";
    import { Switch } from "@/components/ui/switch";
    import type { StorageConfig } from "@/api/config/types";
    import { i18n } from "@/stores/i18n.svelte.js";
    import {
        GIB, t, formatBytes, bytesToGib, formatDate, withCurrent, TTL_PRESETS, ttlLabel,
        stateLabel, stateClass, StorageState
    } from "@/app/storage.svelte.js";
    import RefreshCw from 'phosphor-svelte/lib/ArrowsClockwiseIcon';
    import FolderOpen from 'phosphor-svelte/lib/FolderOpenIcon';
    import Trash2 from 'phosphor-svelte/lib/TrashIcon';
    import ChevronRight from 'phosphor-svelte/lib/CaretRightIcon';
    import { downloads } from "@/stores/downloads.svelte";
    import { layoutState } from "@/stores/layout.svelte.js";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";
    import SettingsSection from "@/components/settings/parts/SettingsSection.svelte";
    import SavedTitles from "@/components/settings/storage/SavedTitles.svelte";
    import SettingRow from "@/components/settings/parts/SettingRow.svelte";

    let {
        config = $bindable(),
        onSave
    }: {
        config: StorageConfig,
        onSave: () => Promise<void> | void
    } = $props();

    const isAndroid = platform() === "android";
    const storage = new StorageState();
    const cacheBytes = $derived(storage.stats?.cache.usedBytes ?? 0);
    const savedBytes = $derived(storage.stats?.saved.usedBytes ?? 0);
    const otherProfilesBytes = $derived(storage.stats?.saved.otherProfilesBytes ?? 0);
    const diskBytes = $derived(storage.stats?.totalBytes ?? 0);
    const freeBytes = $derived(storage.stats?.freeBytes ?? 0);
    const otherBytes = $derived(Math.max(0, diskBytes - freeBytes - savedBytes - cacheBytes));
    const ttlOptions = $derived(withCurrent(TTL_PRESETS, config.cacheTtlSeconds, ttlLabel));

    onMount(storage.refresh);
    let seenVersion = downloads.version;
    $effect(() => {
        if (downloads.version === seenVersion) return;
        seenVersion = downloads.version;
        untrack(storage.refreshStats);
    });
    onDestroy(() => storage.destroy());

    /** [1,2,3,5,7,8] -> "1–3, 5, 7–8" */
    function episodeRanges(eps: number[]): string {
        const sorted = [...new Set(eps)].sort((a, b) => a - b);
        const parts: string[] = [];
        for (let i = 0; i < sorted.length; i++) {
            let j = i;
            while (j + 1 < sorted.length && sorted[j + 1] === sorted[j] + 1) j++;
            parts.push(j > i ? `${sorted[i]}–${sorted[j]}` : `${sorted[i]}`);
            i = j;
        }
        return parts.join(", ");
    }

    function handleMaxCacheChange(el: HTMLInputElement) {
        const gib = parseFloat(el.value);
        // Below 1 GiB the cache reaper would evict almost everything, so clamp.
        const fallback = bytesToGib(config.maxCacheBytes);
        const clamped = Number.isFinite(gib) ? Math.max(1, gib) : fallback;
        config.maxCacheBytes = Math.round(clamped * GIB);
        el.value = bytesToGib(config.maxCacheBytes).toString();
        onSave();
    }

    function handleMinFreeChange(el: HTMLInputElement) {
        const gib = parseFloat(el.value);
        const clamped = Number.isFinite(gib) ? Math.max(0, gib) : bytesToGib(config.minFreeBytes);
        config.minFreeBytes = Math.round(clamped * GIB);
        el.value = bytesToGib(config.minFreeBytes).toString();
        onSave();
    }

    // Phones pick from a list instead of typing a number.
    const MAX_CACHE_PRESETS = [2, 5, 10, 20, 50, 100].map(n => n * GIB);
    const MIN_FREE_PRESETS = [0, 1, 2, 5, 10, 20].map(n => n * GIB);
    /** A select that reads as the row's value. */
    const VALUE_CLASS = "field-sizing-content h-10 border-0 bg-transparent pl-2 pr-7 text-[15px] font-medium text-muted-foreground [text-align-last:right] focus:ring-0 focus:ring-offset-0";

    function handleTtlChange(val: string) {
        config.cacheTtlSeconds = parseInt(val);
        onSave();
    }
</script>

{#snippet part(color: string, bytes: number)}
    {#if bytes > 0}
        <div class="h-full min-w-1.5 transition-[width] duration-500 {color}" style="width: {(bytes / diskBytes) * 100}%"></div>
    {/if}
{/snippet}

{#snippet legend(color: string, label: string, bytes: number)}
    <span class="flex items-center gap-2">
        <span class="size-2.5 rounded-full {color}"></span>
        {label}
        <span class="text-muted-foreground tabular-nums max-md:ml-auto">{formatBytes(bytes)}</span>
    </span>
{/snippet}

{#snippet picker(bytes: number, presets: number[], set: (bytes: number) => void, label: string)}
    <div>
        <ResponsiveSelect
                {label}
                value={String(bytes)}
                items={withCurrent(presets, bytes, b => `${bytesToGib(b)} GB`)}
                class={VALUE_CLASS}
                onValueChange={v => { set(Number(v)); onSave(); }}
        />
    </div>
{/snippet}

<SettingsSection main title={i18n.t('settings.storage')}>
    <div class="rounded-xl md:rounded-sm border border-border/40 bg-muted/20 p-4 md:p-5 space-y-4">
        <div class="flex items-start justify-between gap-4">
            <div class="space-y-0.5 min-w-0">
                <p class="leading-snug max-md:text-sm max-md:text-muted-foreground md:text-[15px] md:font-semibold">{t('usage')}</p>
                <p class="text-sm text-muted-foreground tabular-nums">
                    {#if storage.stats}
                        <span class="max-md:text-2xl max-md:font-bold max-md:tracking-tight max-md:text-foreground">{formatBytes(diskBytes - freeBytes)}</span> / {formatBytes(diskBytes)}
                    {:else if storage.loadFailed}
                        {t('storage_load_failed')}
                    {:else}
                        …
                    {/if}
                </p>
            </div>
            <button
                    type="button"
                    class="shrink-0 inline-flex items-center justify-center gap-2 rounded-sm border border-border bg-background h-10 px-3 text-sm font-medium hover:bg-muted/60 transition-colors disabled:opacity-50 max-md:size-10 max-md:rounded-full max-md:border-0 max-md:bg-transparent max-md:px-0 max-md:text-muted-foreground"
                    aria-label={t('refresh')}
                    onclick={storage.refresh}
                    disabled={storage.loading}
            >
                <RefreshCw class="size-4 {storage.loading ? 'animate-spin' : ''}" /> <span class="max-md:hidden">{t('refresh')}</span>
            </button>
        </div>

        <!-- Hoshi's parts have a minimum width: a few GB would be invisible on a big disk. -->
        <div class="flex h-3 md:h-2.5 w-full gap-0.5 overflow-hidden rounded-full bg-muted">
            {#if diskBytes > 0}
                {@render part('bg-muted-foreground/40', otherBytes)}
                {@render part('bg-primary', savedBytes)}
                {@render part('bg-primary/60', cacheBytes)}
            {/if}
        </div>

        {#if storage.stats}
            <div class="flex flex-col gap-x-4 gap-y-2.5 text-sm md:flex-row md:flex-wrap md:gap-y-2">
                {@render legend('bg-muted-foreground/40', t('other_files'), otherBytes)}
                {#if savedBytes > 0}
                    {@render legend('bg-primary', i18n.t('downloads.source'), savedBytes)}
                {/if}
                {#if cacheBytes > 0}
                    {@render legend('bg-primary/60', t('cache_title'), cacheBytes)}
                {/if}
                {@render legend('bg-muted ring-1 ring-inset ring-border', t('free'), freeBytes)}
            </div>
        {/if}
    </div>
</SettingsSection>

{#if downloads.saved.length > 0 || otherProfilesBytes > 0}
    <SavedTitles {otherProfilesBytes} />
{/if}

{#if isAndroid}
    <SettingsSection grouped class="mt-6 md:mt-10" title={i18n.t('downloads.title')}>
        <SettingRow inline for="wifiOnly" label={t('wifi_only')} description={t('wifi_only_desc')}>
            <Switch id="wifiOnly" bind:checked={config.wifiOnly} onCheckedChange={onSave} />
        </SettingRow>
    </SettingsSection>
{/if}

<SettingsSection grouped class="mt-6 md:mt-10" title={t('cache_title')}>
    <SettingRow
            inline
            label={t('storage_used')}
            description={storage.stats
                ? t('storage_of', { used: formatBytes(cacheBytes), limit: formatBytes(config.maxCacheBytes) })
                : undefined}
    >
        <div class="flex items-center gap-2">
            {#if !layoutState.isMobileOs && !layoutState.isCompact}
                <button type="button" class="inline-flex items-center gap-2 rounded-sm border border-border bg-background h-10 px-3 text-sm font-medium hover:bg-muted/60 transition-colors" onclick={storage.openFolder}>
                    <FolderOpen class="size-4" /> {t('open_folder')}
                </button>
            {/if}
            <button
                    type="button"
                    title={t('clear_cache_desc')}
                    class="inline-flex items-center gap-2 rounded-sm border h-10 px-3 text-sm font-medium transition-colors disabled:opacity-50
                           {storage.confirmClear
                               ? 'border-destructive bg-destructive text-destructive-foreground'
                               : 'border-border bg-background text-destructive hover:bg-destructive/10'}"
                    onclick={storage.clear}
                    disabled={storage.clearing || storage.entries.length === 0}
            >
                <Trash2 class="size-4" /> {storage.confirmClear ? t('clear_cache_confirm') : t('clear_cache')}
            </button>
        </div>
    </SettingRow>
    {#if storage.actionFailed}
        <p class="py-3 text-sm text-destructive max-md:px-4">{t('storage_action_failed')}</p>
    {/if}

    <SettingRow inline label={t('max_disk_usage')} description={t('max_disk_usage_desc')}>
        {#if layoutState.isCompact}
            {@render picker(config.maxCacheBytes, MAX_CACHE_PRESETS, v => (config.maxCacheBytes = v), t('max_disk_usage'))}
        {:else}
            <div class="flex items-center gap-3 w-44">
                <Input
                        type="number" min="1" step="0.5"
                        value={bytesToGib(config.maxCacheBytes)}
                        onchange={(e) => handleMaxCacheChange(e.currentTarget)}
                        class="rounded-sm h-11"
                />
                <span class="text-sm text-muted-foreground shrink-0 w-7">GB</span>
            </div>
        {/if}
    </SettingRow>

    <SettingRow inline label={t('finished_ttl')} description={t('finished_ttl_desc')}>
        <div class="md:w-60">
            <ResponsiveSelect
                    value={config.cacheTtlSeconds.toString()}
                    items={ttlOptions}
                    label={t('finished_ttl')}
                    class={layoutState.isCompact ? VALUE_CLASS : "rounded-sm h-11"}
                    onValueChange={handleTtlChange}
            />
        </div>
    </SettingRow>

    <!-- Cached torrents -->
    {#if storage.sortedEntries.length > 0}
        <div class="pt-3.5 md:pt-5">
            <p class="text-[15px] font-semibold max-md:px-4">{t('cache_entries', { num: storage.entries.length })}</p>

            <div class="mt-3 divide-y divide-border/40 overflow-hidden border-border/40 max-md:border-t md:rounded-sm md:border">
                {#each storage.sortedEntries as entry (entry.key)}
                    <div class="px-4 py-3">
                        <div class="flex items-center justify-between gap-3">
                            <button
                                    type="button"
                                    class="flex items-center gap-2 min-w-0 flex-1 text-left"
                                    onclick={() => storage.toggleExpanded(entry.key)}
                                    aria-expanded={!!storage.expanded[entry.key]}
                            >
                                <ChevronRight class="size-4 shrink-0 text-muted-foreground transition-transform duration-200 {storage.expanded[entry.key] ? 'rotate-90' : ''}" />
                                <div class="min-w-0">
                                    <p class="text-sm font-medium max-md:line-clamp-2 max-md:break-words md:truncate">{entry.name}</p>
                                    {#each entry.usedBy ?? [] as usage (usage.cid)}
                                        <p class="text-xs truncate">
                                            <a
                                                    href={`/c/${usage.cid}`}
                                                    class="font-semibold text-primary transition-colors hover:text-primary/80"
                                                    onclick={(e) => e.stopPropagation()}
                                            >{usage.title || usage.cid}</a>
                                            <span class="text-muted-foreground">· {t('episodes_used', { list: episodeRanges(usage.episodes) })}</span>
                                        </p>
                                    {/each}
                                    <p class="text-xs text-muted-foreground">
                                        {formatBytes(entry.sizeBytes)}
                                        · {t('files_count', { num: entry.files.length })}
                                        · {t('last_used', { date: formatDate(entry.lastUsedMs) })}
                                    </p>
                                </div>
                            </button>

                            <span class="shrink-0 rounded-full px-2.5 py-0.5 text-xs font-semibold {entry.state === 'cached' ? 'max-md:hidden' : ''} {stateClass(entry.state)}">
                                {stateLabel(entry.state)}
                            </span>

                            <button
                                    type="button"
                                    class="shrink-0 inline-flex items-center justify-center size-9 rounded-sm text-destructive hover:bg-destructive/10 transition-colors disabled:opacity-40 disabled:pointer-events-none"
                                    title={t('delete_entry')}
                                    aria-label={t('delete_entry')}
                                    disabled={entry.state === "active" || storage.busyKey === entry.key || storage.clearing}
                                    onclick={() => storage.deleteEntry(entry.key)}
                            >
                                <Trash2 class="size-4" />
                            </button>
                        </div>

                        {#if storage.expanded[entry.key]}
                            <ul class="mt-3 ml-6 space-y-1.5">
                                {#each entry.files as file (file.path)}
                                    <li class="flex items-center justify-between gap-4 text-xs">
                                        <span class="truncate text-muted-foreground" title={file.path}>{file.path}</span>
                                        <span class="shrink-0 tabular-nums">{formatBytes(file.size)}</span>
                                    </li>
                                {/each}
                            </ul>
                        {/if}
                    </div>
                {/each}
            </div>
        </div>
    {/if}
</SettingsSection>

<SettingsSection grouped class="mt-6 md:mt-10" title={t('disk_title')}>
    <SettingRow inline label={t('min_free_disk')} description={t('min_free_disk_desc')}>
        {#if layoutState.isCompact}
            {@render picker(config.minFreeBytes, MIN_FREE_PRESETS, v => (config.minFreeBytes = v), t('min_free_disk'))}
        {:else}
            <div class="flex items-center gap-3 w-44">
                <Input
                        type="number" min="0" step="0.5"
                        value={bytesToGib(config.minFreeBytes)}
                        onchange={(e) => handleMinFreeChange(e.currentTarget)}
                        class="rounded-sm h-11"
                />
                <span class="text-sm text-muted-foreground shrink-0 w-7">GB</span>
            </div>
        {/if}
    </SettingRow>
</SettingsSection>
