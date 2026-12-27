<script lang="ts">
    import { fly, fade } from "@/utils/transitions";
    import { appConfig } from "@/stores/config.svelte.js";
    import PuzzleIcon from 'phosphor-svelte/lib/PuzzlePieceIcon';
    import LinkBreak from 'phosphor-svelte/lib/LinkBreakIcon';
    import Server from 'phosphor-svelte/lib/HardDrivesIcon';
    import Mic2 from 'phosphor-svelte/lib/MicrophoneIcon';
    import AudioLines from 'phosphor-svelte/lib/WaveformIcon';
    import Captions from 'phosphor-svelte/lib/ClosedCaptioningIcon';
    import Gauge from 'phosphor-svelte/lib/GaugeIcon';
    import Cpu from 'phosphor-svelte/lib/CpuIcon';
    import Palette from 'phosphor-svelte/lib/PaletteIcon';
    import Type from 'phosphor-svelte/lib/TextTIcon';
    import AlignCenter from 'phosphor-svelte/lib/TextAlignCenterIcon';
    import Activity from 'phosphor-svelte/lib/PulseIcon';
    import Contrast from 'phosphor-svelte/lib/CircleHalfIcon';
    import Sparkles from 'phosphor-svelte/lib/SparkleIcon';
    import SlidersHorizontal from 'phosphor-svelte/lib/SlidersHorizontalIcon';
    import Maximize from 'phosphor-svelte/lib/CornersOutIcon';
    import Maximize2 from 'phosphor-svelte/lib/ArrowsOutSimpleIcon';
    import FrameCorners from 'phosphor-svelte/lib/FrameCornersIcon';
    import Baseline from 'phosphor-svelte/lib/TextUnderlineIcon';
    import Brush from 'phosphor-svelte/lib/PaintBrushIcon';
    import Ruler from 'phosphor-svelte/lib/RulerIcon';
    import Square from 'phosphor-svelte/lib/SquareIcon';
    import PaintBucket from 'phosphor-svelte/lib/PaintBucketIcon';
    import MoveVertical from 'phosphor-svelte/lib/ArrowsVerticalIcon';
    import Timer from 'phosphor-svelte/lib/TimerIcon';
    import Droplet from 'phosphor-svelte/lib/DropIcon';
    import Layers from 'phosphor-svelte/lib/StackIcon';
    import Leaf from 'phosphor-svelte/lib/LeafIcon';
    import Lock from 'phosphor-svelte/lib/LockIcon';
    import EyeOff from 'phosphor-svelte/lib/EyeSlashIcon';
    import FastForward from 'phosphor-svelte/lib/FastForwardIcon';
    import SettingsRow from "@/components/player/settings/SettingsRow.svelte";
    import SettingsOptionList from "@/components/player/settings/SettingsOptionList.svelte";
    import SettingsHeader from "@/components/player/settings/SettingsHeader.svelte";
    import SettingsSegmentedRow from "@/components/player/settings/SettingsSegmentedRow.svelte";
    import SettingsSwitchRow from "@/components/player/settings/SettingsSwitchRow.svelte";
    import SettingsSliderRow from "@/components/player/settings/SettingsSliderRow.svelte";
    import SettingsColorRow from "@/components/player/settings/SettingsColorRow.svelte";
    import type { WatchState } from "@/app/watch.svelte.js";
    import type { PlaybackTrack } from "@/app/watch.svelte.js";
    import { SPEED_STEPS, formatSpeed } from "@/app/watch.svelte.js";
    import {i18n} from "@/stores/i18n.svelte.js";

    let { pageState, isMobile = false, onClose }: {
        pageState: WatchState,
        isMobile?: boolean,
        /** Closes the whole menu once a source, track or speed is picked. Without it, the menu goes back to its first page. */
        onClose?: () => void
    } = $props();

    type SectionId = "source" | "server" | "audio" | "subtitles" | "quality" | "speed" | "video" | "subtitleStyle";
    type OptionId = "font";

    let activeSection = $state<SectionId | null>(null);
    let activeOption = $state<OptionId | null>(null);

    let langDisplayNames: Intl.DisplayNames | null = null;
    try {
        langDisplayNames = new Intl.DisplayNames(["en"], { type: "language" });
    } catch {
        langDisplayNames = null;
    }

    function languageName(code: string): string | null {
        const normalized = code.trim().toLowerCase();
        if (!normalized || normalized === "und" || !langDisplayNames) return null;
        try {
            const name = langDisplayNames.of(normalized);
            if (!name || name.toLowerCase() === normalized) return null;
            return name;
        } catch {
            return null;
        }
    }

    function isFilenameLikeTitle(title: string): boolean {
        return /\.(srt|vtt|ass|ssa|sub|ttml)$/i.test(title.trim());
    }

    function baseTrackLabel(track: PlaybackTrack): string {
        if (track.title && !isFilenameLikeTitle(track.title)) return track.title;
        if (track.lang) return languageName(track.lang) || track.lang;
        return track.title || `Track ${track.id}`;
    }

    function buildTrackLabels(tracks: PlaybackTrack[]): Map<number, string> {
        const bases = tracks.map(t => ({ id: t.id, base: baseTrackLabel(t) }));
        const totals = new Map<string, number>();
        for (const { base } of bases) totals.set(base, (totals.get(base) ?? 0) + 1);

        const seen = new Map<string, number>();
        const labels = new Map<number, string>();
        for (const { id, base } of bases) {
            if ((totals.get(base) ?? 1) <= 1) {
                labels.set(id, base);
                continue;
            }
            const index = (seen.get(base) ?? 0) + 1;
            seen.set(base, index);
            labels.set(id, index === 1 ? base : `${base} (${index})`);
        }
        return labels;
    }

    function qualityLabel(track: PlaybackTrack): string {
        if (track.title) return track.title;
        const parts: string[] = [];
        if (track.h) parts.push(`${track.h}p`);
        if (track.bitrate) {
            const mbps = track.bitrate / 1_000_000;
            parts.push(mbps >= 1 ? `${mbps.toFixed(1)} Mbps` : `${Math.round(track.bitrate / 1000)} kbps`);
        }
        return parts.length ? parts.join(" · ") : `Track ${track.id}`;
    }

    // --- Track-based section data ---
    const currentSource = $derived(
        pageState.extensionItems.find(i => i.value === pageState.selectedExtension)?.label || i18n.t("watch.settings.default")
    );
    const currentServer = $derived(
        pageState.serverItems.find(i => i.value === pageState.selectedServer)?.label || i18n.t("watch.settings.default")
    );
    // Torrent sources have no servers to pick from.
    const showServer = $derived(!pageState.isTorrent && pageState.serverItems.length > 0);
    const audioLabels = $derived.by(() => buildTrackLabels(pageState.audioTracks));
    const subtitleLabels = $derived.by(() => buildTrackLabels(pageState.subtitleTracks));

    const currentAudio = $derived.by(() => {
        const track = pageState.audioTracks.find(t => t.selected);
        return track ? audioLabels.get(track.id) ?? baseTrackLabel(track) : i18n.t("watch.settings.default");
    });
    const currentSub = $derived.by(() => {
        const track = pageState.subtitleTracks.find(t => t.selected);
        return track ? subtitleLabels.get(track.id) ?? baseTrackLabel(track) : i18n.t("watch.settings.off");
    });
    const currentQuality = $derived.by(() => {
        const track = pageState.videoTracks.find(t => t.selected);
        return track ? qualityLabel(track) : i18n.t("watch.settings.auto");
    });

    const speedLabel = (s: number) => s === 1 ? i18n.t("watch.settings.speed_normal") : formatSpeed(s);
    const speedOptions = SPEED_STEPS.map(s => ({ id: String(s), label: speedLabel(s) }));

    const activeSubId = $derived.by(() => {
        const selected = pageState.subtitleTracks.find(t => t.selected);
        return selected ? String(selected.id) : i18n.t("watch.settings.off");
    });
    const activeAudioId = $derived.by(() => {
        const selected = pageState.audioTracks.find(t => t.selected);
        return selected ? String(selected.id) : "";
    });
    const activeVideoId = $derived.by(() => {
        const selected = pageState.videoTracks.find(t => t.selected);
        return selected ? String(selected.id) : "";
    });

    // --- Plain "choose one" options for player/subtitle settings ---
    const anime4kTierOptions = [
        { id: "off", label: i18n.t("settings.player_section.anime4k_off") },
        { id: "fast", label: i18n.t("settings.player_section.anime4k_fast") },
        { id: "hq", label: i18n.t("settings.player_section.anime4k_hq") },
    ];
    const anime4kModeOptions = [
        { id: "a", label: "A" },
        { id: "b", label: "B" },
        { id: "c", label: "C" },
    ];

    const hwdecOptions = [
        { id: "auto-safe", label: i18n.t("watch.settings.video_section.hwdec_auto_safe") },
        { id: "auto", label: i18n.t("watch.settings.video_section.hwdec_auto") },
        { id: "no", label: i18n.t("watch.settings.video_section.hwdec_software") }
    ];
    const scaleOptions = [
        { id: "bilinear", label: i18n.t("watch.settings.video_section.scale_fast") },
        { id: "spline36", label: i18n.t("watch.settings.video_section.scale_balanced") },
        { id: "ewa_lanczossharp", label: i18n.t("watch.settings.video_section.scale_sharp") }
    ];
    const fitOptions = [
        { id: "contain", label: i18n.t("watch.settings.video_section.fit_contain") },
        { id: "cover", label: i18n.t("watch.settings.video_section.fit_cover") },
        { id: "fill", label: i18n.t("watch.settings.video_section.fit_fill") }
    ];
    const fontOptions = [
        { id: "sans-serif", label: "Sans-serif" },
        { id: "serif", label: "Serif" },
        { id: "monospace", label: "Monospace" },
        { id: "Arial", label: "Arial" },
        { id: "Roboto", label: "Roboto" },
        { id: "Open Sans", label: "Open Sans" },
        { id: "Trebuchet MS", label: "Trebuchet MS" },
        { id: "Georgia", label: "Georgia" },
        { id: "Comic Sans MS", label: "Comic Sans MS" }
    ];
    const fontSizeOptions = [
        { id: "36", label: i18n.t("watch.settings.subtitle_style_section.size_small") },
        { id: "55", label: i18n.t("watch.settings.subtitle_style_section.size_medium") },
        { id: "70", label: i18n.t("watch.settings.subtitle_style_section.size_large") },
        { id: "85", label: i18n.t("watch.settings.subtitle_style_section.size_extra_large") }
    ];
    const alignmentOptions = [
        { id: "auto", label: i18n.t("watch.settings.subtitle_style_section.align_auto") },
        { id: "left", label: i18n.t("watch.settings.subtitle_style_section.align_left") },
        { id: "center", label: i18n.t("watch.settings.subtitle_style_section.align_center") },
        { id: "right", label: i18n.t("watch.settings.subtitle_style_section.align_right") }
    ];

    function labelFor(options: { id: string; label: string }[], id: string | undefined, fallback: string) {
        return options.find(o => o.id === id)?.label ?? fallback;
    }

    const currentFont = $derived(labelFor(fontOptions, appConfig.data?.subtitles.font, appConfig.data?.subtitles.font ?? "Sans-serif"));

    function selectOption(action: () => void) {
        action();
        if (onClose) return onClose();
        activeSection = null;
        activeOption = null;
    }

    function selectSubOption(action: () => void) {
        action();
        activeOption = null;
    }

    function goBack() {
        if (activeOption) {
            activeOption = null;
        } else {
            activeSection = null;
        }
    }

    // --- Titles + option views (replaces the copy-pasted per-option markup) ---
    const sectionTitle = $derived.by(() => {
        switch (activeSection) {
            case "source": return i18n.t("watch.settings.source");
            case "server": return i18n.t("watch.settings.server");
            case "audio": return i18n.t("watch.settings.audio_track");
            case "subtitles": return i18n.t("watch.settings.subtitles");
            case "quality": return i18n.t("watch.settings.quality");
            case "speed": return i18n.t("watch.settings.speed");
            case "video": return i18n.t("watch.settings.video");
            case "subtitleStyle": return i18n.t("watch.settings.subtitle_style");
            default: return "";
        }
    });

    type OptionView = {
        title: string;
        options: { id: string; label: string }[];
        activeId: string;
        apply: (id: string) => void;
    };

    const optionView = $derived.by((): OptionView | null => {
        const cfg = appConfig.data;
        if (!activeOption || !cfg) return null;
        switch (activeOption) {
            case "font":
                return { title: i18n.t("watch.settings.subtitle_style_section.font"), options: fontOptions, activeId: cfg.subtitles.font, apply: (id) => appConfig.update({ subtitles: { font: id } }) };
        }
    });

    // One scroll container per view (the old subtitle-style view nested two).
    const scrollClass = $derived(
        isMobile ? "" : (activeSection === "subtitleStyle" || activeSection === "video") && !activeOption ? "max-h-[min(28rem,60vh)] overflow-y-auto" : "max-h-64 overflow-y-auto"
    );
</script>

{#snippet menuContent()}
    {#if optionView}
        <div in:fly={{ x: 8, duration: 150 }} class="flex flex-col py-0.5">
            <SettingsHeader title={optionView.title} onclick={goBack} />
            <div class="flex flex-col [&>*]:shrink-0 {scrollClass}">
                <SettingsOptionList
                        options={optionView.options}
                        activeId={optionView.activeId}
                        onSelect={(id) => selectSubOption(() => optionView.apply(id))}
                />
            </div>
        </div>

    {:else if activeSection === null}
        <!-- Main Settings Menu -->
        <div in:fly={{ x: -8, duration: 150 }} class="flex flex-col py-0.5">

            {#if pageState.extensionItems.length > 0}
                <SettingsRow icon={PuzzleIcon} label={i18n.t("watch.settings.source")} value={currentSource} onclick={() => activeSection = "source"} />
            {/if}

            {#if showServer}
                <SettingsRow icon={Server} label={i18n.t("watch.settings.server")} value={currentServer} onclick={() => activeSection = "server"} />
            {/if}

            {#if pageState.supportsDub}
                <SettingsSwitchRow
                        icon={Mic2}
                        label={i18n.t("watch.settings.dub_audio")}
                        checked={pageState.isDub}
                        onCheckedChange={() => pageState.toggleDub()}
                />
            {/if}

            {#if appConfig.data?.player}
                <SettingsRow icon={Cpu} label={i18n.t("watch.settings.video")} onclick={() => activeSection = "video"} />
            {/if}

            {#if appConfig.data?.subtitles}
                <SettingsRow icon={Palette} label={i18n.t("watch.settings.subtitle_style")} onclick={() => activeSection = "subtitleStyle"} />
            {/if}

            <div class="h-px bg-border my-1 mx-2"></div>

            <SettingsRow icon={FastForward} label={i18n.t("watch.settings.speed")} value={speedLabel(pageState.speed)} onclick={() => activeSection = "speed"} />

            {#if pageState.videoTracks.length > 1}
                <SettingsRow icon={Gauge} label={i18n.t("watch.settings.quality")} value={currentQuality} onclick={() => activeSection = "quality"} />
            {/if}

            {#if pageState.audioTracks.length > 1}
                <SettingsRow icon={AudioLines} label={i18n.t("watch.settings.audio_track")} value={currentAudio} onclick={() => activeSection = "audio"} />
            {/if}

            {#if pageState.subtitleTracks.length > 0}
                <SettingsRow icon={Captions} label={i18n.t("watch.settings.subtitles")} value={currentSub} onclick={() => activeSection = "subtitles"} />
            {/if}
        </div>

    {:else}
        <!-- Submenu View -->
        <div in:fly={{ x: 8, duration: 150 }} class="flex flex-col py-0.5">
            <SettingsHeader title={sectionTitle} onclick={goBack} />

            <div class="flex flex-col [&>*]:shrink-0 {scrollClass}">
                {#if activeSection === "source"}
                    <SettingsOptionList
                            options={pageState.extensionItems.map(i => ({ id: i.value, label: i.label, hint: i.hint }))}
                            activeId={pageState.selectedExtension}
                            onSelect={(id) => selectOption(() => pageState.selectExtension(id))}
                    />
                    {#if pageState.canUnlinkSelected}
                        <div class="h-px bg-border my-1 mx-2"></div>
                        <button
                                onclick={() => selectOption(() => pageState.unlinkSelectedExtension())}
                                class="flex items-center gap-3 w-full min-h-11 px-3 py-1.5 rounded-sm text-left text-sm text-muted-foreground outline-none transition-colors hover:bg-accent hover:text-foreground focus-visible:bg-accent"
                        >
                            <LinkBreak class="w-4 h-4 shrink-0" />
                            <span class="flex-1 truncate">{i18n.t("content.unlink_source", { name: currentSource })}</span>
                        </button>
                    {/if}

                {:else if activeSection === "server"}
                    <SettingsOptionList
                            options={pageState.serverItems.map(i => ({ id: i.value, label: i.label }))}
                            activeId={pageState.selectedServer}
                            onSelect={(id) => selectOption(() => pageState.selectServer(id))}
                    />

                {:else if activeSection === "audio"}
                    <SettingsOptionList
                            options={pageState.audioTracks.map(t => ({ id: String(t.id), label: audioLabels.get(t.id) ?? baseTrackLabel(t) }))}
                            activeId={activeAudioId}
                            onSelect={(id) => selectOption(() => pageState.setAudioTrack(Number(id)))}
                    />

                {:else if activeSection === "video" && appConfig.data}
                    {@const player = appConfig.data.player}
                    <SettingsSegmentedRow
                            icon={FrameCorners}
                            label={i18n.t("watch.settings.video_section.video_fit")}
                            options={fitOptions}
                            activeId={player.videoFit}
                            onSelect={(id) => appConfig.update({ player: { videoFit: id } })}
                    />
                    <SettingsSegmentedRow
                            icon={Cpu}
                            label={i18n.t("watch.settings.video_section.hardware_decoding")}
                            options={hwdecOptions}
                            activeId={player.hwdec}
                            onSelect={(id) => appConfig.update({ player: { hwdec: id } })}
                    />
                    <SettingsSwitchRow
                            icon={Leaf}
                            label={i18n.t("settings.player_section.low_power")}
                            checked={player.lowPower}
                            onCheckedChange={(v) => appConfig.update({ player: { lowPower: v } })}
                    />

                    <!-- Low power overrides all of these. -->
                    <div class="flex flex-col transition-opacity {player.lowPower ? 'opacity-50' : ''}" inert={player.lowPower}>
                        <SettingsSegmentedRow
                                icon={Maximize}
                                label={i18n.t("watch.settings.video_section.upscale_quality")}
                                options={scaleOptions}
                                activeId={player.scaleAlgorithm}
                                onSelect={(id) => appConfig.update({ player: { scaleAlgorithm: id } })}
                        />

                        <div class="h-px bg-border my-1 mx-2"></div>

                        <SettingsSwitchRow
                                icon={Activity}
                                label={i18n.t("watch.settings.video_section.smooth_motion")}
                                checked={player.interpolation}
                                onCheckedChange={(v) => appConfig.update({ player: { interpolation: v } })}
                        />
                        <SettingsSwitchRow
                                icon={Contrast}
                                label={i18n.t("watch.settings.video_section.reduce_banding")}
                                checked={player.deband}
                                onCheckedChange={(v) => appConfig.update({ player: { deband: v } })}
                        />

                        <div class="h-px bg-border my-1 mx-2"></div>

                        <SettingsSegmentedRow
                                icon={Sparkles}
                                label={i18n.t("settings.player_section.anime4k")}
                                options={anime4kTierOptions}
                                activeId={player.anime4kTier}
                                onSelect={(id) => appConfig.update({ player: { anime4kTier: id } })}
                        />
                        {#if player.anime4kTier !== "off"}
                            <SettingsSegmentedRow
                                    icon={SlidersHorizontal}
                                    label={i18n.t("settings.player_section.anime4k_mode")}
                                    options={anime4kModeOptions}
                                    activeId={player.anime4kMode}
                                    onSelect={(id) => appConfig.update({ player: { anime4kMode: id } })}
                            />
                        {/if}
                    </div>

                {:else if activeSection === "subtitleStyle" && appConfig.data}
                    {@const sub = appConfig.data.subtitles}

                    <!-- Text -->
                    <SettingsRow icon={Type} label={i18n.t("watch.settings.subtitle_style_section.font")} value={currentFont} onclick={() => activeOption = "font"} />
                    <SettingsSegmentedRow
                            icon={Baseline}
                            label={i18n.t("watch.settings.subtitle_style_section.font_size")}
                            options={fontSizeOptions}
                            activeId={String(sub.fontSize)}
                            onSelect={(id) => appConfig.update({ subtitles: { fontSize: Number(id) } })}
                    />
                    <SettingsSliderRow
                            icon={Maximize2}
                            label={i18n.t("watch.settings.subtitle_style_section.size_scale", { "scale": sub.scale.toFixed(2) })}
                            value={sub.scale} min={0.5} max={2} step={0.05}
                            onInput={(v) => appConfig.update({ subtitles: { scale: v } })}
                    />
                    <SettingsColorRow
                            icon={Palette}
                            label={i18n.t("watch.settings.subtitle_style_section.text_color")}
                            value={sub.color}
                            onInput={(v) => appConfig.update({ subtitles: { color: v } })}
                    />

                    <div class="h-px bg-border my-1 mx-2"></div>

                    <!-- Outline -->
                    <SettingsColorRow
                            icon={Brush}
                            label={i18n.t("watch.settings.subtitle_style_section.outline_color")}
                            value={sub.borderColor}
                            onInput={(v) => appConfig.update({ subtitles: { borderColor: v } })}
                    />
                    <SettingsSliderRow
                            icon={Ruler}
                            label={i18n.t("watch.settings.subtitle_style_section.outline_size", { "size": sub.borderSize })}
                            value={sub.borderSize} min={0} max={6} step={0.5}
                            onInput={(v) => appConfig.update({ subtitles: { borderSize: v } })}
                    />

                    <div class="h-px bg-border my-1 mx-2"></div>

                    <!-- Background -->
                    <SettingsSwitchRow
                            icon={Square}
                            label={i18n.t("watch.settings.subtitle_style_section.background_box")}
                            checked={sub.backgroundColor !== null}
                            onCheckedChange={(v) => appConfig.update({ subtitles: { backgroundColor: v ? "#000000AA" : null } })}
                    />
                    {#if sub.backgroundColor !== null}
                        <SettingsColorRow
                                nested
                                label={i18n.t("watch.settings.subtitle_style_section.background_color")}
                                value={sub.backgroundColor.slice(0, 7)}
                                onInput={(v) => appConfig.update({ subtitles: { backgroundColor: v + "AA" } })}
                        />
                    {/if}

                    <div class="h-px bg-border my-1 mx-2"></div>

                    <!-- Shadow -->
                    <SettingsColorRow
                            icon={Droplet}
                            label={i18n.t("watch.settings.subtitle_style_section.shadow_color")}
                            value={sub.shadowColor.slice(0, 7)}
                            onInput={(v) => appConfig.update({ subtitles: { shadowColor: v + "FF" } })}
                    />
                    <SettingsSliderRow
                            icon={Layers}
                            label={i18n.t("watch.settings.subtitle_style_section.shadow_offset", { "offset": sub.shadowOffset })}
                            value={sub.shadowOffset} min={0} max={6} step={0.5}
                            onInput={(v) => appConfig.update({ subtitles: { shadowOffset: v } })}
                    />

                    <div class="h-px bg-border my-1 mx-2"></div>

                    <!-- Position & timing -->
                    <SettingsSliderRow
                            icon={MoveVertical}
                            label={i18n.t("watch.settings.subtitle_style_section.position", { "percent": sub.position })}
                            value={sub.position} min={0} max={100} step={1}
                            onInput={(v) => appConfig.update({ subtitles: { position: v } })}
                    />
                    <SettingsSegmentedRow
                            icon={AlignCenter}
                            label={i18n.t("watch.settings.subtitle_style_section.alignment")}
                            options={alignmentOptions}
                            activeId={sub.justify}
                            onSelect={(id) => appConfig.update({ subtitles: { justify: id as any } })}
                    />
                    <SettingsSliderRow
                            icon={Timer}
                            label={i18n.t("watch.settings.subtitle_style_section.delay", { "seconds": sub.delay.toFixed(1) })}
                            value={sub.delay} min={-10} max={10} step={0.1}
                            onInput={(v) => appConfig.update({ subtitles: { delay: v } })}
                    />

                    <div class="h-px bg-border my-1 mx-2"></div>

                    <!-- Filtering -->
                    <SettingsSwitchRow
                            icon={Lock}
                            label={i18n.t("watch.settings.subtitle_style_section.force_style")}
                            checked={sub.forceStyle}
                            onCheckedChange={(v) => appConfig.update({ subtitles: { forceStyle: v } })}
                    />
                    <SettingsSwitchRow
                            icon={EyeOff}
                            label={i18n.t("watch.settings.subtitle_style_section.hide_sdh")}
                            checked={sub.sdhFilter}
                            onCheckedChange={(v) => appConfig.update({ subtitles: { sdhFilter: v, sdhFilterHarder: v ? sub.sdhFilterHarder : false } })}
                    />
                    {#if sub.sdhFilter}
                        <SettingsSwitchRow
                                nested
                                label={i18n.t("watch.settings.subtitle_style_section.sdh_aggressive")}
                                checked={sub.sdhFilterHarder}
                                onCheckedChange={(v) => appConfig.update({ subtitles: { sdhFilterHarder: v } })}
                        />
                    {/if}

                {:else if activeSection === "speed"}
                    <SettingsOptionList
                            options={speedOptions}
                            activeId={String(pageState.speed)}
                            onSelect={(id) => selectOption(() => pageState.setSpeed(Number(id)))}
                    />

                {:else if activeSection === "quality"}
                    <SettingsOptionList
                            options={pageState.videoTracks.map(t => ({ id: String(t.id), label: qualityLabel(t) }))}
                            activeId={activeVideoId}
                            onSelect={(id) => selectOption(() => pageState.setVideoTrack(Number(id)))}
                    />

                {:else if activeSection === "subtitles"}
                    <SettingsOptionList
                            options={[{ id: "off", label: i18n.t("watch.settings.off") }, ...pageState.subtitleTracks.map(t => ({ id: String(t.id), label: subtitleLabels.get(t.id) ?? baseTrackLabel(t) }))]}
                            activeId={activeSubId}
                            onSelect={(id) => selectOption(() => pageState.setSubtitleTrack(id === "off" ? null : Number(id)))}
                    />
                {/if}
            </div>
        </div>
    {/if}
{/snippet}

{#if !isMobile}
    <!-- Desktop: Floating Popup -->
    <div
            in:fly={{ y: 12, duration: 200 }}
            out:fade={{ duration: 150 }}
            class="absolute bottom-full right-0 mb-12 w-102 bg-popover border border-border rounded-sm shadow-2xl text-sm overflow-hidden flex flex-col p-1.5 z-50 text-popover-foreground"
    >
        {@render menuContent()}
    </div>
{:else}
    <div class="flex flex-col text-sm text-foreground w-full">
        {@render menuContent()}
    </div>
{/if}