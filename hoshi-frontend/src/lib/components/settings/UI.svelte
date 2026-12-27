<script lang="ts">
    import { scale } from "@/utils/transitions";
    import { Switch } from "@/components/ui/switch";
    import { Label } from "@/components/ui/label";
    import type { UiConfig } from "@/api/config/types";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { themeManager } from "@/stores/theme.svelte";
    import Check from 'phosphor-svelte/lib/CheckIcon';
    import Pencil from 'phosphor-svelte/lib/PencilSimpleIcon';
    import { goto } from "$app/navigation";
    import { Button } from "@/components/ui/button";
    import { homeState } from "@/app/home.svelte.js";
    import { homeEditor } from "@/app/homeEditor.svelte.js";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";
    import SettingsSection from "@/components/settings/parts/SettingsSection.svelte";
    import SettingRow from "@/components/settings/parts/SettingRow.svelte";
    import { APP_FONTS, FONTS } from "@/utils/fonts";
    import SegmentedControl from "@/components/settings/parts/SegmentedControl.svelte";
    import { viewPrefs, type ViewPrefs } from "@/stores/viewPrefs.svelte";

    let {
        config = $bindable(),
        onSave
    }: {
        config: UiConfig,
        onSave: () => Promise<void> | void
    } = $props();

    const themes = $derived([
        { id: 'light', label: i18n.t('settings.ui_section.theme_light'), classes: 'bg-zinc-50 text-zinc-950 border-zinc-200' },
        { id: 'dark', label: i18n.t('settings.ui_section.theme_dark'), classes: 'bg-zinc-900 text-zinc-50 border-zinc-800' },
        { id: 'oled', label: 'OLED', classes: 'bg-black text-white border-zinc-900' }
    ]);

    const colorPresets = [
        { name: 'Purple', value: '#a855f7' },
        { name: 'Blue', value: '#3b82f6' },
        { name: 'Cyan', value: '#06b6d4' },
        { name: 'Green', value: '#22c55e' },
        { name: 'Amber', value: '#f59e0b' },
        { name: 'Orange', value: '#f97316' },
        { name: 'Rose', value: '#f43f5e' },
        { name: 'Pink', value: '#ec4899' },
    ];

    const accent = $derived(themeManager.accentColor || '');
    const isPreset = $derived(colorPresets.some((p) => p.value.toLowerCase() === accent.toLowerCase()));

    function changeTheme(themeId: string) {
        themeManager.setTheme(themeId);
    }

    function setPresetColor(color: string) {
        themeManager.setAccentColor(color);
    }

    function handleCustomColor(event: Event) {
        const input = event.target as HTMLInputElement;
        themeManager.setAccentColor(input.value);
    }

    // Labels are translated and can be long, so title language stays a dropdown.
    const titleLanguageItems = [
        { value: "romaji", label: i18n.t('settings.ui_section.title_language_romaji') },
        { value: "english", label: i18n.t('settings.ui_section.title_language_english') },
        { value: "native", label: i18n.t('settings.ui_section.title_language_native') },
        { value: "chinese", label: i18n.t('settings.ui_section.title_language_chinese') },
    ];

    const startPageItems = [
        { value: "home", label: i18n.t('layout.home') },
        { value: "list", label: i18n.t('layout.list') },
        { value: "schedule", label: i18n.t('layout.schedule') },
        { value: "search", label: i18n.t('layout.search') },
    ];

    // Three short options: a segmented control is quicker than opening a menu.
    async function customizeHome() {
        if (!homeState.hasData) await homeState.load();
        homeEditor.start();
        await goto('/');
    }
</script>

<SettingsSection
        title={i18n.t('settings.interface')}
        description={i18n.t('settings.ui_section.interface_desc')}
>
    <SettingRow
            stacked
            label={i18n.t('settings.general_section.theme')}
            description={i18n.t('settings.general_section.theme_desc')}
    >
        <div role="radiogroup" aria-label={i18n.t('settings.general_section.theme')} class="grid grid-cols-1 sm:grid-cols-3 gap-3 w-full">
            {#each themes as theme (theme.id)}
                {@const selected = themeManager.theme === theme.id}
                <button
                        type="button"
                        role="radio"
                        aria-checked={selected}
                        onclick={() => changeTheme(theme.id)}
                        class="relative flex items-center justify-center h-14 rounded-sm border-2 font-bold overflow-hidden transition-all duration-200
                               focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50 {theme.classes}
                               {selected
                                   ? 'ring-2 ring-primary ring-offset-2 ring-offset-background border-transparent'
                                   : 'opacity-80 hover:opacity-100 hover:-translate-y-px active:scale-[0.98] border-transparent'}"
                >
                    {theme.label}
                    {#if selected}
                        <div in:scale={{ start: 0.4, duration: 200 }} class="absolute top-1.5 right-1.5 bg-primary rounded-full p-0.5">
                            <Check class="size-3 text-primary-foreground" />
                        </div>
                    {/if}
                </button>
            {/each}
        </div>
    </SettingRow>

    <SettingRow
            stacked
            label={i18n.t('settings.general_section.accent_color')}
            description={i18n.t('settings.general_section.accent_color_desc')}
    >
        <div class="flex flex-wrap items-center gap-x-3 gap-y-3">
            {#each colorPresets as preset (preset.value)}
                {@const selected = accent.toLowerCase() === preset.value.toLowerCase()}
                <button
                        type="button"
                        onclick={() => setPresetColor(preset.value)}
                        aria-label={preset.name}
                        aria-pressed={selected}
                        title={preset.name}
                        class="grid place-items-center size-9 rounded-full shadow-sm transition-all duration-200 active:scale-90 hover:scale-110
                               focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-offset-2 focus-visible:ring-offset-background
                               {selected ? 'ring-2 ring-offset-2 ring-offset-background scale-105' : ''}"
                        style="background-color: {preset.value}; --tw-ring-color: {preset.value}"
                >
                    {#if selected}
                        <Check class="size-4 text-white drop-shadow" weight="bold" />
                    {/if}
                </button>
            {/each}

            <div class="h-6 w-px bg-border/60 mx-1 hidden sm:block"></div>

            <!-- Custom colour: rainbow swatch until a non-preset colour is active, then it shows that colour. -->
            <label
                    title={i18n.t('settings.ui_section.custom_color')}
                    class="relative grid place-items-center size-9 rounded-full shadow-sm cursor-pointer transition-all duration-200 hover:scale-110 active:scale-90
                           focus-within:ring-2 focus-within:ring-primary/50 focus-within:ring-offset-2 focus-within:ring-offset-background
                           {!isPreset && accent ? 'ring-2 ring-offset-2 ring-offset-background scale-105' : ''}"
                    style="background: {!isPreset && accent
                        ? accent
                        : 'conic-gradient(from 0deg, #f43f5e, #f59e0b, #22c55e, #06b6d4, #3b82f6, #a855f7, #f43f5e)'};
                        {!isPreset && accent ? `--tw-ring-color: ${accent}` : ''}"
            >
                <input
                        type="color"
                        value={accent || '#ffffff'}
                        onchange={handleCustomColor}
                        aria-label={i18n.t('settings.ui_section.custom_color')}
                        class="absolute inset-0 size-full opacity-0 cursor-pointer"
                />
                {#if !isPreset && accent}
                    <Check class="size-4 text-white drop-shadow pointer-events-none" weight="bold" />
                {/if}
            </label>

            <span class="text-xs font-mono font-semibold uppercase tracking-wide text-muted-foreground tabular-nums">{accent}</span>
        </div>
    </SettingRow>

    <SettingRow
            stacked
            label={i18n.t('settings.ui_section.app_font')}
            description={i18n.t('settings.ui_section.app_font_desc')}
    >
        <div role="radiogroup" aria-label={i18n.t('settings.ui_section.app_font')} class="grid grid-cols-2 sm:grid-cols-4 gap-2 w-full">
            {#each APP_FONTS as id (id)}
                {@const selected = themeManager.font === id}
                <button
                        type="button"
                        role="radio"
                        aria-checked={selected}
                        onclick={() => themeManager.setFont(id)}
                        class="flex flex-col items-start gap-0.5 rounded-sm border-2 px-3 py-2 text-left transition-colors
                               focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50
                               {selected ? 'border-primary bg-primary/10' : 'border-border/50 hover:bg-muted/50'}"
                        style="font-family: {FONTS[id].stack}"
                >
                    <span class="text-lg font-semibold leading-tight">Aa</span>
                    <span class="text-xs text-muted-foreground truncate w-full">
                        {id === 'system' ? i18n.t('settings.ui_section.app_font_system') : FONTS[id].label}
                    </span>
                </button>
            {/each}
        </div>
    </SettingRow>

    <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-4 py-5 border-b border-border/40">
        <div class="space-y-0.5 pr-4">
            <Label class="text-[15px] font-semibold leading-snug">{i18n.t('settings.ui_section.title_language')}</Label>
            <p class="text-sm text-muted-foreground leading-snug">{i18n.t('settings.ui_section.title_language_desc')}</p>
        </div>
        <ResponsiveSelect
                bind:value={config.titleLanguage}
                items={titleLanguageItems}
                class="rounded-sm h-11 w-full sm:max-w-65 capitalize"
                onValueChange={onSave}
        />
    </div>

    <SettingRow
            label={i18n.t('settings.ui_section.start_page')}
            description={i18n.t('settings.ui_section.start_page_desc')}
    >
        <ResponsiveSelect
                bind:value={config.startPage}
                items={startPageItems}
                class="rounded-sm h-11 w-full sm:max-w-65"
                onValueChange={onSave}
        />
    </SettingRow>

    <SettingRow
            inline
            for="cardPreviews"
            label={i18n.t('settings.ui_section.card_previews')}
            description={i18n.t('settings.ui_section.card_previews_desc')}
    >
        <Switch id="cardPreviews" bind:checked={config.cardPreviews} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            inline
            for="performanceMode"
            label={i18n.t('settings.ui_section.performance_mode')}
            description={i18n.t('settings.ui_section.performance_mode_desc')}
    >
        <Switch id="performanceMode" checked={themeManager.performance} onCheckedChange={(on) => themeManager.setPerformance(on)} />
    </SettingRow>

    <SettingRow
            inline
            for="highContrast"
            label={i18n.t('settings.ui_section.high_contrast')}
            description={i18n.t('settings.ui_section.high_contrast_desc')}
    >
        <Switch id="highContrast" checked={themeManager.contrast} onCheckedChange={(on) => themeManager.setContrast(on)} />
    </SettingRow>

    <SettingRow
            label={i18n.t('settings.ui_section.customize_home')}
            description={i18n.t('settings.ui_section.customize_home_desc')}
    >
        <Button variant="outline" class="rounded-sm" onclick={customizeHome}>
            <Pencil class="size-4" />
            {i18n.t('settings.ui_section.customize_home_button')}
        </Button>
    </SettingRow>

    <SettingRow
            inline
            for="disableCardTrailers"
            label={i18n.t('settings.ui_section.disable_card_trailers')}
            description={i18n.t('settings.ui_section.disable_card_trailers_desc')}
    >
        <Switch id="disableCardTrailers" bind:checked={config.disableCardTrailers} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            inline
            for="disableHeroTrailers"
            label={i18n.t('settings.ui_section.disable_hero_trailers')}
            description={i18n.t('settings.ui_section.disable_hero_trailers_desc')}
    >
        <Switch id="disableHeroTrailers" bind:checked={config.disableHeroTrailers} onCheckedChange={onSave} />
    </SettingRow>
</SettingsSection>

<SettingsSection
        class="mt-10"
        title={i18n.t('settings.ui_section.schedule')}
        description={i18n.t('settings.ui_section.schedule_desc')}
>
    <SettingRow label={i18n.t('schedule.days_ahead')} description={i18n.t('settings.ui_section.days_ahead_desc')}>
        <SegmentedControl
                label={i18n.t('schedule.days_ahead')}
                value={String(viewPrefs.data.scheduleDaysAhead)}
                options={[3, 7, 14].map((n) => ({ value: String(n), label: i18n.t('schedule.days', { num: n }) }))}
                onValueChange={(v) => viewPrefs.set({ scheduleDaysAhead: Number(v) as ViewPrefs['scheduleDaysAhead'] })}
        />
    </SettingRow>
    <SettingRow label={i18n.t('schedule.time_format')} description={i18n.t('settings.ui_section.time_format_desc')}>
        <SegmentedControl
                label={i18n.t('schedule.time_format')}
                value={viewPrefs.data.timeFormat}
                options={[{ value: '24h', label: '24h' }, { value: '12h', label: '12h' }]}
                onValueChange={(v) => viewPrefs.set({ timeFormat: v as ViewPrefs['timeFormat'] })}
        />
    </SettingRow>
    <SettingRow label={i18n.t('schedule.week_starts')} description={i18n.t('settings.ui_section.week_starts_desc')}>
        <SegmentedControl
                label={i18n.t('schedule.week_starts')}
                value={String(viewPrefs.data.weekStart)}
                options={[{ value: '1', label: i18n.t('schedule.monday') }, { value: '0', label: i18n.t('schedule.sunday') }]}
                onValueChange={(v) => viewPrefs.set({ weekStart: Number(v) as ViewPrefs['weekStart'] })}
        />
    </SettingRow>
</SettingsSection>

<SettingsSection
        class="mt-10"
        title={i18n.t('settings.ui_section.list')}
        description={i18n.t('settings.ui_section.list_desc')}
>
    <SettingRow label={i18n.t('list.view')} description={i18n.t('settings.ui_section.list_density_desc')}>
        <SegmentedControl
                label={i18n.t('list.view')}
                value={viewPrefs.data.listDensity}
                options={[
                    { value: 'comfortable', label: i18n.t('list.density_comfortable') },
                    { value: 'compact', label: i18n.t('list.density_compact') },
                    { value: 'rows', label: i18n.t('list.density_rows') },
                ]}
                onValueChange={(v) => viewPrefs.set({ listDensity: v as ViewPrefs['listDensity'] })}
        />
    </SettingRow>
    {#each [['status', 'list.badge_status'], ['progress', 'list.badge_progress'], ['score', 'list.badge_score']] as [badge, key] (badge)}
        {@const b = badge as keyof ViewPrefs['listBadges']}
        <SettingRow
                inline
                for={`listBadge-${b}`}
                label={i18n.t('settings.ui_section.show_badge', { badge: i18n.t(key) })}
                description={i18n.t('settings.ui_section.show_badge_desc')}
                disabled={viewPrefs.data.listDensity === 'rows'}
        >
            <Switch
                    id={`listBadge-${b}`}
                    checked={viewPrefs.data.listBadges[b]}
                    disabled={viewPrefs.data.listDensity === 'rows'}
                    onCheckedChange={(on) => viewPrefs.set({ listBadges: { ...viewPrefs.data.listBadges, [b]: on } })}
            />
        </SettingRow>
    {/each}
</SettingsSection>
