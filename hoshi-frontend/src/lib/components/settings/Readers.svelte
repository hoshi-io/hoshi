<script lang="ts">
    import * as Tabs from "@/components/ui/tabs";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { fly } from "@/utils/transitions";
    import { cubicOut } from "svelte/easing";
    import SettingsSection from "@/components/settings/parts/SettingsSection.svelte";
    import SettingsTabs from "@/components/settings/parts/SettingsTabs.svelte";
    import MangaReader from "./MangaReader.svelte";
    import NovelReader from "./NovelReader.svelte";
    import type { MangaConfig, NovelConfig } from "@/api/config/types";

    let {
        mangaConfig = $bindable(),
        novelConfig = $bindable(),
        onSave
    }: {
        mangaConfig: MangaConfig,
        novelConfig: NovelConfig,
        onSave: () => Promise<void> | void
    } = $props();

    let activeTab = $state("manga_sub");

    const tabs = $derived([
        { id: "manga_sub", label: i18n.t("settings.manga") },
        { id: "novel_sub", label: i18n.t("settings.novel") }
    ]);
</script>

<SettingsSection main title={i18n.t('settings.readers')}>
    <SettingsTabs bind:value={activeTab} {tabs}>

        <Tabs.Content value="manga_sub" class="focus-visible:outline-none mt-0">
            {#if activeTab === "manga_sub"}
                <div in:fly={{ y: 8, duration: 220, easing: cubicOut }}>
                    <MangaReader bind:config={mangaConfig} {onSave} />
                </div>
            {/if}
        </Tabs.Content>

        <Tabs.Content value="novel_sub" class="focus-visible:outline-none mt-0">
            {#if activeTab === "novel_sub"}
                <div in:fly={{ y: 8, duration: 220, easing: cubicOut }}>
                    <NovelReader bind:config={novelConfig} {onSave} />
                </div>
            {/if}
        </Tabs.Content>
    </SettingsTabs>
</SettingsSection>