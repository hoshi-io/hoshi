<script lang="ts">
    import { onDestroy } from "svelte";
    import { fly } from "@/utils/transitions";
    import { cubicOut } from "svelte/easing";
    import * as Tabs from "@/components/ui/tabs";
    import { Switch } from "@/components/ui/switch";
    import { Input } from "@/components/ui/input";
    import type { TorrentConfig } from "@/api/config/types";
    import { i18n } from "@/stores/i18n.svelte.js";
    import {
        GIB, t, formatBytes, bytesToGib, formatDate, parseList, withCurrent, resolutionOptions,
        getCodecOptions, getBatchOptions, TTL_PRESETS, ttlLabel, stateLabel, stateClass, TorrentStorage
    } from "@/app/torrentSettings.svelte.js";
    import RefreshCw from 'phosphor-svelte/lib/ArrowsClockwiseIcon';
    import FolderOpen from 'phosphor-svelte/lib/FolderOpenIcon';
    import Trash2 from 'phosphor-svelte/lib/TrashIcon';
    import ChevronRight from 'phosphor-svelte/lib/CaretRightIcon';
    import { platform } from "@tauri-apps/plugin-os";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";
    import SettingsSection from "@/components/settings/parts/SettingsSection.svelte";
    import SettingRow from "@/components/settings/parts/SettingRow.svelte";
    import SegmentedControl from "@/components/settings/parts/SegmentedControl.svelte";

    let {
        torrentConfig = $bindable(),
        onSave
    }: {
        torrentConfig: TorrentConfig,
        onSave: () => Promise<void> | void
    } = $props();

    const os = platform();
    const canOpenFolder = os !== "android" && os !== "ios";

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

    // -------------------------------------------------------------- select options

    const codecOptions = $derived(getCodecOptions());
    const batchOptions = $derived(getBatchOptions());

    const ttlOptions = $derived(withCurrent(TTL_PRESETS, torrentConfig.finishedFileTtlSeconds, ttlLabel));

    // ------------------------------------------------------------------ handlers

    function handleListChange(key: "preferredGroups" | "excludeKeywords", el: HTMLInputElement) {
        torrentConfig[key] = parseList(el.value);
        el.value = torrentConfig[key].join(", ");
        onSave();
    }

    function handleResolutionChange(val: string) {
        torrentConfig.preferredResolution = val;
        onSave();
    }

    function handleCodecChange(val: string) {
        torrentConfig.preferredCodec = val === "any" ? null : val;
        onSave();
    }

    function handleBatchChange(val: string) {
        torrentConfig.requireBatch = val === "any" ? null : val === "batch";
        onSave();
    }

    function handleMinSeedersChange(el: HTMLInputElement) {
        const n = parseInt(el.value);
        torrentConfig.minSeeders = Number.isFinite(n) && n > 0 ? n : 0;
        el.value = torrentConfig.minSeeders.toString();
        onSave();
    }

    function handleMaxConcurrentChange(el: HTMLInputElement) {
        const n = parseInt(el.value);
        torrentConfig.maxConcurrentTorrents = Number.isFinite(n) && n > 0 ? n : 1;
        el.value = torrentConfig.maxConcurrentTorrents.toString();
        onSave();
    }

    function handleRateChange(key: "downloadRateLimitKbps" | "uploadRateLimitKbps", el: HTMLInputElement) {
        const n = parseInt(el.value);
        // Empty / 0 / garbage means "unlimited".
        torrentConfig[key] = Number.isFinite(n) && n > 0 ? n : null;
        el.value = torrentConfig[key]?.toString() ?? "";
        onSave();
    }

    function handleMaxDiskChange(el: HTMLInputElement) {
        const gib = parseFloat(el.value);
        // Below 1 GiB the cache reaper would evict almost everything, so clamp.
        const fallback = bytesToGib(torrentConfig.maxDiskUsageBytes);
        const clamped = Number.isFinite(gib) ? Math.max(1, gib) : fallback;
        torrentConfig.maxDiskUsageBytes = Math.round(clamped * GIB);
        el.value = bytesToGib(torrentConfig.maxDiskUsageBytes).toString();
        onSave();
    }

    function handleMinFreeDiskChange(el: HTMLInputElement) {
        const gib = parseFloat(el.value);
        const clamped = Number.isFinite(gib) ? Math.max(0, gib) : bytesToGib(torrentConfig.minFreeDiskSpaceBytes);
        torrentConfig.minFreeDiskSpaceBytes = Math.round(clamped * GIB);
        el.value = bytesToGib(torrentConfig.minFreeDiskSpaceBytes).toString();
        onSave();
    }

    function handleTtlChange(val: string) {
        torrentConfig.finishedFileTtlSeconds = parseInt(val);
        onSave();
    }


    // ------------------------------------------------------------------ tabs

    const tabs = [
        { id: "torrent_selection", label: () => t("tab_selection") },
        { id: "torrent_network", label: () => t("tab_network") },
        { id: "torrent_storage", label: () => t("tab_storage") }
    ];

    // Dependent settings stay visible but inert while auto-select is off.
    const selectionOff = $derived(!torrentConfig.autoSelect);

    const fieldWidth = "w-full sm:w-72";

    // ------------------------------------------------------------------ storage

    let activeTab = $state("torrent_selection");
    const storage = new TorrentStorage();
    const usedPct = $derived(storage.usedPct(torrentConfig.maxDiskUsageBytes));

    $effect(() => {
        if (activeTab === "torrent_storage") storage.refresh();
    });

    onDestroy(() => storage.destroy());
</script>

<SettingsSection variant="bare" title={i18n.t('settings.torrent')} description={t('torrent_desc')}>
    <Tabs.Root bind:value={activeTab} class="w-full">
        <div class="pt-1 pb-2">
            <Tabs.List class="flex w-full sm:inline-flex sm:w-auto h-auto gap-1 p-1 rounded-lg bg-muted/50">
                {#each tabs as tab (tab.id)}
                    <Tabs.Trigger
                            value={tab.id}
                            class="flex-1 sm:flex-none h-9 px-5 rounded-md text-sm font-semibold text-muted-foreground
                                   transition-all duration-200 hover:text-foreground
                                   data-[state=active]:bg-background data-[state=active]:text-foreground
                                   data-[state=active]:shadow-sm data-[state=active]:ring-1 data-[state=active]:ring-border/60
                                   focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/40"
                    >
                        {tab.label()}
                    </Tabs.Trigger>
                {/each}
            </Tabs.List>
        </div>

        <!-- AUTO SELECTION -->
        <Tabs.Content value="torrent_selection" class="focus-visible:outline-none mt-0">
            {#if activeTab === "torrent_selection"}
                <div in:fly={{ y: 8, duration: 220, easing: cubicOut }}>
                    <SettingRow
                            inline
                            for="autoSelect"
                            label={t('auto_select')}
                            description={t('auto_select_desc')}
                    >
                        <Switch id="autoSelect" bind:checked={torrentConfig.autoSelect} onCheckedChange={onSave} />
                    </SettingRow>

                    <SettingRow disabled={selectionOff} label={t('preferred_groups')} description={t('preferred_groups_desc')}>
                        <Input
                                value={torrentConfig.preferredGroups.join(", ")}
                                onchange={(e) => handleListChange("preferredGroups", e.currentTarget)}
                                placeholder="Group1, Group2"
                                disabled={selectionOff}
                                class="rounded-sm h-11 {fieldWidth}"
                        />
                    </SettingRow>

                    <SettingRow disabled={selectionOff} label={t('preferred_resolution')} description={t('preferred_resolution_desc')}>
                        <SegmentedControl
                                label={t('preferred_resolution')}
                                value={torrentConfig.preferredResolution}
                                options={resolutionOptions}
                                onValueChange={handleResolutionChange}
                        />
                    </SettingRow>

                    <SettingRow disabled={selectionOff} label={t('preferred_codec')} description={t('preferred_codec_desc')}>
                        <SegmentedControl
                                label={t('preferred_codec')}
                                value={torrentConfig.preferredCodec ?? "any"}
                                options={codecOptions}
                                onValueChange={handleCodecChange}
                        />
                    </SettingRow>

                    <SettingRow
                            inline
                            for="preferDualAudio"
                            disabled={selectionOff}
                            label={t('prefer_dual_audio')}
                            description={t('prefer_dual_audio_desc')}
                    >
                        <Switch id="preferDualAudio" bind:checked={torrentConfig.preferDualAudio} disabled={selectionOff} onCheckedChange={onSave} />
                    </SettingRow>

                    <SettingRow disabled={selectionOff} label={t('require_batch')} description={t('require_batch_desc')}>
                        <div class="w-full sm:w-60">
                            <ResponsiveSelect
                                    value={torrentConfig.requireBatch == null ? "any" : torrentConfig.requireBatch ? "batch" : "single"}
                                    items={batchOptions}
                                    class="rounded-sm h-11"
                                    onValueChange={handleBatchChange}
                            />
                        </div>
                    </SettingRow>

                    <SettingRow disabled={selectionOff} label={t('min_seeders')} description={t('min_seeders_desc')}>
                        <Input
                                type="number" min="0" step="1"
                                value={torrentConfig.minSeeders}
                                onchange={(e) => handleMinSeedersChange(e.currentTarget)}
                                disabled={selectionOff}
                                class="rounded-sm h-11 w-full sm:w-32"
                        />
                    </SettingRow>

                    <SettingRow disabled={selectionOff} label={t('exclude_keywords')} description={t('exclude_keywords_desc')}>
                        <Input
                                value={torrentConfig.excludeKeywords.join(", ")}
                                onchange={(e) => handleListChange("excludeKeywords", e.currentTarget)}
                                placeholder="CAM, HDTS, hardsub"
                                disabled={selectionOff}
                                class="rounded-sm h-11 {fieldWidth}"
                        />
                    </SettingRow>

                    <SettingRow
                            inline
                            for="fallbackToManual"
                            disabled={selectionOff}
                            label={t('fallback_to_manual')}
                            description={t('fallback_to_manual_desc')}
                    >
                        <Switch id="fallbackToManual" bind:checked={torrentConfig.fallbackToManual} disabled={selectionOff} onCheckedChange={onSave} />
                    </SettingRow>
                </div>
            {/if}
        </Tabs.Content>

        <!-- NETWORK & PLAYBACK -->
        <Tabs.Content value="torrent_network" class="focus-visible:outline-none mt-0">
            {#if activeTab === "torrent_network"}
                <div in:fly={{ y: 8, duration: 220, easing: cubicOut }}>
                    <SettingRow label={t('download_limit')} description={t('download_limit_desc')}>
                        <div class="flex items-center gap-3 w-full sm:w-52">
                            <Input
                                    type="number" min="0" step="1"
                                    value={torrentConfig.downloadRateLimitKbps ?? ""}
                                    onchange={(e) => handleRateChange("downloadRateLimitKbps", e.currentTarget)}
                                    placeholder={t('unlimited')}
                                    class="rounded-sm h-11"
                            />
                            <span class="text-sm text-muted-foreground shrink-0 w-9">KB/s</span>
                        </div>
                    </SettingRow>

                    <SettingRow label={t('upload_limit')} description={t('upload_limit_desc')}>
                        <div class="flex items-center gap-3 w-full sm:w-52">
                            <Input
                                    type="number" min="0" step="1"
                                    value={torrentConfig.uploadRateLimitKbps ?? ""}
                                    onchange={(e) => handleRateChange("uploadRateLimitKbps", e.currentTarget)}
                                    placeholder={t('unlimited')}
                                    class="rounded-sm h-11"
                            />
                            <span class="text-sm text-muted-foreground shrink-0 w-9">KB/s</span>
                        </div>
                    </SettingRow>

                    <SettingRow label={t('max_concurrent')} description={t('max_concurrent_desc')}>
                        <Input
                                type="number" min="1" step="1"
                                value={torrentConfig.maxConcurrentTorrents}
                                onchange={(e) => handleMaxConcurrentChange(e.currentTarget)}
                                class="rounded-sm h-11 w-full sm:w-32"
                        />
                    </SettingRow>

                    <SettingRow inline for="stopSeeding" label={t('stop_seeding')} description={t('stop_seeding_desc')}>
                        <Switch id="stopSeeding" bind:checked={torrentConfig.stopSeedingOnPlaybackEnd} onCheckedChange={onSave} />
                    </SettingRow>
                </div>
            {/if}
        </Tabs.Content>

        <!-- STORAGE -->
        <Tabs.Content value="torrent_storage" class="focus-visible:outline-none mt-0">
            {#if activeTab === "torrent_storage"}
                <div in:fly={{ y: 8, duration: 220, easing: cubicOut }}>
                    <SettingRow label={t('max_disk_usage')} description={t('max_disk_usage_desc')}>
                        <div class="flex items-center gap-3 w-full sm:w-44">
                            <Input
                                    type="number" min="1" step="0.5"
                                    value={bytesToGib(torrentConfig.maxDiskUsageBytes)}
                                    onchange={(e) => handleMaxDiskChange(e.currentTarget)}
                                    class="rounded-sm h-11"
                            />
                            <span class="text-sm text-muted-foreground shrink-0 w-7">GB</span>
                        </div>
                    </SettingRow>

                    <SettingRow label={t('min_free_disk')} description={t('min_free_disk_desc')}>
                        <div class="flex items-center gap-3 w-full sm:w-44">
                            <Input
                                    type="number" min="0" step="0.5"
                                    value={bytesToGib(torrentConfig.minFreeDiskSpaceBytes)}
                                    onchange={(e) => handleMinFreeDiskChange(e.currentTarget)}
                                    class="rounded-sm h-11"
                            />
                            <span class="text-sm text-muted-foreground shrink-0 w-7">GB</span>
                        </div>
                    </SettingRow>

                    <SettingRow label={t('finished_ttl')} description={t('finished_ttl_desc')}>
                        <div class="w-full sm:w-60">
                            <ResponsiveSelect
                                    value={torrentConfig.finishedFileTtlSeconds.toString()}
                                    items={ttlOptions}
                                    class="rounded-sm h-11"
                                    onValueChange={handleTtlChange}
                            />
                        </div>
                    </SettingRow>

                    <!-- Disk usage overview -->
                    <div class="mt-6 rounded-sm border border-border/40 bg-muted/20 p-5 space-y-4">
                        <div class="flex flex-wrap items-start justify-between gap-x-4 gap-y-3">
                            <div class="space-y-0.5 min-w-0">
                                <p class="text-[15px] font-semibold leading-snug">{t('storage_used')}</p>
                                <p class="text-sm text-muted-foreground tabular-nums">
                                    {#if storage.stats}
                                        {t('storage_of', {
                                            used: formatBytes(storage.stats.usedBytes),
                                            limit: formatBytes(torrentConfig.maxDiskUsageBytes)
                                        })}
                                        · {t('disk_free', { size: formatBytes(storage.stats.freeBytes) })}
                                    {:else if storage.loadFailed}
                                        {t('storage_load_failed')}
                                    {:else}
                                        …
                                    {/if}
                                </p>
                            </div>

                            <div class="flex flex-wrap items-center gap-2">
                                <button
                                        type="button"
                                        class="inline-flex items-center gap-2 rounded-sm border border-border bg-background h-10 px-3 text-sm font-medium hover:bg-muted/60 transition-colors disabled:opacity-50"
                                        onclick={storage.refresh}
                                        disabled={storage.loading}
                                >
                                    <RefreshCw class="size-4 {storage.loading ? 'animate-spin' : ''}" /> {t('refresh')}
                                </button>
                                {#if canOpenFolder}
                                    <button
                                            type="button"
                                            class="inline-flex items-center gap-2 rounded-sm border border-border bg-background h-10 px-3 text-sm font-medium hover:bg-muted/60 transition-colors"
                                            onclick={storage.openFolder}
                                    >
                                        <FolderOpen class="size-4" /> {t('open_folder')}
                                    </button>
                                {/if}
                                <button
                                        type="button"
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
                        </div>

                        <div class="h-2 w-full rounded-full bg-muted overflow-hidden">
                            <div
                                    class="h-full rounded-full transition-all duration-500 {usedPct >= 90 ? 'bg-destructive' : 'bg-primary'}"
                                    style="width: {usedPct}%"
                            ></div>
                        </div>

                        <p class="text-xs text-muted-foreground">{t('clear_cache_desc')}</p>

                        {#if storage.actionFailed}
                            <p class="text-sm text-destructive">{t('storage_action_failed')}</p>
                        {/if}
                    </div>

                    <!-- Cached torrents -->
                    <div class="pt-8">
                        <p class="text-[15px] font-semibold">{t('cache_entries', { num: storage.entries.length })}</p>

                        {#if storage.sortedEntries.length === 0}
                            <p class="text-sm text-muted-foreground py-6">{t('cache_empty')}</p>
                        {:else}
                            <div class="mt-3 rounded-sm border border-border/40 divide-y divide-border/40 overflow-hidden">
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
                                                    <p class="text-sm font-medium truncate">{entry.name}</p>
                                                    {#each entry.usedBy ?? [] as usage (usage.cid)}
                                                        <p class="text-xs truncate">
                                                            <a
                                                                    href={`/c/${usage.cid}`}
                                                                    class="font-semibold text-primary hover:underline"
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

                                            <span class="shrink-0 rounded-full px-2.5 py-0.5 text-xs font-semibold {stateClass(entry.state)}">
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
                        {/if}
                    </div>
                </div>
            {/if}
        </Tabs.Content>
    </Tabs.Root>
</SettingsSection>