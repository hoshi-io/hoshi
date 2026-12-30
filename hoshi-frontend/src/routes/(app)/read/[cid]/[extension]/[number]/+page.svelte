<script lang="ts">
    import { MangaReaderState } from "@/app/manga.svelte";
    import Reader from "@/components/readers/Reader.svelte";
    import { fly } from "@/utils/transitions";
    import ReaderImage from "@/components/readers/ReaderImage.svelte";
    import MangaReaderSettings from "@/components/readers/MangaReaderSettings.svelte";

    const readerState = new MangaReaderState();

    const progress = $derived.by(() => {
        const pages = readerState.groupedImages.length;
        if (pages === 0) return null;
        const index = readerState.layout === "paged" ? readerState.currentGroupIndex : readerState.scrollRow;
        return {
            value: (index + 1) / pages,
            label: `${index + 1} / ${pages}`,
            pages,
            rtl: readerState.layout === "paged" && readerState.direction === "rtl",
            seek: (r: number) => readerState.seekPage(Math.floor(r * pages)),
        };
    });
</script>

<svelte:head>
    <title>{readerState.chapterTitle} - {readerState.title}</title>
</svelte:head>

<Reader
        {readerState}
        contentType="manga"
        {progress}
>
    {#snippet settings()}
        <MangaReaderSettings {readerState} />
    {/snippet}

    <main
            id="reader-main-container"
            role="presentation"
            class="flex-1 relative bg-muted/10
            {readerState.layout === 'scroll' ? 'scroll-area overflow-y-auto overflow-x-hidden' : 'overflow-hidden'}"
            data-zoomed={readerState.zoom.active || undefined}
            {@attach readerState.layout === "scroll" ? readerState.zoom.attach : undefined}
            onclick={(e) => readerState.handleZoneClick(e)}
            onscroll={(e) => readerState.onScroll(e)}
            onkeydown={(e) => {
                if (e.key === 'ArrowRight') readerState.turnPage('next');
                if (e.key === 'ArrowLeft') readerState.turnPage('prev');
            }}
            ontouchstart={(e) => readerState.handleTouchStart(e)}
            ontouchend={(e) => readerState.handleTouchEnd(e)}
    >
        {#if readerState.layout === "scroll"}
            <div
                    class="mx-auto flex w-max flex-col items-center py-4 pb-24 lg:pt-24"
                    style:row-gap="{readerState.gapY}px"
            >
                {#each readerState.groupedImages as group}
                    <div
                            class="scroll-row flex items-start"
                            style="width: {readerState.rowWidth(group)}; column-gap: {readerState.gapX}px;"
                    >
                        {#if group[0]}
                            <ReaderImage imgEntry={group[0]} {readerState} />
                        {/if}
                        {#if group[1]}
                            <ReaderImage imgEntry={group[1]} {readerState} />
                        {/if}
                    </div>
                {/each}
            </div>

        {:else}
            <!--
                Paged layout: position:relative wrapper + absolute inset-0 pages.
                Each page is its own scroll area, for the zoom, and overflow-hidden
                clips transitioning pages so they can't expand the container.
                The row is styled by property: a style attribute would drop the zoom's transform.
            -->
            <div class="relative w-full h-full overflow-hidden">
                {#key readerState.currentGroupIndex}
                    {@const group = readerState.groupedImages[readerState.currentGroupIndex]}
                    <div
                            class="page-area absolute inset-0 flex items-center justify-center overflow-hidden"
                            data-zoomed={readerState.zoom.active || undefined}
                            {@attach readerState.zoom.attach}
                            in:fly={{ x: `${readerState.animDir * 100}%`, duration: readerState.skipAnimation ? 0 : 280, opacity: 1 }}
                            out:fly={{ x: `${-readerState.animDir * 100}%`, duration: readerState.skipAnimation ? 0 : 280, opacity: 1 }}
                    >
                        {#if group}
                            <div class="flex shrink-0 items-start" style:width={readerState.rowWidth(group)} style:column-gap="{readerState.gapX}px">
                                {#if group[0]}
                                    <ReaderImage imgEntry={group[0]} {readerState} />
                                {/if}
                                {#if group[1]}
                                    <ReaderImage imgEntry={group[1]} {readerState} />
                                {/if}
                            </div>
                        {/if}
                    </div>
                {/key}
            </div>
        {/if}
    </main>

</Reader>

<style>
    /* Rows measure this area in cqw and cqh. */
    .scroll-area,
    .page-area {
        --side: 0rem;
        container-type: size;
        padding-right: calc(env(safe-area-inset-right) + var(--side));
        padding-bottom: calc(env(safe-area-inset-bottom) + 2rem);
        padding-left: calc(env(safe-area-inset-left) + var(--side));
    }

    .scroll-area {
        touch-action: pan-y;
    }

    .page-area {
        --side: 0.5rem;
        padding-top: 0.75rem;
        padding-bottom: calc(env(safe-area-inset-bottom) + 2.75rem);
        touch-action: none;
    }

    @media (min-width: 48rem) {
        .page-area {
            --side: 1.5rem;
        }
    }

    [data-zoomed]:is(.scroll-area, .page-area) {
        overflow: auto;
        overscroll-behavior: contain;
        touch-action: pan-x pan-y;
        cursor: grab;
    }
</style>
