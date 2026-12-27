<script lang="ts">
    import * as Carousel from '@/components/ui/carousel';
    import SmartImage from '@/components/common/SmartImage.svelte';
    import { Skeleton } from '@/components/ui/skeleton';
    import { onceNear } from '@/utils/nearView';
    import type { Snippet } from 'svelte';
    import { HoverPeek } from '@/components/card/hoverPeek.svelte.js';
    import { getCardContentTypeLabel, getCardScore, getCardShouldBlur, getCardTitle, type NormalizedCard } from '@/utils/normalize';

    const ROWS = 3;

    let { title, items = [], loading = false, onvisible, actions }: {
        title: string;
        items: NormalizedCard[];
        loading?: boolean;
        onvisible?: () => void;
        actions?: Snippet;
    } = $props();

    let el = $state<HTMLElement | null>(null);
    let near = $state(false);

    const columns = $derived.by(() => {
        const cols: NormalizedCard[][] = [];
        for (let i = 0; i < items.length; i += ROWS) cols.push(items.slice(i, i + ROWS));
        return cols;
    });

    $effect(() => {
        if (!el) return;
        return onceNear(el, () => { near = true; onvisible?.(); });
    });

    const peek = new HoverPeek();
    $effect(() => () => peek.destroy());
</script>

<section bind:this={el} class="space-y-2 md:space-y-3">
    <div class="flex items-center justify-between px-1">
        <h2 class="text-lg md:text-2xl font-bold tracking-tight text-foreground">{title}</h2>
        {@render actions?.()}
    </div>

    {#if near && items.length > 0}
        <Carousel.Root opts={{ align: 'start', dragFree: true, containScroll: 'trimSnaps' }} class="w-full px-1">
            <Carousel.Content class="-ml-3 md:-ml-4">
                {#each columns as col, ci (ci)}
                    <Carousel.Item class="pl-3 md:pl-4 basis-[85%] sm:basis-1/2 lg:basis-1/3 2xl:basis-1/4">
                        <div class="flex flex-col gap-2">
                            {#each col as card (card.key)}
                                {@const score = getCardScore(card)}
                                {@const label = getCardContentTypeLabel(card)}
                                <a href={card.href} onmouseenter={() => peek.enter(card.key)} onmouseleave={peek.leave} class="flex items-center gap-3 rounded-md p-1.5 hover:bg-muted/50 transition-colors">
                                    <div class="w-12 shrink-0 aspect-[2/3] overflow-hidden rounded-sm bg-muted">
                                        <SmartImage src={card.cover} alt={getCardTitle(card)} class="w-full h-full object-cover" shouldBlur={getCardShouldBlur(card) && !peek.is(card.key)} imageHeaders={card.imageHeaders} />
                                    </div>
                                    <div class="min-w-0">
                                        <p class="truncate text-sm font-semibold text-foreground">{getCardTitle(card)}</p>
                                        <p class="truncate text-xs text-muted-foreground">
                                            {[label, card.year, score].filter(Boolean).join(' · ')}
                                        </p>
                                    </div>
                                </a>
                            {/each}
                        </div>
                    </Carousel.Item>
                {/each}
            </Carousel.Content>
        </Carousel.Root>
    {:else if !near || loading}
        <!-- Same height as the real row, so nothing moves when it fills in. -->
        <div class="overflow-hidden px-1">
            <div class="flex -ml-3 md:-ml-4">
                {#each Array(4) as _}
                    <div class="flex shrink-0 flex-col gap-2 pl-3 md:pl-4 basis-[85%] sm:basis-1/2 lg:basis-1/3 2xl:basis-1/4">
                        {#each Array(ROWS) as __}
                            <Skeleton class="h-[5.25rem] rounded-md {near ? '' : 'animate-none'}" />
                        {/each}
                    </div>
                {/each}
            </div>
        </div>
    {/if}
</section>
