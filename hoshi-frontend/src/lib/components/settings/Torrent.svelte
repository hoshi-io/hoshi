<script lang="ts">
    import { fly } from "@/utils/transitions";
    import { cubicOut } from "svelte/easing";
    import * as Tabs from "@/components/ui/tabs";
    import { Switch } from "@/components/ui/switch";
    import { Input } from "@/components/ui/input";
    import type { TorrentConfig } from "@/api/config/types";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { t, parseList, resolutionOptions, getCodecOptions, getBatchOptions } from "@/app/torrentSettings.svelte.js";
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

    // -------------------------------------------------------------- select options

    const codecOptions = $derived(getCodecOptions());
    const batchOptions = $derived(getBatchOptions());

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

    // ------------------------------------------------------------------ tabs

    const tabs = [
        { id: "torrent_selection", label: () => t("tab_selection") },
        { id: "torrent_network", label: () => t("tab_network") }
    ];

    // Dependent settings stay visible but inert while auto-select is off.
    const selectionOff = $derived(!torrentConfig.autoSelect);

    const fieldWidth = "w-full sm:w-72";

    let activeTab = $state("torrent_selection");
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
    </Tabs.Root>
</SettingsSection>