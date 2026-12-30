<script lang="ts">
    import BookOpen from 'phosphor-svelte/lib/BookOpenIcon';
    import MonitorPlay from 'phosphor-svelte/lib/MonitorPlayIcon';
    import { buildTauriProxyUrl } from "@/api/proxy";
    import type { SavedTitle } from "@/api/downloads/types";
    import { shouldBlurNsfw } from "@/utils/episodeRows.svelte";

    let { title, class: className = "", imgClass = "" }: { title: SavedTitle; class?: string; imgClass?: string } = $props();

    // The copy on disk also works without internet.
    const src = $derived(title.savedCover ? buildTauriProxyUrl({ url: title.savedCover }) : title.coverImage);
    const Icon = $derived(title.contentType === "anime" ? MonitorPlay : BookOpen);
</script>

<span class="flex aspect-2/3 items-center justify-center shrink-0 overflow-hidden rounded-sm bg-muted {className}">
    {#if src}
        <img {src} alt="" draggable="false" class="size-full object-cover {shouldBlurNsfw(title.nsfw) ? 'blur-sm' : ''} {imgClass}" />
    {:else}
        <Icon class="size-6 text-muted-foreground/50" />
    {/if}
</span>
