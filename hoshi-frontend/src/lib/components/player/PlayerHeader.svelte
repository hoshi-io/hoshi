<script lang="ts">
    import ArrowLeft from 'phosphor-svelte/lib/ArrowLeftIcon';
    import Settings from 'phosphor-svelte/lib/GearSixIcon';
    import Camera from 'phosphor-svelte/lib/CameraIcon';
    import { goto } from "$app/navigation";
    import { page } from "$app/state";
    import { isSavedOnly, savedDetailsHref } from "@/utils/savedChapters";
    import { i18n } from "@/stores/i18n.svelte.js";

    let {
        cid,
        title,
        episodeTitle,
        isLoadingMeta,
        isMobile = false,
        onSettingsClick,
        onScreenshotClick
    }: {
        cid: string;
        title: string;
        episodeTitle?: string | null;
        isLoadingMeta: boolean;
        isMobile?: boolean;
        onSettingsClick?: () => void;
        onScreenshotClick?: () => void;
    } = $props();
</script>

<div class="relative z-20 {isMobile ? 'py-3 pl-[max(1.25rem,env(safe-area-inset-left))] pr-[max(1.25rem,env(safe-area-inset-right))] items-center' : 'p-6 items-start'} flex justify-between gap-4">
    <div class="flex min-w-0 gap-3 {isMobile ? 'items-center' : 'items-start'}">
        <button
                onclick={() => goto(isSavedOnly(page.url) ? savedDetailsHref(cid) : `/c/${cid}`)}
                class="p-2 {isMobile ? 'rounded-full' : 'mt-0.5 rounded-lg'} bg-black/40 hover:bg-black/60 transition text-white shrink-0"
                aria-label={i18n.t('watch.back_to_details')}
        >
            <ArrowLeft class={isMobile ? "w-7 h-7" : "w-5 h-5"} />
        </button>
        <div class="space-y-0.5 {isMobile ? '' : 'max-w-2xl'}">
            <h1 class="{isMobile ? 'text-lg' : 'text-xl'} font-bold tracking-tight text-white drop-shadow-sm leading-tight {isMobile ? 'line-clamp-1' : ''}">
                {title || (isLoadingMeta ? i18n.t('watch.loading_metadata') : '')}
            </h1>
            {#if episodeTitle}
                <p class="text-sm font-medium text-white/80 {isMobile ? 'line-clamp-1' : ''}">
                    {episodeTitle}
                </p>
            {/if}
        </div>
    </div>

    {#if isMobile}
        <div class="flex items-center gap-3 shrink-0">
            {#if onScreenshotClick}
                <button
                        onclick={onScreenshotClick}
                        class="p-2 rounded-full hover:bg-white/10 transition text-white shrink-0"
                        aria-label={i18n.t('watch.player.screenshot')}
                >
                    <Camera class="w-7 h-7" />
                </button>
            {/if}
            <button
                    onclick={onSettingsClick}
                    class="p-2 rounded-full hover:bg-white/10 transition text-white shrink-0"
                    aria-label={i18n.t('watch.player.settings')}
            >
                <Settings class="w-7 h-7" />
            </button>
        </div>
    {/if}
</div>