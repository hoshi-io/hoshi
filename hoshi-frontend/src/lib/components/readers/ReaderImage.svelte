<script lang="ts">
    import { i18n } from "@/stores/i18n.svelte.js";
    import type { MangaReaderState } from "@/app/manga.svelte";
    import {Spinner} from "@/components/ui/spinner";

    interface Props {
        imgEntry: { id: string; url: string };
        readerState: MangaReaderState;
    }

    let { imgEntry, readerState }: Props = $props();

    const status = $derived(readerState.imageStatus[imgEntry.id] || "loading");

    const ratio = $derived(readerState.ratioOf(imgEntry));
</script>

<!-- Pages of a row share its width by proportion, so they all end up equally tall (see `rowWidth`).
     × 100: grow factors adding up to less than 1 would leave part of the row empty. -->
<div class="relative min-w-0 overflow-hidden" style="flex: {ratio * 100} 1 0; aspect-ratio: {ratio};">
    {#if status === "loading" || status === "error"}
        <div class="absolute inset-0 flex items-center justify-center">
            {#if status === "loading"}
                <Spinner class="size-6 text-primary/50" />
            {:else}
                <Spinner class="size-6 text-destructive/40" />
            {/if}
        </div>
    {/if}

    <img
            src={imgEntry.url}
            alt={i18n.t("reader.page_alt")}
            draggable="false"
            loading="lazy"
            class="transition-opacity duration-500 {status === 'loaded' ? 'opacity-100' : 'opacity-0'}"
            style="width: 100%; height: 100%; display: block; object-fit: contain;"
            onload={(e) => readerState.setImgLoaded(imgEntry.id, e.currentTarget as HTMLImageElement)}
            onerror={() => readerState.setImgStatus(imgEntry.id, "error")}
            use:readerState.handleImgMount={imgEntry.id}
    />
</div>