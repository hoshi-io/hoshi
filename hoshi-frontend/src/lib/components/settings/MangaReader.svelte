<script lang="ts">
    import { commonReaderShortcuts, type Shortcut } from "@/utils/readerShortcuts";
    import { Label } from "@/components/ui/label";
    import SettingSlider from "@/components/settings/parts/SettingSlider.svelte";
    import SegmentedControl from "@/components/settings/parts/SegmentedControl.svelte";
    import { fade } from "@/utils/transitions";
    import BookOpen from 'phosphor-svelte/lib/BookOpenIcon';
    import MoveHorizontal from 'phosphor-svelte/lib/ArrowsHorizontalIcon';
    import MoveVertical from 'phosphor-svelte/lib/ArrowsVerticalIcon';
    import GalleryVertical from 'phosphor-svelte/lib/RowsIcon';
    import ChevronLeft from 'phosphor-svelte/lib/CaretLeftIcon';
    import ChevronRight from 'phosphor-svelte/lib/CaretRightIcon';
    import Monitor from 'phosphor-svelte/lib/MonitorIcon';
    import Info from 'phosphor-svelte/lib/InfoIcon';
    import * as Kbd from "@/components/ui/kbd";
    import type { MangaConfig, MangaLayout } from "@/api/config/types";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { layoutState } from "@/stores/layout.svelte.js";

    let {
        config = $bindable(),
        onSave
    }: {
        config: MangaConfig,
        onSave: () => Promise<void> | void
    } = $props();

    /** Phones always read one page at a time (see MangaReaderState). */
    const pagesPerView = $derived(layoutState.isCompact ? 1 : config.pagesPerView);

    let localGapX = $state(config.gapX ?? 0);
    let localGapY = $state(config.gapY ?? 8);

    function handleCommitX(val: number) {
        localGapX = val;
        config.gapX = val;
        onSave();
    }
    function handleCommitY(val: number) {
        localGapY = val;
        config.gapY = val;
        onSave();
    }

    function changeLayout(v: string) {
        config.layout = v as MangaLayout;
        onSave();
    }

    const layoutOptions = [
        { value: "scroll", label: i18n.t('reader.scroll'), icon: GalleryVertical },
        { value: "paged", label: i18n.t('reader.paged'), icon: BookOpen }
    ];

    const directionOptions = [
        { value: "ltr", label: "LTR" },
        { value: "rtl", label: "RTL" }
    ];

    const pagesPerViewOptions = [
        { value: "1", label: i18n.t('reader.single_page') },
        { value: "2", label: i18n.t('reader.double_page') }
    ];

    const fitOptions = [
        { value: "width", label: i18n.t('reader.fit_width'), icon: MoveHorizontal },
        { value: "height", label: i18n.t('reader.fit_height'), icon: MoveVertical }
    ];

    function changeDirection(v: string) {
        config.direction = v as MangaConfig['direction'];
        onSave();
    }

    function changePagesPerView(v: string) {
        config.pagesPerView = Number(v) as MangaConfig['pagesPerView'];
        onSave();
    }

    function changeFitMode(v: string) {
        config.fitMode = v as MangaConfig['fitMode'];
        onSave();
    }

    const readerShortcuts = $derived<Shortcut[]>([
        {
            label: i18n.t('reader.next_page'),
            keys: [config.direction === 'rtl' ? "←" : "→", "Space"],
            hint: config.direction.toUpperCase()
        },
        {
            label: i18n.t('reader.prev_page'),
            keys: [config.direction === 'rtl' ? "→" : "←", "Shift + Space"],
            hint: config.direction.toUpperCase()
        },
        ...commonReaderShortcuts()
    ]);
</script>

<div class="flex flex-col xl:flex-row gap-8 items-start">

    <aside class="w-full xl:w-[450px] xl:sticky xl:top-24 space-y-4">
        <div class="flex items-center justify-between px-1">
            <Label class="text-sm font-semibold text-muted-foreground flex items-center gap-2">
                <Monitor class="size-3"/> {i18n.t('settings.readers_section.reader_preview')}
            </Label>
        </div>

        <div class="relative aspect-[3/4] w-full bg-muted/20 rounded-sm border border-border/40 overflow-hidden flex flex-col">

            <div class="h-7 w-full bg-card border-b border-border/40 flex items-center px-4 justify-between z-10">
                <div class="h-1.5 w-12 bg-muted-foreground/30 rounded-full"></div>
                <div class="size-2.5 bg-primary rounded-full"></div>
            </div>

            <div class="flex-1 overflow-hidden relative">
                {#if config.layout === 'scroll'}
                    <div class="h-full w-full overflow-y-auto flex flex-col items-center p-4"
                         style="row-gap: {localGapY/3}px">

                        {#each [1, 2, 3] as row}
                            <div class="w-full flex justify-center transition-all duration-300"
                                 style="column-gap: {localGapX/3}px; flex-direction: {config.direction === 'rtl' ? 'row-reverse' : 'row'}">

                                <div class="flex-1 min-w-0 aspect-[2/3] bg-background border border-border/60 rounded-sm flex items-center justify-center text-[10px] font-semibold text-muted-foreground shrink-0">
                                    {i18n.t('settings.readers_section.page')}
                                </div>

                                {#if pagesPerView === 2}
                                    <div class="flex-1 min-w-0 aspect-[2/3] bg-background border border-border/60 rounded-sm flex items-center justify-center text-[10px] font-semibold text-muted-foreground shrink-0" in:fade>
                                        {i18n.t('settings.readers_section.page')}
                                    </div>
                                {/if}
                            </div>
                        {/each}
                    </div>
                {:else}
                    <div class="w-full h-full flex items-center justify-center p-6 transition-all duration-500"
                         style="column-gap: {localGapX/3}px; flex-direction: {config.direction === 'rtl' ? 'row-reverse' : 'row'}">

                        <div class="flex-1 min-w-0 h-full max-h-[85%] aspect-[2/3] bg-background border border-border/60 rounded-sm flex flex-col items-center justify-center shadow-sm relative overflow-hidden" in:fade>
                            <div class="absolute top-3 {config.direction === 'rtl' ? 'right-3' : 'left-3'} size-2 bg-primary/40 rounded-full"></div>
                            <span class="text-xs font-semibold text-muted-foreground">P. {config.direction === 'rtl' ? (pagesPerView === 2 ? '2' : '1') : '1'}</span>
                        </div>

                        {#if pagesPerView === 2}
                            <div class="flex-1 min-w-0 h-full max-h-[85%] aspect-[2/3] bg-background border border-border/60 rounded-sm flex flex-col items-center justify-center shadow-sm relative overflow-hidden" in:fade>
                                <span class="text-xs font-semibold text-muted-foreground">P. {config.direction === 'rtl' ? '1' : '2'}</span>
                            </div>
                        {/if}
                    </div>

                    <div class="absolute inset-y-0 left-0 w-8 flex items-center justify-center text-foreground/50"><ChevronLeft class="size-6"/></div>
                    <div class="absolute inset-y-0 right-0 w-8 flex items-center justify-center text-foreground/50"><ChevronRight class="size-6"/></div>
                {/if}
            </div>

            <div class="h-7 w-full bg-card border-t border-border/40 flex items-center px-8">
                <div class="h-1.5 w-full bg-muted rounded-full overflow-hidden">
                    <div class="h-full bg-primary w-1/3"></div>
                </div>
            </div>
        </div>

        <div class="bg-muted/30 border border-border/50 rounded-sm p-3 flex gap-3">
            <Info class="size-4 text-muted-foreground shrink-0 mt-0.5"/>
            <p class="text-[11px] text-muted-foreground leading-relaxed italic">
                {i18n.t('settings.readers_section.reader_preview')}: <b>{i18n.t(config.layout === 'paged' ? 'reader.paged' : 'reader.scroll')}</b> + <b>{i18n.t(pagesPerView === 1 ? 'reader.single_page' : 'reader.double_page')}</b>.
                {i18n.t('settings.readers_section.preview_desc')}
            </p>
        </div>
    </aside>

    <div class="flex-1 w-full space-y-8">
        <div class="grid gap-8">

            <div class="space-y-3">
                <div class="space-y-1">
                    <Label class="text-[15px] font-semibold">{i18n.t('reader.reading_mode')}</Label>
                    <p class="text-sm text-muted-foreground">{i18n.t('settings.readers_section.reading_mode_desc')}</p>
                </div>
                <SegmentedControl
                        fluid
                        label={i18n.t('reader.reading_mode')}
                        value={config.layout}
                        options={layoutOptions}
                        onValueChange={changeLayout}
                />
            </div>

            <div class="grid sm:grid-cols-2 gap-6">
                <div class="space-y-3">
                    <Label class="text-[15px] font-semibold">{i18n.t('settings.readers_section.direction')}</Label>
                    <div>
                        <SegmentedControl
                                fluid
                                label={i18n.t('settings.readers_section.direction')}
                                value={config.direction}
                                options={directionOptions}
                                onValueChange={changeDirection}
                        />
                    </div>
                </div>

                {#if !layoutState.isCompact}
                    <div class="space-y-3">
                        <Label class="text-[15px] font-semibold">{i18n.t('settings.readers_section.pages_per_view')}</Label>
                        <div>
                            <SegmentedControl
                                    fluid
                                    label={i18n.t('settings.readers_section.pages_per_view')}
                                    value={String(config.pagesPerView)}
                                    options={pagesPerViewOptions}
                                    onValueChange={changePagesPerView}
                            />
                        </div>
                    </div>
                {/if}
            </div>

            <div class="space-y-3">
                <Label class="text-[15px] font-semibold">{i18n.t('reader.image_fit')}</Label>
                <div>
                    <SegmentedControl
                            fluid
                            label={i18n.t('reader.image_fit')}
                            value={config.fitMode}
                            options={fitOptions}
                            onValueChange={changeFitMode}
                    />
                </div>
            </div>

            <div class="bg-muted/20 rounded-sm p-5 border border-border/40 space-y-8">
                <div class="space-y-4">
                    <div class="flex justify-between items-center">
                        <Label class="text-[15px] font-semibold">{i18n.t('reader.gap_x')}</Label>
                        <span class="text-xs font-mono font-bold text-primary bg-primary/10 px-2 py-1 rounded-sm">{localGapX}px</span>
                    </div>
                    <SettingSlider fluid showValue={false} bind:value={localGapX} max={100} step={2} oncommit={handleCommitX} />
                </div>

                {#if config.layout === 'scroll'}
                    <div class="space-y-4" in:fade>
                        <div class="flex justify-between items-center">
                            <Label class="text-[15px] font-semibold">{i18n.t('reader.gap_y')}</Label>
                            <span class="text-xs font-mono font-bold text-primary bg-primary/10 px-2 py-1 rounded-sm">{localGapY}px</span>
                        </div>
                        <SettingSlider fluid showValue={false} bind:value={localGapY} max={100} step={2} oncommit={handleCommitY} />
                    </div>
                {/if}
            </div>
        </div>

        <div class="grid grid-cols-1 md:grid-cols-2 gap-x-12 border-t border-border/40">
            {#each readerShortcuts as shortcut}
                <div class="flex items-center justify-between py-4 border-b border-border/40">
                    <div class="flex flex-col gap-0.5">
                        <span class="text-sm font-medium">{shortcut.label}</span>
                        {#if shortcut.hint}
                            <span class="text-[10px] text-muted-foreground uppercase tracking-wider">{shortcut.hint}</span>
                        {/if}
                    </div>
                    <Kbd.Group>
                        {#each shortcut.keys as key, i}
                            <Kbd.Root>{key}</Kbd.Root>
                            {#if i < shortcut.keys.length - 1}
                                <span class="text-xs text-muted-foreground/50 mx-1">/</span>
                            {/if}
                        {/each}
                    </Kbd.Group>
                </div>
            {/each}
        </div>
    </div>
</div>