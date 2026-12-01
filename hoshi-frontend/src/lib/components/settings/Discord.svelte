<script lang="ts">
    import { i18n } from "@/stores/i18n.svelte.js";
    import { Switch } from "@/components/ui/switch";
    import type { DiscordConfig } from "@/api/config/types";
    import SettingsSection from "@/components/settings/parts/SettingsSection.svelte";
    import SettingRow from "@/components/settings/parts/SettingRow.svelte";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";

    let {
        config = $bindable(),
        onSave
    }: {
        config: DiscordConfig,
        onSave: () => Promise<void> | void
    } = $props();

    // Options that only matter while the title itself is shown.
    let titleOff = $derived(!config.enabled || !config.showTitle);

    const statusDisplayItems = $derived([
        { value: "app", label: i18n.t('settings.discord_section.status_display_app') },
        { value: "title", label: i18n.t('settings.discord_section.status_display_title') },
        { value: "episode", label: i18n.t('settings.discord_section.status_display_episode') },
    ]);
</script>

<SettingsSection
        title={i18n.t('settings.discord')}
        description={i18n.t('settings.discord_section.discord_desc')}
>
    <SettingRow
            inline
            for="discordEnabled"
            label={i18n.t('settings.discord_section.enabled')}
            description={i18n.t('settings.discord_section.enabled_desc')}
    >
        <Switch id="discordEnabled" bind:checked={config.enabled} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            inline
            for="showWatching"
            disabled={!config.enabled}
            label={i18n.t('settings.discord_section.show_watching')}
            description={i18n.t('settings.discord_section.show_watching_desc')}
    >
        <Switch id="showWatching" bind:checked={config.showWatching} disabled={!config.enabled} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            inline
            for="showReading"
            disabled={!config.enabled}
            label={i18n.t('settings.discord_section.show_reading')}
            description={i18n.t('settings.discord_section.show_reading_desc')}
    >
        <Switch id="showReading" bind:checked={config.showReading} disabled={!config.enabled} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            inline
            for="showBrowsing"
            disabled={!config.enabled}
            label={i18n.t('settings.discord_section.show_browsing')}
            description={i18n.t('settings.discord_section.show_browsing_desc')}
    >
        <Switch id="showBrowsing" bind:checked={config.showBrowsing} disabled={!config.enabled} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            inline
            for="showTitle"
            disabled={!config.enabled}
            label={i18n.t('settings.discord_section.show_title')}
            description={i18n.t('settings.discord_section.show_title_desc')}
    >
        <Switch id="showTitle" bind:checked={config.showTitle} disabled={!config.enabled} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            inline
            for="showEpisode"
            disabled={titleOff}
            label={i18n.t('settings.discord_section.show_episode')}
            description={i18n.t('settings.discord_section.show_episode_desc')}
    >
        <Switch id="showEpisode" bind:checked={config.showEpisode} disabled={titleOff} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            inline
            for="showHoverText"
            disabled={titleOff}
            label={i18n.t('settings.discord_section.show_hover_text')}
            description={i18n.t('settings.discord_section.show_hover_text_desc')}
    >
        <Switch id="showHoverText" bind:checked={config.showHoverText} disabled={titleOff} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            disabled={titleOff}
            label={i18n.t('settings.discord_section.status_display')}
            description={i18n.t('settings.discord_section.status_display_desc')}
    >
        <ResponsiveSelect
                bind:value={config.statusDisplay}
                items={statusDisplayItems}
                class="rounded-sm h-11 w-full sm:max-w-65"
                onValueChange={onSave}
        />
    </SettingRow>

    <SettingRow
            inline
            for="hideNsfw"
            disabled={!config.enabled}
            label={i18n.t('settings.discord_section.hide_nsfw')}
            description={i18n.t('settings.discord_section.hide_nsfw_desc')}
    >
        <Switch id="hideNsfw" bind:checked={config.hideNsfw} disabled={!config.enabled} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            inline
            for="showButtons"
            disabled={titleOff}
            label={i18n.t('settings.discord_section.show_buttons')}
            description={i18n.t('settings.discord_section.show_buttons_desc')}
    >
        <Switch id="showButtons" bind:checked={config.showButtons} disabled={titleOff} onCheckedChange={onSave} />
    </SettingRow>
</SettingsSection>
