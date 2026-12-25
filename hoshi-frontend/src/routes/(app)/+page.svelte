<script lang="ts">
    import { Skeleton } from '@/components/ui/skeleton';
    import HomeHero from '@/components/hero/HomeHero.svelte';
    import HomeSectionView from '@/components/home/HomeSectionView.svelte';
    import { tabIcon } from '@/components/home/icons';
    import { onMount, tick } from 'svelte';
    import { fade, slide } from 'svelte/transition';
    import { crossfade } from '@/utils/crossfade';
    import { cubicOut } from 'svelte/easing';
    import type { Action } from 'svelte/action';
    import { layoutState } from '@/stores/layout.svelte.js';
    import { i18n } from '@/stores/i18n.svelte.js';
    import { auth } from '@/stores/auth.svelte.js';
    import { homeState, labelText, sectionVisible } from '@/app/home.svelte.js';
    import { homeEditor } from '@/app/homeEditor.svelte.js';
    import HomeEditView from '@/components/home/editor/HomeEditView.svelte';
    import Pencil from 'phosphor-svelte/lib/PencilSimpleIcon';
    import { beforeNavigate } from '$app/navigation';

    const prefersReducedMotion =
        typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;

    const [send, receive] = crossfade({
        duration: prefersReducedMotion ? 0 : 300,
        easing: cubicOut,
        fallback: (node) => fade(node, { duration: 300 })
    });

    // Coming back to a loaded home shows it at once; only the first load and tab switches animate.
    let skipReveal = homeState.hasData;
    onMount(() => { skipReveal = false; });

    const reveal: Action<HTMLElement, { delay?: number } | undefined> = (node, params) => {
        if (prefersReducedMotion || skipReveal) return;

        const delay = params?.delay ?? 0;
        node.style.opacity = '0';
        node.style.transform = 'translateY(10px)';
        node.style.transition = `opacity 300ms cubic-bezier(.22,1,.36,1) ${delay}ms, transform 300ms cubic-bezier(.22,1,.36,1) ${delay}ms`;
        void node.offsetHeight; // commit the start state so the transition actually runs

        const io = new IntersectionObserver(([entry]) => {
            if (!entry.isIntersecting) return;
            node.style.opacity = '1';
            node.style.transform = 'none';
            io.disconnect();
        }, { rootMargin: '0px 0px -8% 0px' });
        io.observe(node);

        return { destroy: () => io.disconnect() };
    };

    const isSkeletonVisible = $derived(
        (auth.loading || !auth.initialized || homeState.loading) && !homeState.hasData
    );

    const activeTab = $derived(homeState.activeTab);
    const visibleSections = $derived(activeTab?.sections.filter(sectionVisible) ?? []);
    const heroSection = $derived(homeState.heroSection(activeTab));
    const heroFeed = $derived(
        heroSection?.source.kind === 'search' ? homeState.feed(heroSection.source.query) : null
    );

    // The slot stays while the hero loads, so items arriving don't cause a second jump.
    const hasHero = $derived(!!heroFeed && !heroFeed.error && (heroFeed.items.length > 0 || !heroFeed.loaded));
    const heroItems = $derived(heroFeed?.items.slice(0, 5) ?? []);

    $effect(() => {
        heroFeed?.load();
    });

    $effect(() => {
        // The tabs take the title's place in the mobile top bar.
        layoutState.title = homeEditor.editing ? i18n.t("home.title") : "";
        layoutState.showBack = false;
        layoutState.backUrl = null;
        layoutState.headerAction = mobileHeaderAction;

        return () => { layoutState.headerAction = undefined; };
    });

    // Leaving home drops an unsaved draft. Not tied to this component's lifetime:
    // the layout can remount the page while navigating to it, which must not end editing.
    beforeNavigate(({ to }) => {
        if (homeEditor.editing && to?.url.pathname !== '/') homeEditor.cancel();
    });

    $effect(() => {
        if (auth.loading || !auth.initialized || !auth.user) return;

        if (homeState.hasData) {
            homeState.refreshContinueWatching();
        } else {
            homeState.load();
        }
    });
</script>

<svelte:head>
    <title>{i18n.t("home.title")}</title>
</svelte:head>

{#snippet editButton(extra: string)}
    <button
            type="button"
            onclick={() => homeEditor.start()}
            title={i18n.t('home.edit.customize')}
            aria-label={i18n.t('home.edit.customize')}
            class="flex shrink-0 items-center justify-center text-muted-foreground transition-colors hover:bg-muted hover:text-foreground {extra}"
    >
        <Pencil class="size-4" />
    </button>
{/snippet}

{#snippet mobileHeaderAction()}
    {#if !homeEditor.editing}
    <div class="flex w-full min-w-0 items-center gap-1" in:fade={{duration: 150}}>
        <div class="flex h-9 min-w-0 flex-1 items-center gap-0.5 overflow-x-auto rounded-sm [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
            {#each homeState.visibleTabs as tab (tab.id)}
                {@const Icon = tabIcon(tab.icon)}
                {@const label = labelText(tab.title)}
                {@const active = activeTab?.id === tab.id}
                <button
                        class="relative flex h-full shrink-0 items-center justify-center gap-1.5 rounded-sm px-3 text-sm font-semibold transition-colors duration-200 {active ? 'text-primary' : 'text-foreground/80 group-data-[scrolled=true]/top:text-muted-foreground hover:text-foreground'}"
                        onclick={(e) => {
                            homeState.activeTabId = tab.id;
                            const button = e.currentTarget;
                            tick().then(() => button.scrollIntoView({ inline: 'nearest', block: 'nearest' }));
                        }}
                        aria-label={label}
                        aria-pressed={active}
                >
                    {#if active}
                        <span
                                class="absolute inset-0 rounded-sm bg-primary/15"
                                in:receive={{ key: 'mode-pill' }}
                                out:send={{ key: 'mode-pill' }}
                        ></span>
                    {/if}
                    <Icon class="relative size-4.5 shrink-0" weight={active ? 'fill' : 'regular'} />
                    <span class="relative max-w-28 truncate {active ? '' : 'hidden sm:inline'}">{label}</span>
                </button>
            {/each}
        </div>
        {@render editButton('size-10 rounded-sm max-lg:text-foreground group-data-[scrolled=true]/top:text-muted-foreground')}
    </div>
    {/if}
{/snippet}

{#if activeTab && !homeEditor.editing && !isSkeletonVisible}
    <!-- Desktop home tabs: fixed top-right like the mobile header, so they stay reachable while scrolling.
         Shown wherever the desktop shell is (lg), touch included: tablets have no mobile header there. -->
    <div class="fixed top-12 right-6 xl:right-10 z-40 hidden lg:flex items-center gap-2" in:fade={{ duration: 200 }}>
        <div class="flex items-center gap-1 rounded-lg border border-border/40 bg-background/70 p-1 shadow-md backdrop-blur-md">
            {#each homeState.visibleTabs as tab (tab.id)}
                {@const Icon = tabIcon(tab.icon)}
                {@const active = activeTab.id === tab.id}
                <button
                        class="relative flex h-9 shrink-0 items-center gap-2 rounded-md px-4 text-sm font-semibold transition-colors duration-200
                               focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/40
                               {active ? 'text-foreground' : 'text-muted-foreground hover:text-foreground'}"
                        onclick={() => homeState.activeTabId = tab.id}
                        aria-pressed={active}
                >
                    {#if active}
                        <span
                                class="absolute inset-0 rounded-md bg-background shadow-sm ring-1 ring-border/60"
                                in:receive={{ key: 'tab-underline' }}
                                out:send={{ key: 'tab-underline' }}
                        ></span>
                    {/if}
                    <Icon class="relative size-4 shrink-0" />
                    <span class="relative">{labelText(tab.title)}</span>
                </button>
            {/each}
        </div>
        <div class="rounded-lg border border-border/40 bg-background/70 shadow-md backdrop-blur-md">
            {@render editButton('size-11 rounded-md')}
        </div>
    </div>
{/if}

<div class="bg-background overflow-x-hidden relative -mt-24 lg:mt-0 pb-11">

    {#if isSkeletonVisible}
        <div class="w-full" in:fade={{ duration: 300 }}>
            <div class="w-full h-[75vh] md:h-[90vh] min-h-[550px] bg-card/30 flex items-end px-6 md:px-16 lg:pl-32 pb-16 md:pb-24">
                <div class="space-y-6 max-w-3xl w-full">
                    <Skeleton class="h-16 md:h-24 w-3/4 rounded-sm" />
                    <Skeleton class="h-6 md:h-8 w-1/2 rounded-sm" />
                </div>
            </div>

            <div class="w-full px-4 md:px-12 lg:pl-32 pt-4 md:pt-6 -mt-8 md:-mt-16 relative z-20 space-y-8 md:space-y-10">
                {#each Array(2) as _}
                    <div class="space-y-3 md:space-y-4">
                        <Skeleton class="h-6 md:h-7 w-40 rounded-sm" />
                        <div class="flex gap-3 md:gap-5 overflow-hidden">
                            {#each Array(7) as __}
                                <Skeleton class="shrink-0 aspect-[2/3] basis-[42%] sm:basis-1/3 md:basis-1/4 lg:basis-1/5 xl:basis-1/6 rounded-sm" />
                            {/each}
                        </div>
                    </div>
                {/each}
            </div>
        </div>
    {:else if homeEditor.editing}
        <div class="mx-auto w-full max-w-[2000px] px-4 pt-28 pb-safe md:px-8 lg:pl-32 lg:pr-12 lg:pt-6">
            <HomeEditView />
        </div>
    {:else if activeTab}
        <div in:fade={{ duration: 500 }}>
            {#if hasHero}
                <div class="w-full relative overflow-hidden" transition:slide={{ duration: prefersReducedMotion ? 0 : 450, easing: cubicOut }}>
                    {#key heroSection?.id}
                        <div in:fade={{ duration: 400 }}>
                            {#if heroItems.length > 0}
                                <HomeHero items={heroItems}/>
                            {:else}
                                <div class="w-full h-[75vh] md:h-[90vh] min-h-[550px] bg-card/30"></div>
                            {/if}
                        </div>
                    {/key}
                </div>
            {:else}
                <div class="h-24 lg:h-20" transition:slide={{ duration: prefersReducedMotion ? 0 : 450, easing: cubicOut }}></div>
            {/if}

            <div class="w-full px-4 md:px-12 lg:pl-32 pt-4 md:pt-6 relative z-20 space-y-4 md:space-y-6 pb-safe transition-[margin] duration-500 {hasHero ? '-mt-8 md:-mt-16' : ''}">
                {#key activeTab.id}
                    <div class="space-y-2 md:space-y-4">
                        {#each visibleSections as section, i (section.id)}
                            <div use:reveal={{ delay: Math.min(i, 2) * 40 }}>
                                <HomeSectionView {section} />
                            </div>
                        {/each}
                    </div>
                {/key}
            </div>
        </div>
    {/if}
</div>
