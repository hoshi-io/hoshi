<script lang="ts">
    import type { Snippet } from "svelte";
    import { Tabs } from "bits-ui";
    import { motionOff, scrollBehavior } from "@/utils/transitions";

    type Tab = {
        id: string,
        label: string,
        /** Small number after the name. "primary" makes it stand out. */
        badge?: { count: number, primary?: boolean, title?: string }
    };

    let {
        value = $bindable(),
        tabs,
        onValueChange,
        actions,
        class: className = "",
        children
    }: {
        value: string,
        tabs: Tab[],
        onValueChange?: (value: string) => void,
        /** Controls of the open tab, at the other end of the row (below it when there's no room). */
        actions?: Snippet,
        class?: string,
        /** One Tabs.Content per tab. */
        children: Snippet
    } = $props();

    let list = $state<HTMLElement | null>(null);
    let pill = $state<{ x: number, w: number } | null>(null);
    let pillMoves = $state(false);

    const activeTab = () => list?.querySelector<HTMLElement>(`[data-tab-id="${value}"]`);

    function placePill() {
        const el = activeTab();
        pill = el ? { x: el.offsetLeft, w: el.offsetWidth } : null;
    }

    $effect(() => {
        const el = activeTab();
        if (!list || !el) return;
        placePill();
        // Only matters on phones, where the names may not fit.
        list.scrollTo({ left: el.offsetLeft - (list.clientWidth - el.offsetWidth) / 2, behavior: scrollBehavior() });
        // Appears on the first tab without sliding in from the left.
        requestAnimationFrame(() => (pillMoves = true));
    });

    // The names change size with the language, the font and the badges.
    $effect(() => {
        tabs;
        if (!list) return;
        const observer = new ResizeObserver(placePill);
        for (const el of list.children) observer.observe(el);
        return () => observer.disconnect();
    });
</script>

<!-- A purple pill, like the settings menu, for moving between pages.
     The grey box of SegmentedControl is for choosing a value. -->
<Tabs.Root bind:value {onValueChange} class="flex w-full flex-col gap-6 {className}">
    <div class="flex shrink-0 flex-col gap-3 lg:min-h-10 lg:flex-row lg:items-center lg:justify-between">
        <!-- On phones it reaches the screen's edges, so it's clear when there's more to scroll to. -->
        <Tabs.List bind:ref={list} class="relative flex min-w-0 gap-1 overflow-x-auto hide-scrollbar max-md:-mx-4 max-md:px-4">
            {#if pill}
                <span
                        aria-hidden="true"
                        class="pointer-events-none absolute inset-y-0 left-0 rounded-sm bg-primary/10 ring-1 ring-inset ring-primary/15
                               {pillMoves && !motionOff() ? 'transition-[transform,width] duration-[280ms] ease-[cubic-bezier(0.33,1,0.68,1)]' : ''}"
                        style="width: {pill.w}px; transform: translateX({pill.x}px);"
                ></span>
            {/if}
            {#each tabs as tab (tab.id)}
                <Tabs.Trigger
                        value={tab.id}
                        data-tab-id={tab.id}
                        class="relative flex h-9 shrink-0 items-center gap-2 rounded-sm px-4 text-sm font-semibold whitespace-nowrap text-muted-foreground transition-colors duration-200
                               data-[state=inactive]:hover:bg-muted/40 data-[state=inactive]:hover:text-foreground data-[state=active]:text-primary
                               focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-primary/40"
                >
                    {tab.label}
                    {#if tab.badge}
                        <span
                                class="rounded-full px-1.5 text-[10px] font-bold tabular-nums {tab.badge.primary ? 'bg-primary text-primary-foreground' : 'bg-muted-foreground/15'}"
                                title={tab.badge.title}
                        >
                            {tab.badge.count}
                        </span>
                    {/if}
                </Tabs.Trigger>
            {/each}
        </Tabs.List>

        {@render actions?.()}
    </div>

    {@render children()}
</Tabs.Root>
