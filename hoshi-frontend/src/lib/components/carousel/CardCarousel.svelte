<script lang="ts">
    import * as Carousel from '@/components/ui/carousel';
    import CardWrapper from "@/components/card/CardWrapper.svelte";
    import type { NormalizedCard } from "@/utils/normalize";
    import { Skeleton } from '@/components/ui/skeleton';
    import type { Snippet } from "svelte";

    let { title, items = [], ranked = false, loading = false, onvisible, actions }: {
        title: string;
        items: NormalizedCard[];
        ranked?: boolean;
        loading?: boolean;
        onvisible?: () => void;
        actions?: Snippet;
    } = $props();

    // Two digits only fit up to a top 10; "See all" has the rest.
    const shown = $derived(ranked ? items.slice(0, 10) : items);

    let el = $state<HTMLElement | null>(null);
    let visible = $state(false);

    $effect(() => {
        if (!el) return;
        const observer = new IntersectionObserver(
            ([entry]) => { if (entry.isIntersecting) { visible = true; onvisible?.(); observer.disconnect(); } },
            { rootMargin: '800px' }
        );
        observer.observe(el);
        return () => observer.disconnect();
    });
</script>

<section bind:this={el} class="space-y-1 md:space-y-0 group/section">
    <div class="flex items-center justify-between px-1">
        <h2 class="text-lg md:text-2xl font-bold tracking-tight text-foreground">{title}</h2>
        {@render actions?.()}
    </div>

    {#if visible && items.length > 0}
        <Carousel.Root
                opts={{ align: 'start', dragFree: true, skipSnaps: false, containScroll: 'trimSnaps' }}
                class="w-full relative group/carousel px-1 md:px-6 md:-mx-5"
        >
            <Carousel.Content class="-ml-3 md:-ml-5 py-2 md:py-6">
                {#each shown as n, i (n.key)}
                    {#if ranked}
                        <Carousel.Item class="pl-3 md:pl-5 basis-[55%] sm:basis-[40%] md:basis-[30%] lg:basis-1/4 xl:basis-1/5 2xl:basis-[18%]">
                            <div class="relative pl-9 md:pl-12">
                                <!-- Same box as the cover, so the title height can't move the number -->
                                <div class="pointer-events-none absolute inset-x-0 top-0 pl-9 md:pl-12" aria-hidden="true">
                                    <div class="relative aspect-[2/3]">
                                        <span class="rank-number absolute bottom-1 right-full select-none whitespace-nowrap font-black leading-[0.75] {i < 9
                                            ? '-mr-1.5 md:-mr-2 tracking-tighter text-[5rem] md:text-[7rem]'
                                            : '-mr-1 tracking-[-0.08em] text-[3.25rem] md:text-[4.5rem]'}">{i + 1}</span>
                                    </div>
                                </div>
                                <CardWrapper {...n} />
                            </div>
                        </Carousel.Item>
                    {:else}
                        <Carousel.Item class="pl-3 md:pl-5 basis-[42%] sm:basis-1/3 md:basis-1/4 lg:basis-1/5 xl:basis-1/6 2xl:basis-[14%]">
                            <CardWrapper {...n} />
                        </Carousel.Item>
                    {/if}
                {/each}
            </Carousel.Content>
        </Carousel.Root>
    {:else if !visible}
        <div class="h-40 md:h-56"></div>
    {:else if loading}
        <div class="overflow-hidden px-1 md:px-6 md:-mx-5">
            <div class="flex -ml-3 md:-ml-5 py-2 md:py-6">
                {#each Array(7) as _}
                    <div class="shrink-0 pl-3 md:pl-5 {ranked ? 'basis-[55%] sm:basis-[40%] md:basis-[30%] lg:basis-1/4 xl:basis-1/5 2xl:basis-[18%]' : 'basis-[42%] sm:basis-1/3 md:basis-1/4 lg:basis-1/5 xl:basis-1/6 2xl:basis-[14%]'}">
                        <div class={ranked ? 'pl-9 md:pl-12' : ''}><Skeleton class="w-full aspect-[2/3] rounded-sm" /></div>
                    </div>
                {/each}
            </div>
        </div>
    {/if}
</section>

<style>
    .rank-number {
        color: transparent;
        -webkit-text-stroke: 2px var(--muted-foreground);
        opacity: 0.6;
    }

    :global(.embla__container),
    :global(.embla__slide),
    :global([data-slot="carousel-content"]) {
        overflow: visible;
    }
</style>