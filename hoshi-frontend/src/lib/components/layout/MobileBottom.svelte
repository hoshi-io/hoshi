<script lang="ts">
    import { navigating, page } from '$app/state';

    let { routes, isScrolled = false, isAway = false }: {
        routes: Array<{ name: string, path: string, icon: any, key?: string }>,
        isScrolled?: boolean,
        /** slides the bar out of the screen */
        isAway?: boolean
    } = $props();

    let pressed = $state<number | null>(null);
    let releaseTimer: ReturnType<typeof setTimeout> | undefined;

    function indexOf(pathname: string) {
        return routes.findIndex(r => r.path === '/' ? pathname === '/' : pathname.startsWith(r.path));
    }

    // Follows the finger, not the finished navigation: mounting the new page blocks the first frames.
    const activeIndex = $derived(pressed ?? indexOf(navigating.to?.url.pathname ?? page.url.pathname));

    // Keeps the tab lit between lifting the finger and the click starting the navigation.
    function release() {
        clearTimeout(releaseTimer);
        releaseTimer = setTimeout(() => (pressed = null), 300);
    }

    function press(index: number) {
        clearTimeout(releaseTimer);
        pressed = index;
    }

    function cancel() {
        clearTimeout(releaseTimer);
        pressed = null;
    }

    $effect(() => () => clearTimeout(releaseTimer));
</script>

<nav
        inert={isAway}
        class="lg:hidden fixed bottom-0 z-50 w-full pb-safe pointer-events-none flex justify-center
        transition-[translate,visibility] duration-200 ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none {isAway ? 'translate-y-full invisible' : ''}"
>
    <div class="mb-3 relative overflow-hidden pointer-events-auto bg-background/85 backdrop-blur-xl border border-border/40 shadow-[0_8px_32px_rgba(0,0,0,0.2)] rounded-full
        transform-gpu will-change-[width,height]
        transition-[width,height] duration-300 ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none
        {isScrolled ? 'w-[85%] h-12' : 'w-[calc(100%-2rem)] h-[60px]'}"
    >
        <div class="relative flex items-center justify-around h-full">

            <div class="absolute inset-y-0 left-0 flex items-center justify-center z-0 will-change-transform
                        transition-[transform,opacity] duration-180 ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none {activeIndex === -1 ? 'opacity-0' : ''}"
                 style="width: {100 / routes.length}%; transform: translateX({Math.max(0, activeIndex) * 100}%);">
                <div class="w-[calc(100%-10px)] h-[calc(100%-10px)] bg-primary/15 rounded-full"></div>
            </div>

            {#each routes as route, i}
                {@const Icon = route.icon}
                {@const active = i === activeIndex}

                <a href={route.path}
                   onpointerdown={() => press(i)}
                   onpointerup={release}
                   onpointercancel={cancel}
                   class="relative z-10 flex items-center justify-center flex-1 h-full select-none touch-manipulation transition-colors duration-150
                   {active ? 'text-primary' : 'text-muted-foreground/50 active:text-muted-foreground'}"
                >
                    <div class="flex items-center justify-center will-change-transform
                        transition-transform duration-200 ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none
                        {active ? 'scale-110' : 'scale-100'}
                        {isScrolled ? 'translate-y-0' : '-translate-y-2'}"
                    >
                        <Icon class="size-[22px]" weight={active ? 'fill' : 'regular'} />
                    </div>

                    <span class="absolute bottom-[8px] inset-x-0 text-center leading-3 text-[9px] tracking-normal pointer-events-none long-press-none
                        transition-[opacity,transform] duration-200 ease-out motion-reduce:transition-none
                        {isScrolled ? 'opacity-0 translate-y-1' : (active ? 'opacity-100 font-extrabold' : 'opacity-60 font-medium text-muted-foreground/70')}
                        {active ? 'font-extrabold' : 'font-medium'}"
                    >
                        {route.name}
                    </span>
                </a>
            {/each}
        </div>
    </div>
</nav>

<style>
    .pb-safe {
        padding-bottom: env(safe-area-inset-bottom, 0px);
    }
</style>