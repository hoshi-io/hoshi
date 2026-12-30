<script lang="ts">
    import { onDestroy, onMount } from "svelte";
    import { invoke } from "@tauri-apps/api/core";
    import * as Drawer from "@/components/ui/drawer";
    import { WatchState, formatSpeed } from "@/app/watch.svelte.js";
    import { appConfig } from "@/stores/config.svelte.js";

    import PlayerHeader from "@/components/player/PlayerHeader.svelte";
    import LoadingError from "@/components/player/LoadingError.svelte";
    import SeekOverlay from "@/components/player/SeekOverlay.svelte";
    import LevelIndicator from "@/components/player/LevelIndicator.svelte";
    import DesktopControls from "@/components/player/DesktopControls.svelte";
    import MobileControls from "@/components/player/MobileControls.svelte";
    import { i18n } from "@/stores/i18n.svelte";
    import SettingsMenu from "@/components/player/settings/SettingsMenu.svelte";
    import { layoutState } from "@/stores/layout.svelte.js";
    import TorrentBanner from "@/components/player/TorrentBanner.svelte";
    import TorrentPickerDialog from "@/components/player/TorrentPickerDialog.svelte";
    import { setWindowFullscreen, isWindowFullscreen } from "@/utils/fullscreen";
    import EpisodeList from "@/components/player/EpisodeList.svelte";
    import { EpisodeSheet } from "@/components/player/episodeSheet.svelte.js";
    import { fly } from "@/utils/transitions";
    import ExtensionManager from "@/components/settings/ExtensionManager.svelte";
    import { primaryMetadata } from "@/api/content/types";
    import { toast } from "svelte-sonner";
    import { revealItemInDir } from "@tauri-apps/plugin-opener";

    const pageState = new WatchState();

    onDestroy(() => {
        pageState.destroy();
    });

    let isFullscreen = $state(false);
    let showSettings = $state(false);

    const HIDE_DELAY_DESKTOP_MS = 500;
    const HIDE_DELAY_MOBILE_MS = 3000;
    let showControls = $state(true);
    let hideTimer: ReturnType<typeof setTimeout> | null = null;
    let isHoveringControls = $state(false);

    function clearHideTimer() {
        if (hideTimer) {
            clearTimeout(hideTimer);
            hideTimer = null;
        }
    }

    function scheduleHide() {
        clearHideTimer();

        if (
            pageState.isPaused ||
            pageState.isScrubbing ||
            showSettings ||
            pageState.showTorrentPicker ||
            pageState.showMatchDialog ||
            sheet.open ||
            isHoveringControls
        ) {
            return;
        }

        const delay = layoutState.isMobile
            ? HIDE_DELAY_MOBILE_MS
            : HIDE_DELAY_DESKTOP_MS;

        hideTimer = setTimeout(() => {
            if (!isHoveringControls) {
                showControls = false;
            }
        }, delay);
    }

    function handleActivity() {
        showControls = true;
        scheduleHide();
    }

    function handleKeydown(e: KeyboardEvent) {
        if (pageState.showTorrentPicker || pageState.showMatchDialog) return;
        const target = e.target as HTMLElement;
        if (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable) return;
        if (e.ctrlKey || e.metaKey || e.altKey) return;

        handleActivity();

        switch (e.key.toLowerCase()) {
            case " ":
            case "k":
                e.preventDefault();
                pageState.togglePlay();
                break;
            case "arrowleft":
            case "j":
                e.preventDefault();
                pageState.seekRelative(-(appConfig.data?.player.seekStep ?? 10));
                break;
            case "arrowright":
            case "l":
                e.preventDefault();
                pageState.seekRelative(appConfig.data?.player.seekStep ?? 10);
                break;
            case "arrowup":
                e.preventDefault();
                pageState.setVolume(Math.min(100, pageState.volume + 5));
                break;
            case "arrowdown":
                e.preventDefault();
                pageState.setVolume(Math.max(0, pageState.volume - 5));
                break;
            case "m":
                pageState.toggleMute();
                break;
            case "f":
                toggleFullscreen();
                break;
            case "n":
                pageState.goToNext();
                break;
            case "p":
                pageState.goToPrevious();
                break;
            case "[":
                pageState.stepSpeed(-1).then(flashSpeed);
                break;
            case "]":
                pageState.stepSpeed(1).then(flashSpeed);
                break;
            case "backspace":
                pageState.setSpeed(1).then(flashSpeed);
                break;
            case "s":
                if (!e.repeat) takeScreenshot(!e.shiftKey);
                break;
            case "e": toggleEpisodes(); break;
            case "escape": if (sheet.open) sheet.open = false; else if (showSettings) showSettings = false; break;
        }
    }

    let screenshotBusy = false;

    async function takeScreenshot(withSubs = true) {
        if (!pageState.isStreamLoaded || screenshotBusy) return;
        screenshotBusy = true;
        try {
            const res = await pageState.takeScreenshot(withSubs);
            // Mobile already showed the share sheet.
            if (!layoutState.isMobileOs) {
                toast.success(i18n.t(res.copied ? 'watch.screenshot.copied' : 'watch.screenshot.saved'), {
                    action: { label: i18n.t('watch.screenshot.open_folder'), onClick: () => revealItemInDir(res.path) },
                });
            }
        } catch (err) {
            console.error("Screenshot failed", err);
            toast.error(i18n.t('watch.screenshot.failed'));
        } finally {
            screenshotBusy = false;
        }
    }

    let showSpeedFlash = $state(false);
    let speedFlashTimer: ReturnType<typeof setTimeout> | null = null;

    function flashSpeed() {
        showSpeedFlash = true;
        if (speedFlashTimer) clearTimeout(speedFlashTimer);
        speedFlashTimer = setTimeout(() => showSpeedFlash = false, 900);
    }

    // --- MOBILE GESTURE STATE ---
    let lastTapTime = 0;
    let touchStartY = 0;

    // Visual Seek State
    let seekAmount = $state(0);
    let showSeekOverlay = $state(false);
    let seekSide = $state<'left' | 'right'>('right');
    let seekOverlayTimer: ReturnType<typeof setTimeout> | null = null;

    // Visual Brightness/Volume State
    let brightness = $state(50);
    let volume = $state(50);
    let showBrightnessOverlay = $state(false);
    let showVolumeOverlay = $state(false);
    let brightnessOverlayTimer: ReturnType<typeof setTimeout> | null = null;
    let volumeOverlayTimer: ReturnType<typeof setTimeout> | null = null;

    const sheet = new EpisodeSheet();

    // Settings and the episode list are mutually exclusive: opening one closes the other.
    function toggleEpisodes() {
        if (!pageState.hasEpisodeList) return;
        sheet.toggle();
        if (sheet.open) showSettings = false;
    }

    function toggleSettings() {
        showSettings = !showSettings;
        if (showSettings) sheet.open = false;
    }

    const SWIPE_SENSITIVITY = 4;

    function flashBrightnessOverlay() {
        showBrightnessOverlay = true;
        if (brightnessOverlayTimer) clearTimeout(brightnessOverlayTimer);
        brightnessOverlayTimer = setTimeout(() => {
            showBrightnessOverlay = false;
        }, 800);
    }

    function flashVolumeOverlay() {
        showVolumeOverlay = true;
        if (volumeOverlayTimer) clearTimeout(volumeOverlayTimer);
        volumeOverlayTimer = setTimeout(() => {
            showVolumeOverlay = false;
        }, 800);
    }

    async function adjustBrightness(diffPx: number) {
        const delta = diffPx / SWIPE_SENSITIVITY;
        if (!Number.isFinite(delta) || delta === 0) return;
        brightness = Math.min(100, Math.max(0, (Number.isFinite(brightness) ? brightness : 50) + delta));
        flashBrightnessOverlay();
        try {
            await invoke("set_immersive_brightness", { level: brightness / 100 });
        } catch (e) {
            console.error("Failed to set brightness", e);
        }
    }

    async function adjustVolume(diffPx: number) {
        const delta = diffPx / SWIPE_SENSITIVITY;
        if (!Number.isFinite(delta) || delta === 0) return;
        volume = Math.min(100, Math.max(0, (Number.isFinite(volume) ? volume : 50) + delta));
        flashVolumeOverlay();
        try {
            await invoke("set_immersive_volume", { level: volume / 100 });
        } catch (e) {
            console.error("Failed to set volume", e);
        }
    }

    function toggleControlsTap() {
        if (sheet.open) {
            sheet.open = false;
            return;
        }
        showControls = !showControls;
        if (showControls) handleActivity();
    }

    function handleMobileTap(side: 'left' | 'right') {
        const now = Date.now();
        const DOUBLE_TAP_DELAY = 300;

        if (now - lastTapTime < DOUBLE_TAP_DELAY || showSeekOverlay) {
            const step = appConfig.data?.player.seekStep ?? 10;
            const delta = side === 'left' ? -step : step;

            if (showSeekOverlay && seekSide !== side) {
                seekAmount = 0;
            }

            seekSide = side;
            seekAmount += delta;
            pageState.seekRelative(delta);
            handleActivity();

            showSeekOverlay = true;

            if (seekOverlayTimer) clearTimeout(seekOverlayTimer);
            seekOverlayTimer = setTimeout(() => {
                showSeekOverlay = false;
                setTimeout(() => {
                    if (!showSeekOverlay) seekAmount = 0;
                }, 300);
            }, 800);

            lastTapTime = now;
        } else {
            if (sheet.open) {
                sheet.open = false;
            } else {
                showControls = !showControls;
                if (showControls) handleActivity();
            }
            lastTapTime = now;
        }
    }

    // The middle and the bottom edge swipe the episode list up; the sides are brightness/volume.
    // While it's open, any swipe down closes it.
    let swipingSheet = false;

    function handleTouchStart(e: TouchEvent, side?: 'left' | 'right') {
        touchStartY = e.touches[0].clientY;
        swipingSheet = pageState.hasEpisodeList && (!side || sheet.open || touchStartY > window.innerHeight * 0.75);
        if (swipingSheet) sheet.touchStart(e);
    }

    function handleTouchMove(e: TouchEvent, side?: 'left' | 'right') {
        if (swipingSheet) {
            if (sheet.touchMove(e)) {
                showSettings = false;
                handleActivity();
            }
            return;
        }
        if (!side) return;
        const currentY = e.touches[0].clientY;
        const diff = touchStartY - currentY;

        if (side === 'left') {
            adjustBrightness(diff);
        } else {
            adjustVolume(diff);
        }

        touchStartY = currentY;
    }

    $effect(() => {
        const paused = pageState.isPaused;
        const scrubbing = pageState.isScrubbing;
        const settingsOpen = showSettings || sheet.open || sheet.dragging;

        if (paused || scrubbing || settingsOpen) {
            showControls = true;
            clearHideTimer();
        } else {
            scheduleHide();
        }
    });

    onMount(() => {
        invoke<number>("get_immersive_brightness")
            .then((level) => { brightness = Math.round(level * 100); })
            .catch((e) => console.error("Failed to get brightness", e));
        invoke<number>("get_immersive_volume")
            .then((level) => { volume = Math.round(level * 100); })
            .catch((e) => console.error("Failed to get volume", e));

        window.addEventListener("keydown", handleKeydown);

        if (!layoutState.isMobile) {
            window.addEventListener("mousemove", handleActivity);
            window.addEventListener("mousedown", handleActivity);
            window.addEventListener("touchstart", handleActivity);
            window.addEventListener("wheel", handleActivity);
            scheduleHide();
        }

        return () => {
            window.removeEventListener("keydown", handleKeydown);
            window.removeEventListener("mousemove", handleActivity);
            window.removeEventListener("mousedown", handleActivity);
            window.removeEventListener("touchstart", handleActivity);
            window.removeEventListener("wheel", handleActivity);
            clearHideTimer();
            if (brightnessOverlayTimer) clearTimeout(brightnessOverlayTimer);
            if (volumeOverlayTimer) clearTimeout(volumeOverlayTimer);
            if (speedFlashTimer) clearTimeout(speedFlashTimer);
        };
    });

    async function toggleFullscreen() {
        await setWindowFullscreen(!(await isWindowFullscreen()));
    }

    function formatTime(seconds: number) {
        const h = Math.floor(seconds / 3600);
        const m = Math.floor((seconds % 3600) / 60);
        const s = Math.floor(seconds % 60);
        if (h > 0) return `${h}:${m.toString().padStart(2, '0')}:${s.toString().padStart(2, '0')}`;
        return `${m}:${s.toString().padStart(2, '0')}`;
    }

</script>

<svelte:head>
    <title>{pageState.animeTitle ? `${pageState.animeTitle} - ${pageState.episodeTitle}` : i18n.t('watch.title_fallback')}</title>
</svelte:head>

<div class="relative w-full h-screen overflow-hidden font-sans select-none text-foreground {showControls ? '' : 'cursor-none'}">

    {#if pageState.manualSkipChapter}
        <div class="absolute bottom-28 right-4 md:bottom-24 md:right-8 z-50 transition-opacity duration-300 {showControls && !(layoutState.isMobile && sheet.reveal > 0) ? 'opacity-100 pointer-events-auto' : 'opacity-0 pointer-events-none'}">
            <button
                    class="bg-background/80 hover:bg-background text-foreground px-6 py-2 rounded-md border border-border font-semibold shadow-lg backdrop-blur-md transition-all"
                    onclick={(e) => {
                    e.stopPropagation();
                    pageState.executeSkip(pageState.manualSkipChapter);
                }}
            >
                {i18n.t('setup.navigation.skip')}
            </button>
        </div>
    {/if}
    <div class="absolute top-20 left-1/2 -translate-x-1/2 z-50 pointer-events-none px-4 py-2 rounded-md bg-black/70 backdrop-blur-md text-white text-lg font-semibold tabular-nums transition-opacity duration-200 {showSpeedFlash ? 'opacity-100' : 'opacity-0'}">
        {formatSpeed(pageState.speed)}
    </div>

    {#if pageState.selectedTorrent && pageState.torrentSessionId}
        <TorrentBanner
                torrent={pageState.selectedTorrent}
                sessionId={pageState.torrentSessionId}
                visible={showControls && !(layoutState.isMobile && sheet.reveal > 0)}
                onChange={() => pageState.showTorrentPicker = true}
                download={pageState.download}
                onSave={() => pageState.saveEpisode()}
        />
    {/if}

    {#if !layoutState.isMobile}
        <!-- Desktop Player UI Overlay -->
        <div class="relative w-full h-full flex flex-col justify-between pointer-events-none">
            <div class="transition-opacity duration-300 ease-out {showControls ? 'opacity-100 pointer-events-auto' : 'opacity-0 pointer-events-none'}">
                <PlayerHeader
                        cid={pageState.cid}
                        title={pageState.animeTitle}
                        episodeTitle={pageState.episodeTitle}
                        isLoadingMeta={pageState.isLoadingMeta}
                        isMobile={false}
                />
            </div>

            <LoadingError
                    isLoading={pageState.isLoadingMeta || pageState.isLoadingPlay || (pageState.isBuffering && !pageState.error)}
                    error={pageState.error}
                    onFixMatch={pageState.isNoMatchError ? () => (pageState.showMatchDialog = true) : undefined}
                    onRetry={pageState.selectedExtension ? () => pageState.retry() : undefined}
            />

            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
                    onmouseenter={() => {
        isHoveringControls = true;
        clearHideTimer();
        showControls = true;
    }}
                    onmouseleave={() => {
        isHoveringControls = false;
        scheduleHide();
    }}
                    class="transition-opacity duration-300 ease-out {showControls ? 'opacity-100 pointer-events-auto' : 'opacity-0 pointer-events-none'}"
            >
                <DesktopControls
                        {pageState}
                        {isFullscreen}
                        {showSettings}
                        onToggleSettings={toggleSettings}
                        onToggleEpisodes={pageState.hasEpisodeList ? toggleEpisodes : undefined}
                        onToggleFullscreen={toggleFullscreen}
                        {formatTime}
                />
            </div>
        </div>

        {#if sheet.open}
            <aside
                    transition:fly={{ x: "100%", duration: 300 }}
                    class="dark fixed right-0 top-0 bottom-28 z-[60] w-80 bg-gradient-to-l from-black/85 via-black/50 to-transparent pointer-events-auto"
            >
                <EpisodeList {pageState} onClose={() => (sheet.open = false)} />
            </aside>
        {/if}

    {:else}
        <!-- Mobile Layout Overlay -->
        <div class="relative w-full h-full flex flex-col justify-between pointer-events-none">

            <!-- Gesture & Click Invisible Zones -->
            <div class="absolute inset-0 z-10 flex pointer-events-auto">
                <div
                        class="w-[30%] h-full touch-none"
                        ontouchstart={(e) => handleTouchStart(e, 'left')}
                        ontouchmove={(e) => handleTouchMove(e, 'left')}
                        ontouchend={() => sheet.touchEnd()}
                        ontouchcancel={() => sheet.touchEnd()}
                        onclick={() => handleMobileTap('left')}
                        role="button"
                        tabindex="0"
                ></div>
                <div
                        class="w-[40%] h-full touch-none"
                        ontouchstart={(e) => handleTouchStart(e)}
                        ontouchmove={(e) => handleTouchMove(e)}
                        ontouchend={() => sheet.touchEnd()}
                        ontouchcancel={() => sheet.touchEnd()}
                        onclick={toggleControlsTap}
                        role="button"
                        tabindex="0"
                ></div>
                <div
                        class="w-[30%] h-full touch-none"
                        ontouchstart={(e) => handleTouchStart(e, 'right')}
                        ontouchmove={(e) => handleTouchMove(e, 'right')}
                        ontouchend={() => sheet.touchEnd()}
                        ontouchcancel={() => sheet.touchEnd()}
                        onclick={() => handleMobileTap('right')}
                        role="button"
                        tabindex="0"
                ></div>
            </div>

            <!-- Makes room for the time bar as the episode list pushes it up. -->
            <div
                    class="{sheet.dragging ? '' : 'transition-opacity duration-300 ease-out'} {showControls && !sheet.open ? 'pointer-events-auto' : 'pointer-events-none'}"
                    style:opacity={showControls ? 1 - sheet.fraction : 0}
            >
                <PlayerHeader
                        cid={pageState.cid}
                        title={pageState.animeTitle}
                        episodeTitle={pageState.episodeTitle}
                        isLoadingMeta={pageState.isLoadingMeta}
                        isMobile={true}
                        onScreenshotClick={pageState.isStreamLoaded ? () => takeScreenshot(true) : undefined}
                        onSettingsClick={toggleSettings}
                />
            </div>

            <SeekOverlay show={showSeekOverlay} side={seekSide} amount={seekAmount} />

            <LevelIndicator show={showBrightnessOverlay} value={brightness} type="brightness" side="left" />
            <LevelIndicator show={showVolumeOverlay} value={volume} type="volume" side="right" />

            <LoadingError
                    large
                    isLoading={!sheet.open && (pageState.isLoadingMeta || pageState.isLoadingPlay || (pageState.isBuffering && !pageState.error))}
                    error={pageState.error}
                    onFixMatch={pageState.isNoMatchError ? () => (pageState.showMatchDialog = true) : undefined}
                    onRetry={pageState.selectedExtension ? () => pageState.retry() : undefined}
            />

            <MobileControls
                    {pageState}
                    {showControls}
                    {sheet}
                    {formatTime}
            />
        </div>

        <!-- Mobile Drawer Settings -->
        <Drawer.Root bind:open={showSettings}>
            <Drawer.Content
                    class="bg-popover border-border text-popover-foreground z-[100] mx-auto w-full {layoutState.isCompact ? 'max-w-md' : 'max-w-2xl'}"
            >
                <div class="px-4 pb-8 overflow-y-auto {layoutState.isCompact ? 'max-h-[60vh]' : 'max-h-[80vh]'}" data-vaul-no-drag>
                    <!-- Tablets and phones in landscape: the same menu, scaled up to match the bigger screen. -->
                    <div style:zoom={layoutState.isCompact ? undefined : 1.25}>
                        <SettingsMenu {pageState} isMobile={true} onClose={() => (showSettings = false)} />
                    </div>
                </div>
            </Drawer.Content>
        </Drawer.Root>
    {/if}

</div>
<TorrentPickerDialog bind:open={pageState.showTorrentPicker} {pageState} />
{#if pageState.animeData}
    <ExtensionManager
            bind:open={pageState.showMatchDialog}
            cid={pageState.cid}
            metadata={primaryMetadata(pageState.animeData, appConfig.data?.content?.preferredMetadataProvider)}
            isNsfw={pageState.animeData.content?.nsfw ?? false}
            extensions={pageState.animeData.extensionSources ?? []}
            contentType="anime"
            focusExtension={pageState.selectedExtension}
            onSuccess={() => pageState.onMatched()}
    />
{/if}