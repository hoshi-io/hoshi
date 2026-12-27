<script lang="ts">
    import Play from 'phosphor-svelte/lib/PlayIcon';
    import Pause from 'phosphor-svelte/lib/PauseIcon';
    import SkipBack from 'phosphor-svelte/lib/SkipBackIcon';
    import SkipForward from 'phosphor-svelte/lib/SkipForwardIcon';
    import CaretUp from 'phosphor-svelte/lib/CaretUpIcon';
    import EpisodeList from "@/components/player/EpisodeList.svelte";
    import SeekBar from "@/components/player/SeekBar.svelte";
    import type { EpisodeSheet } from "@/components/player/episodeSheet.svelte.js";
    import { formatSpeed } from "@/app/watch.svelte.js";
    import { i18n } from "@/stores/i18n.svelte.js";

    let {
        pageState,
        showControls,
        sheet,
        formatTime
    }: {
        pageState: any;
        showControls: boolean;
        sheet: EpisodeSheet;
        formatTime: (seconds: number) => string;
    } = $props();

    const ptr = $derived(showControls ? "pointer-events-auto" : "pointer-events-none");

    const isLoading = $derived(pageState.isLoadingMeta || pageState.isLoadingPlay);
    // The spinner takes the place of play/pause.
    const isBuffering = $derived(pageState.isBuffering && !pageState.error);
    const showMiddle = $derived(showControls && !isLoading);
    const middlePtr = $derived(showMiddle && sheet.reveal === 0 ? "pointer-events-auto" : "pointer-events-none");
    const slide = $derived(sheet.dragging ? "" : "transition-[transform,opacity] duration-300 ease-out");

    function onTouchMove(e: TouchEvent) {
        if (!pageState.isScrubbing) sheet.touchMove(e);
    }
</script>

<!-- Darkens the video as the episode list comes up. -->
<div
        class="absolute inset-0 z-20 bg-gradient-to-t from-black via-black/70 to-black/20 pointer-events-none {slide}"
        style:opacity={sheet.fraction}
></div>

<!-- Centered on the whole screen, not on what the header and bottom bar leave free. -->
<div
        class="absolute inset-0 z-20 flex items-center justify-center gap-10 pointer-events-none {slide}"
        style:opacity={showMiddle ? 1 - sheet.fraction : 0}
        style:transform="translateY({-sheet.reveal / 2}px)"
>
    <button
            onclick={() => pageState.goToEpisode(pageState.epNumber - 1)}
            disabled={!pageState.hasPrev}
            class="p-3 rounded-full text-white {middlePtr} disabled:opacity-30 disabled:pointer-events-none transition-transform active:scale-95"
    >
        <SkipBack class="w-8 h-8 fill-current" weight="fill" />
    </button>

    <button
            onclick={() => pageState.togglePlay()}
            class="p-5 rounded-full text-white {middlePtr} {isBuffering ? 'invisible' : ''} transition-transform active:scale-95"
    >
        {#if pageState.isPaused}
            <Play class="w-12 h-12 fill-current" weight="fill" />
        {:else}
            <Pause class="w-12 h-12 fill-current" weight="fill" />
        {/if}
    </button>

    <button
            onclick={() => pageState.goToEpisode(pageState.epNumber + 1)}
            disabled={!pageState.hasNext}
            class="p-3 rounded-full text-white {middlePtr} disabled:opacity-30 disabled:pointer-events-none transition-transform active:scale-95"
    >
        <SkipForward class="w-8 h-8 fill-current" weight="fill" />
    </button>
</div>

<!-- Bottom bar, with the episode list hanging below the screen until it's swiped up. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
        class="absolute inset-x-0 bottom-0 z-20 touch-none {slide} {ptr}"
        style:transform={showControls ? `translateY(${-sheet.reveal}px)` : "translateY(100%)"}
        ontouchstart={(e) => { if (pageState.hasEpisodeList) sheet.touchStart(e); }}
        ontouchmove={onTouchMove}
        ontouchend={() => sheet.touchEnd()}
        ontouchcancel={() => sheet.touchEnd()}
>
    <div class="px-8 pt-6 flex flex-col {pageState.hasEpisodeList ? 'pb-[max(0.5rem,env(safe-area-inset-bottom))]' : 'pb-[max(2.5rem,env(safe-area-inset-bottom))]'}">
        <div class="flex items-center text-xs font-medium tabular-nums tracking-wide mb-2 ml-1 text-white">
            <span class="text-white">{formatTime(pageState.currentTime)}</span>
            <span class="mx-1.5 text-white/40 font-normal">/</span>
            <span class="text-white/70">{formatTime(pageState.currentDuration)}</span>
            {#if pageState.speed !== 1}
                <span class="ml-2 px-1.5 py-0.5 rounded bg-white/15 text-white text-[11px] font-semibold">{formatSpeed(pageState.speed)}</span>
            {/if}
        </div>
        <SeekBar {pageState} buffered={pageState.bufferedFraction} />
        {#if pageState.hasEpisodeList}
            <button
                    onclick={() => sheet.toggle()}
                    aria-expanded={sheet.open}
                    class="flex h-8 items-center gap-1.5 self-center px-4 text-xs font-medium text-white/80"
            >
                <CaretUp class="size-3.5 transition-transform duration-300 {sheet.open ? 'rotate-180' : ''}" weight="bold" />
                {i18n.t('content.episodes_title')}
            </button>
        {/if}
    </div>

    {#if sheet.used && pageState.hasEpisodeList}
        <div bind:clientHeight={sheet.height} class="dark absolute inset-x-0 top-full text-foreground">
            <EpisodeList {pageState} onClose={() => (sheet.open = false)} />
        </div>
    {/if}
</div>
