<script lang="ts">
    import { onDestroy } from 'svelte';
    import ChevronRight from 'phosphor-svelte/lib/CaretRightIcon';
    import FolderOpen from 'phosphor-svelte/lib/FolderOpenIcon';
    import RefreshCw from 'phosphor-svelte/lib/ArrowsClockwiseIcon';
    import Trash2 from 'phosphor-svelte/lib/TrashIcon';
    import { platform } from '@tauri-apps/plugin-os';

    import type { StorageConfig, TorrentConfig } from '@/api/config/types';
    import { i18n } from '@/stores/i18n.svelte.js';
    import { t, parseList, resolutionOptions, getCodecOptions, getBatchOptions } from '@/app/torrentSettings.svelte.js';
    import {
        GIB, t as st, formatBytes, bytesToGib, formatDate, withCurrent, TTL_PRESETS, ttlLabel,
        stateLabel, stateClass, StorageState
    } from '@/app/storage.svelte.js';
    import TvSettingRow from '@/tv/components/TvSettingRow.svelte';
    import TvSwitch from '@/tv/components/TvSwitch.svelte';
    import TvSegmented from '@/tv/components/TvSegmented.svelte';
    import TvSlider from '@/tv/components/TvSlider.svelte';

    let {
        torrentConfig = $bindable(),
        storageConfig = $bindable(),
        onSave
    }: {
        torrentConfig: TorrentConfig;
        storageConfig: StorageConfig;
        onSave: () => Promise<void> | void;
    } = $props();

    const os = platform();
    const canOpenFolder = os !== 'android' && os !== 'ios';

    // -------------------------------------------------------------- options
    const codecOptions = $derived(getCodecOptions());
    const batchOptions = $derived(getBatchOptions());

    const rateLabel = (kbps: number) =>
        kbps === 0 ? t('unlimited') : kbps >= 1024 && kbps % 1024 === 0 ? `${kbps / 1024} MB/s` : `${kbps} KB/s`;
    const RATE_PRESETS = [0, 128, 256, 512, 1024, 2048, 5120, 10240, 25600];

    const downloadOptions = $derived(withCurrent(RATE_PRESETS, torrentConfig.downloadRateLimitKbps ?? 0, rateLabel));
    const uploadOptions = $derived(withCurrent(RATE_PRESETS, torrentConfig.uploadRateLimitKbps ?? 0, rateLabel));

    const gbLabel = (g: number) => `${g} GB`;
    const maxDiskOptions = $derived(withCurrent([5, 10, 20, 50, 100, 200], bytesToGib(storageConfig.maxCacheBytes), gbLabel));
    const minFreeOptions = $derived(withCurrent([0, 1, 2, 5, 10, 20], bytesToGib(storageConfig.minFreeBytes), gbLabel));

    const ttlOptions = $derived(withCurrent(TTL_PRESETS, storageConfig.cacheTtlSeconds, ttlLabel));

    // -------------------------------------------------------------- handlers
    function handleListChange(key: 'preferredGroups' | 'excludeKeywords', el: HTMLInputElement) {
        torrentConfig[key] = parseList(el.value);
        el.value = torrentConfig[key].join(', ');
        onSave();
    }

    function handleRate(key: 'downloadRateLimitKbps' | 'uploadRateLimitKbps', val: string) {
        const n = parseInt(val);
        torrentConfig[key] = Number.isFinite(n) && n > 0 ? n : null; // 0 = unlimited
        onSave();
    }

    // -------------------------------------------------------------- tabs
    let activeTab = $state('torrent_selection');
    const tabs = $derived([
        { value: 'torrent_selection', label: t('tab_selection') },
        { value: 'torrent_network', label: t('tab_network') },
        { value: 'torrent_storage', label: i18n.t('settings.storage') }
    ]);

    // Dependent settings stay visible but inert while auto-select is off.
    const selectionOff = $derived(!torrentConfig.autoSelect);

    const inputClass =
        'h-12 w-72 scroll-my-24 rounded-md border-2 border-border/60 bg-card px-4 text-lg outline-none ' +
        'focus:border-primary focus:ring-4 focus:ring-primary/40 disabled:opacity-50';
    const actionBtn =
        'inline-flex h-12 scroll-my-24 items-center gap-2 rounded-lg border-2 px-4 text-sm font-bold outline-none ' +
        'focus:ring-4 focus:ring-primary focus:ring-offset-2 focus:ring-offset-background disabled:opacity-50';

    // -------------------------------------------------------------- storage
    const storage = new StorageState();
    const usedPct = $derived(storage.usedPct(storageConfig.maxCacheBytes));

    $effect(() => {
        if (activeTab === 'torrent_storage') storage.refresh();
    });

    onDestroy(() => storage.destroy());
</script>

<div>
    <header class="space-y-1 pb-4">
        <h2 class="text-3xl font-black tracking-tight">{i18n.t('settings.torrent')}</h2>
        <p class="text-base text-muted-foreground">{t('torrent_desc')}</p>
    </header>

    <div class="pb-2">
        <TvSegmented label={i18n.t('settings.torrent')} bind:value={activeTab} options={tabs} />
    </div>

    <!-- ============================================================ AUTO SELECTION -->
    {#if activeTab === 'torrent_selection'}
        <div>
            <TvSettingRow label={t('auto_select')} description={t('auto_select_desc')}>
                <TvSwitch label={t('auto_select')} bind:checked={torrentConfig.autoSelect} onchange={() => onSave()} />
            </TvSettingRow>

            <TvSettingRow disabled={selectionOff} label={t('preferred_groups')} description={t('preferred_groups_desc')}>
                <input
                        data-sn
                        type="text"
                        value={torrentConfig.preferredGroups.join(', ')}
                        onchange={(e) => handleListChange('preferredGroups', e.currentTarget)}
                        placeholder="Group1, Group2"
                        disabled={selectionOff}
                        class={inputClass}
                />
            </TvSettingRow>

            <TvSettingRow stacked disabled={selectionOff} label={t('preferred_resolution')} description={t('preferred_resolution_desc')}>
                <TvSegmented
                        label={t('preferred_resolution')}
                        disabled={selectionOff}
                        value={torrentConfig.preferredResolution}
                        options={resolutionOptions}
                        onchange={(v) => { torrentConfig.preferredResolution = v; onSave(); }}
                />
            </TvSettingRow>

            <TvSettingRow stacked disabled={selectionOff} label={t('preferred_codec')} description={t('preferred_codec_desc')}>
                <TvSegmented
                        label={t('preferred_codec')}
                        disabled={selectionOff}
                        value={torrentConfig.preferredCodec ?? 'any'}
                        options={codecOptions}
                        onchange={(v) => { torrentConfig.preferredCodec = v === 'any' ? null : v; onSave(); }}
                />
            </TvSettingRow>

            <TvSettingRow disabled={selectionOff} label={t('prefer_dual_audio')} description={t('prefer_dual_audio_desc')}>
                <TvSwitch label={t('prefer_dual_audio')} disabled={selectionOff} bind:checked={torrentConfig.preferDualAudio} onchange={() => onSave()} />
            </TvSettingRow>

            <TvSettingRow stacked disabled={selectionOff} label={t('require_batch')} description={t('require_batch_desc')}>
                <TvSegmented
                        label={t('require_batch')}
                        disabled={selectionOff}
                        value={torrentConfig.requireBatch == null ? 'any' : torrentConfig.requireBatch ? 'batch' : 'single'}
                        options={batchOptions}
                        onchange={(v) => { torrentConfig.requireBatch = v === 'any' ? null : v === 'batch'; onSave(); }}
                />
            </TvSettingRow>

            <TvSettingRow disabled={selectionOff} label={t('min_seeders')} description={t('min_seeders_desc')}>
                <TvSlider
                        label={t('min_seeders')}
                        disabled={selectionOff}
                        bind:value={torrentConfig.minSeeders}
                        min={0}
                        max={50}
                        step={1}
                        oncommit={() => onSave()}
                />
            </TvSettingRow>

            <TvSettingRow disabled={selectionOff} label={t('exclude_keywords')} description={t('exclude_keywords_desc')}>
                <input
                        data-sn
                        type="text"
                        value={torrentConfig.excludeKeywords.join(', ')}
                        onchange={(e) => handleListChange('excludeKeywords', e.currentTarget)}
                        placeholder="CAM, HDTS, hardsub"
                        disabled={selectionOff}
                        class={inputClass}
                />
            </TvSettingRow>

            <TvSettingRow disabled={selectionOff} label={t('fallback_to_manual')} description={t('fallback_to_manual_desc')}>
                <TvSwitch label={t('fallback_to_manual')} disabled={selectionOff} bind:checked={torrentConfig.fallbackToManual} onchange={() => onSave()} />
            </TvSettingRow>
        </div>

        <!-- ============================================================ NETWORK -->
    {:else if activeTab === 'torrent_network'}
        <div>
            <TvSettingRow stacked label={t('download_limit')} description={t('download_limit_desc')}>
                <TvSegmented
                        label={t('download_limit')}
                        value={String(torrentConfig.downloadRateLimitKbps ?? 0)}
                        options={downloadOptions}
                        onchange={(v) => handleRate('downloadRateLimitKbps', v)}
                />
            </TvSettingRow>

            <TvSettingRow stacked label={t('upload_limit')} description={t('upload_limit_desc')}>
                <TvSegmented
                        label={t('upload_limit')}
                        value={String(torrentConfig.uploadRateLimitKbps ?? 0)}
                        options={uploadOptions}
                        onchange={(v) => handleRate('uploadRateLimitKbps', v)}
                />
            </TvSettingRow>

            <TvSettingRow label={t('max_concurrent')} description={t('max_concurrent_desc')}>
                <TvSlider
                        label={t('max_concurrent')}
                        bind:value={torrentConfig.maxConcurrentTorrents}
                        min={1}
                        max={10}
                        step={1}
                        oncommit={() => onSave()}
                />
            </TvSettingRow>

            <TvSettingRow label={t('stop_seeding')} description={t('stop_seeding_desc')}>
                <TvSwitch label={t('stop_seeding')} bind:checked={torrentConfig.stopSeedingOnPlaybackEnd} onchange={() => onSave()} />
            </TvSettingRow>
        </div>

        <!-- ============================================================ STORAGE -->
    {:else if activeTab === 'torrent_storage'}
        <div>
            <TvSettingRow stacked label={st('max_disk_usage')} description={st('max_disk_usage_desc')}>
                <TvSegmented
                        label={st('max_disk_usage')}
                        value={String(bytesToGib(storageConfig.maxCacheBytes))}
                        options={maxDiskOptions}
                        onchange={(v) => {
                            // Below 1 GiB the cache reaper would evict almost everything.
                            storageConfig.maxCacheBytes = Math.round(Math.max(1, parseFloat(v)) * GIB);
                            onSave();
                        }}
                />
            </TvSettingRow>

            <TvSettingRow stacked label={st('min_free_disk')} description={st('min_free_disk_desc')}>
                <TvSegmented
                        label={st('min_free_disk')}
                        value={String(bytesToGib(storageConfig.minFreeBytes))}
                        options={minFreeOptions}
                        onchange={(v) => {
                            storageConfig.minFreeBytes = Math.round(Math.max(0, parseFloat(v)) * GIB);
                            onSave();
                        }}
                />
            </TvSettingRow>

            <TvSettingRow stacked label={st('finished_ttl')} description={st('finished_ttl_desc')}>
                <TvSegmented
                        label={st('finished_ttl')}
                        value={String(storageConfig.cacheTtlSeconds)}
                        options={ttlOptions}
                        onchange={(v) => { storageConfig.cacheTtlSeconds = parseInt(v); onSave(); }}
                />
            </TvSettingRow>

            <!-- Disk usage overview -->
            <div class="mt-6 space-y-4 rounded-lg border border-border/50 bg-muted/20 p-5">
                <div class="space-y-0.5">
                    <p class="text-lg font-bold">{st('storage_used')}</p>
                    <p class="text-sm tabular-nums text-muted-foreground">
                        {#if storage.stats}
                            {st('storage_of', { used: formatBytes(storage.stats.cache.usedBytes), limit: formatBytes(storageConfig.maxCacheBytes) })}
                            · {st('disk_free', { size: formatBytes(storage.stats.freeBytes) })}
                        {:else if storage.loadFailed}
                            {st('storage_load_failed')}
                        {:else}
                            …
                        {/if}
                    </p>
                </div>

                <div class="h-2.5 w-full overflow-hidden rounded-full bg-muted">
                    <div
                            class="h-full rounded-full transition-all duration-500 {usedPct >= 90 ? 'bg-destructive' : 'bg-primary'}"
                            style="width: {usedPct}%"
                    ></div>
                </div>

                <div class="flex flex-wrap items-center gap-3 p-1">
                    <button type="button" data-sn onclick={storage.refresh} disabled={storage.loading} class="{actionBtn} border-border bg-background">
                        <RefreshCw class="size-4 {storage.loading ? 'animate-spin' : ''}" />
                        {st('refresh')}
                    </button>

                    {#if canOpenFolder}
                        <button type="button" data-sn onclick={storage.openFolder} class="{actionBtn} border-border bg-background">
                            <FolderOpen class="size-4" />
                            {st('open_folder')}
                        </button>
                    {/if}

                    <button
                            type="button"
                            data-sn
                            onclick={storage.clear}
                            disabled={storage.clearing || storage.entries.length === 0}
                            class="{actionBtn} {storage.confirmClear
                                ? 'border-destructive bg-destructive text-destructive-foreground'
                                : 'border-border bg-background text-destructive'}"
                    >
                        <Trash2 class="size-4" />
                        {storage.confirmClear ? st('clear_cache_confirm') : st('clear_cache')}
                    </button>
                </div>

                <p class="text-sm text-muted-foreground">{st('clear_cache_desc')}</p>

                {#if storage.actionFailed}
                    <p class="text-sm text-destructive">{st('storage_action_failed')}</p>
                {/if}
            </div>

            <!-- Cached torrents -->
            <div class="pt-8">
                <p class="text-lg font-bold">{st('cache_entries', { num: storage.entries.length })}</p>

                {#if storage.sortedEntries.length === 0}
                    <p class="py-6 text-base text-muted-foreground">{st('cache_empty')}</p>
                {:else}
                    <div class="mt-3 divide-y divide-border/40 overflow-hidden rounded-lg border border-border/50">
                        {#each storage.sortedEntries as entry (entry.key)}
                            <div class="px-3 py-2">
                                <div class="flex items-center gap-3">
                                    <button
                                            type="button"
                                            data-sn
                                            onclick={() => storage.toggleExpanded(entry.key)}
                                            aria-expanded={!!storage.expanded[entry.key]}
                                            class="flex min-w-0 flex-1 scroll-my-24 items-center gap-3 rounded-md px-2 py-2 text-left outline-none focus:bg-secondary focus:ring-4 focus:ring-primary"
                                    >
                                        <ChevronRight class="size-5 shrink-0 text-muted-foreground transition-transform duration-200 {storage.expanded[entry.key] ? 'rotate-90' : ''}" />
                                        <div class="min-w-0">
                                            <p class="truncate text-base font-semibold">{entry.name}</p>
                                            <p class="text-sm text-muted-foreground">
                                                {formatBytes(entry.sizeBytes)}
                                                · {st('files_count', { num: entry.files.length })}
                                                · {st('last_used', { date: formatDate(entry.lastUsedMs) })}
                                            </p>
                                        </div>
                                    </button>

                                    <span class="shrink-0 rounded-full px-3 py-1 text-sm font-semibold {stateClass(entry.state)}">
                                        {stateLabel(entry.state)}
                                    </span>

                                    <button
                                            type="button"
                                            data-sn
                                            title={st('delete_entry')}
                                            aria-label={st('delete_entry')}
                                            disabled={entry.state === 'active' || storage.busyKey === entry.key || storage.clearing}
                                            onclick={() => storage.deleteEntry(entry.key)}
                                            class="inline-flex size-12 shrink-0 scroll-my-24 items-center justify-center rounded-lg text-destructive outline-none
                                                   focus:bg-destructive/10 focus:ring-4 focus:ring-destructive/50 disabled:opacity-40"
                                    >
                                        <Trash2 class="size-5" />
                                    </button>
                                </div>

                                {#if storage.expanded[entry.key]}
                                    <ul class="mb-2 ml-10 mt-2 space-y-1.5">
                                        {#each entry.files as file (file.path)}
                                            <li class="flex items-center justify-between gap-4 text-sm">
                                                <span class="truncate text-muted-foreground">{file.path}</span>
                                                <span class="shrink-0 tabular-nums">{formatBytes(file.size)}</span>
                                            </li>
                                        {/each}
                                    </ul>
                                {/if}
                            </div>
                        {/each}
                    </div>
                {/if}
            </div>
        </div>
    {/if}
</div>