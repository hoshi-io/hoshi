<script lang="ts">
    import { afterNavigate, beforeNavigate } from '$app/navigation';
    import { page } from '$app/state';
    import { slide, fade, type SlideParams } from '@/utils/transitions';
    import HouseIcon from 'phosphor-svelte/lib/HouseIcon';
    import MagnifyingGlassIcon from 'phosphor-svelte/lib/MagnifyingGlassIcon';
    import BookmarksSimpleIcon from 'phosphor-svelte/lib/BookmarksSimpleIcon';
    import CalendarBlankIcon from 'phosphor-svelte/lib/CalendarBlankIcon';
    import GearSixIcon from 'phosphor-svelte/lib/GearSixIcon';

    import { handleDiscordActivity } from '@/app/app';
    import { restoreScroll, saveScroll, trackNavigation } from '@/app/navTrail';
    import { auth } from '@/stores/auth.svelte.js';
    import { i18n } from '@/stores/i18n.svelte.js';
    import { layoutState } from '@/stores/layout.svelte';

    import DesktopTitlebar from '@/components/layout/DesktopTitlebar.svelte';
    import DesktopSidebar from '@/components/layout/DesktopSidebar.svelte';
    import MobileTop from '@/components/layout/MobileTop.svelte';
    import MobileBottom from '@/components/layout/MobileBottom.svelte';

    let { children } = $props();

    let innerWidth = $state(0);
    let isMobile = $derived(innerWidth < 1024 || layoutState.isTouchDevice);

    $effect(() => {
        layoutState.isMobile = isMobile;
    });

    const mainRoutes = $derived([
        { name: i18n.t('layout.home'), path: '/', icon: HouseIcon },
        { name: i18n.t('layout.search'), path: '/search', icon: MagnifyingGlassIcon },
        { name: i18n.t('layout.list'), path: '/list', icon: BookmarksSimpleIcon },
        { name: i18n.t('layout.schedule'), path: '/schedule', icon: CalendarBlankIcon }
    ]);

    const profileRoutes = $derived([
        { name: i18n.t('layout.settings'), path: '/settings', icon: GearSixIcon }
    ]);

    const mobileRoutes = $derived([...mainRoutes, ...profileRoutes]);

    const pathname = $derived(page.url.pathname);

    const isViewer = $derived(
        pathname.startsWith('/watch/') ||
        pathname.startsWith('/read/') ||
        pathname.startsWith('/read-novel/') ||
        pathname.startsWith('/setup')
    );

    // The bottom bar belongs to the tabs. Anything opened from them has a back button instead:
    // a title, or a settings section on phones (wider screens show it beside the menu).
    const isBottomAway = $derived(
        pathname.startsWith('/c/') ||
        (innerWidth < 768 && pathname.startsWith('/settings') && page.url.searchParams.has('tab'))
    );

    const showNav = $derived(auth.user !== null && !isViewer);

    /** Scrolling less than this isn't a direction yet, just a resting finger. */
    const SCROLL_THRESHOLD = 10;
    /** From here on the top bar has a background, as content passes under it. */
    const SCROLLED_AT = 16;
    let lastScrollY = 0;
    let stopRestoring: (() => void) | null = null;
    let isNavHidden = $state(false);
    let isScrolled = $state(false);
    let mainElement: HTMLElement | null = $state(null);
    let mobileTopHeight = $state(0);

    beforeNavigate((nav) => saveScroll(nav, mainElement));

    afterNavigate((nav) => {
        const top = trackNavigation(nav);
        stopRestoring?.();
        isNavHidden = false;
        isScrolled = top > SCROLLED_AT;
        lastScrollY = 0;
        if (!mainElement) return;
        if (top > 0) stopRestoring = restoreScroll(mainElement, top, () => (stopRestoring = null));
        else mainElement.scrollTo(0, 0);
    });

    function handleScroll(e: Event) {
        if (!showNav || !isMobile) {
            if (isNavHidden) isNavHidden = false;
            return;
        }

        const currentScroll = (e.target as HTMLElement).scrollTop;
        if (currentScroll < 0) return;
        isScrolled = currentScroll > SCROLLED_AT;

        if (!stopRestoring) {
            if (currentScroll <= 50) isNavHidden = false;
            else if (Math.abs(currentScroll - lastScrollY) < SCROLL_THRESHOLD) return;
            else isNavHidden = currentScroll > lastScrollY;
        }

        lastScrollY = currentScroll;
    }

    function getPageLabel(path: string) {
        if (path.startsWith('/search')) return i18n.t('layout.search');
        if (path.startsWith('/list')) return i18n.t('layout.list');
        if (path.startsWith('/schedule')) return i18n.t('layout.schedule');
        if (path.startsWith('/settings')) return i18n.t('layout.settings');
        if (path.startsWith('/setup')) return i18n.t('discord.page_setup');
        if (path.startsWith('/c')) return i18n.t('discord.page_details');
        return i18n.t('layout.home');
    }

    $effect(() => {
        if (!auth.initialized || !auth.user) return;
        handleDiscordActivity(!isViewer, getPageLabel(pathname));
    });

    function sidebarSlide(node: HTMLElement, params: SlideParams) {
        return getComputedStyle(node).display === 'none' ? { duration: 0 } : slide(node, params);
    }
</script>

<svelte:window bind:innerWidth />

<div
        class="h-dvh w-full {isViewer ? 'bg-transparent' : 'bg-background'} text-foreground flex flex-col overflow-hidden relative"
        style="--mobile-top-h: {mobileTopHeight || 96}px"
>
    <DesktopTitlebar />

    <div class="flex flex-1 overflow-hidden relative">
        {#if showNav}
            <div transition:sidebarSlide={{ axis: 'x', duration: 300 }} class="absolute top-0 left-0 h-full z-50 hidden lg:block">
                <DesktopSidebar {mainRoutes} {profileRoutes} bind:showSwitchProfileModal={layoutState.switchProfileOpen} />
            </div>
        {/if}

        <div class="flex-1 flex flex-col relative overflow-hidden {isViewer ? 'bg-transparent' : 'bg-background'}">
            {#if showNav}
                <div
                        bind:clientHeight={mobileTopHeight}
                        class="w-full z-50 lg:hidden absolute top-0 left-0 pointer-events-none"
                >
                    <MobileTop bind:showSwitchProfileModal={layoutState.switchProfileOpen} scrolled={isScrolled} />
                </div>
            {/if}

            <main
                    bind:this={mainElement}
                    class="flex-1 relative w-full h-full {isViewer ? 'overflow-hidden' : 'overflow-y-auto overflow-x-hidden touch-pan-y'}
                    {showNav ? 'pt-24 pb-20 lg:pt-0 lg:pb-0' : ''}"
                    onscroll={handleScroll}
            >
                {#key pathname}
                    <div class="h-full" in:fade={{ duration: 120 }}>
                        {@render children()}
                    </div>
                {/key}
            </main>

            {#if showNav}
                <div class="w-full z-50 lg:hidden absolute bottom-0 left-0">
                    <MobileBottom routes={mobileRoutes} isScrolled={isNavHidden} isAway={isBottomAway} />
                </div>
            {/if}
        </div>
    </div>
</div>

<style>
    :global(html, body) {
        overflow: hidden;
        height: 100%;
        width: 100%;
    }

    @media (hover: none) and (pointer: coarse) {
        :global(html, body) {
            touch-action: pan-x pan-y;
        }
        :global(main::-webkit-scrollbar) {
            display: none;
        }
        :global(main) {
            -ms-overflow-style: none;
            scrollbar-width: none;
        }
    }
</style>