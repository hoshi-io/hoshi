<script lang="ts">
    import { auth } from '@/stores/auth.svelte.js';
    import ChevronLeft from 'phosphor-svelte/lib/CaretLeftIcon';
    import { goto } from '$app/navigation';
    import { page } from '$app/state';
    import { goBack } from '@/app/navTrail';
    import { layoutState } from '@/stores/layout.svelte.js';
    import * as Avatar from '@/components/ui/avatar';
    import { Button } from '@/components/ui/button';
    import HistoryMenu from '@/components/history/HistoryMenu.svelte';
    import DownloadsMenu from '@/components/downloads/DownloadsMenu.svelte';

    // Before Android 9 the status bar is outside the page (see AppTheme.kt), so it needs no room here.
    const barOutside = Number(navigator.userAgent.match(/Android (\d+)/)?.[1] ?? 9) < 9;

    let { showSwitchProfileModal = $bindable(false), scrolled = false }: {
        showSwitchProfileModal?: boolean,
        /** Away from the top of the page: the title shrinks and the bar gets a background. */
        scrolled?: boolean
    } = $props();

    // Details pages show the title in their banner, so here it only appears once that scrolls away.
    const titleHidden = $derived(!scrolled && page.url.pathname.startsWith('/c/'));

    function handleBack() {
        if (page.url.pathname.startsWith('/c/')) {
            goBack();
        } else if (layoutState.backUrl) {
            goto(layoutState.backUrl);
        } else {
            window.history.back();
        }
    }
</script>

<!-- Header actions can follow the bar's state with group-data-[scrolled=true]/top.
     Its own height never changes, as the page's padding follows it: when scrolled, the background and the row slide up instead. -->
<header
        data-scrolled={scrolled}
        class="group/top lg:hidden pointer-events-none relative px-4 pb-2 {barOutside ? 'pt-2' : 'pt-safe'}"
>
    <!-- The page's own color, status bar included and with no edge, so it blends in and only the bottom bar floats. -->
    <div
            aria-hidden="true"
            class="absolute inset-0 bg-background/90 backdrop-blur-xl transition-[opacity,translate] duration-300 ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none {scrolled ? 'pointer-events-auto -translate-y-4' : 'opacity-0'}"
    ></div>

    <div class="relative flex h-13 items-center gap-1 transition-transform duration-300 ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none {scrolled ? '-translate-y-2' : ''}">
        {#if layoutState.showBack}
            <Button variant="ghost" size="icon" class="pointer-events-auto relative size-9 shrink-0 rounded-sm -ml-2" onclick={handleBack}>
                <ChevronLeft class="size-5" />
            </Button>
        {/if}

        {#if layoutState.title}
            <span
                    class="relative min-w-0 flex-1 truncate font-bold tracking-tight text-foreground
                           transition-[font-size,opacity] duration-300 ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none
                           {scrolled ? 'text-lg' : 'text-2xl'} {titleHidden ? 'opacity-0' : ''}"
            >
                {layoutState.title}
            </span>
        {/if}

        <!-- A page without a title gives the whole bar to its own content (home tabs, search box). -->
        <div class="pointer-events-auto relative flex items-center justify-end {layoutState.title ? 'shrink-0' : 'min-w-0 flex-1'}">
            {#if layoutState.headerAction}
                {@render layoutState.headerAction()}
            {/if}
        </div>

        <div class="pointer-events-auto relative flex shrink-0 items-center">
            <DownloadsMenu />
            <HistoryMenu />

            {#if auth.user}
                <button onclick={() => showSwitchProfileModal = true} class="ml-1 shrink-0">
                    <Avatar.Root class="size-8 border border-border hover:border-foreground/40 transition-colors active:scale-95">
                        <Avatar.Image src={auth.user.avatar} alt={auth.user.username} class="object-cover" />
                        <Avatar.Fallback class="bg-muted text-xs font-medium text-muted-foreground">
                            {auth.user.username[0].toUpperCase()}
                        </Avatar.Fallback>
                    </Avatar.Root>
                </button>
            {/if}
        </div>
    </div>
</header>

<style>
    .pt-safe {
        padding-top: calc(max(env(safe-area-inset-top, 0px), 1.5rem) + 0.5rem);
    }
</style>