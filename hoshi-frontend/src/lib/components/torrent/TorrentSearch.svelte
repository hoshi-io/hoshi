<script lang="ts">
    import { untrack } from "svelte";
    import { torrentApi } from "@/api/torrent/torrent";
    import type { TorrentSearchResult } from "@/api/torrent/types";
    import { Spinner } from "@/components/ui/spinner";
    import { i18n } from "@/stores/i18n.svelte";

    let { extension, cid, episode, initialQuery, magnetsOnly = false, onPick, listClass = "" }: {
        extension: string;
        cid: string;
        episode: number;
        initialQuery: string;
        /** Leaves out direct links, which only play. */
        magnetsOnly?: boolean;
        onPick: (torrent: TorrentSearchResult) => void;
        listClass?: string;
    } = $props();

    let query = $state(untrack(() => initialQuery));
    let found = $state.raw<TorrentSearchResult[]>([]);
    let loading = $state(false);
    let error = $state<string | null>(null);
    let searched = $state(false);
    let seq = 0; // drops out-of-order responses

    const results = $derived(magnetsOnly ? found.filter(t => t.magnet || !t.url) : found);

    // Searches on open and when the source changes, not while typing.
    $effect(() => {
        void extension;
        untrack(() => void search());
    });

    async function search() {
        const q = query.trim();
        if (!q || !extension) return;

        const mine = ++seq;
        loading = true;
        error = null;
        try {
            const res = await torrentApi.search(extension, q, {}, 1, cid, episode);
            if (mine !== seq) return;
            found = [...res].sort((a, b) => (b.seeders ?? 0) - (a.seeders ?? 0));
        } catch (e: any) {
            if (mine !== seq) return;
            error = i18n.t(e?.key ?? "error.system.unknown");
            found = [];
        } finally {
            if (mine === seq) {
                loading = false;
                searched = true;
            }
        }
    }
</script>

<div class="flex gap-2">
    <input
            class="min-w-0 flex-1 rounded-md border border-border bg-background px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-ring"
            bind:value={query}
            onkeydown={(e) => e.key === "Enter" && search()}
            placeholder={i18n.t("watch.torrent_search_placeholder")}
    />
    <button
            type="button"
            class="rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground disabled:opacity-50"
            onclick={search}
            disabled={loading}
    >
        {i18n.t("watch.torrent_search")}
    </button>
</div>

<div class="space-y-1 overflow-y-auto overscroll-contain {listClass}">
    {#if loading}
        <div class="flex justify-center py-6"><Spinner class="size-5 text-muted-foreground" /></div>
    {:else if error}
        <p class="py-6 text-center text-sm text-destructive">{error}</p>
    {:else}
        {#each results as t}
            <button
                    type="button"
                    class="w-full rounded-md border border-transparent p-2 text-left outline-none hover:border-border hover:bg-accent focus-visible:border-border focus-visible:bg-accent"
                    onclick={() => onPick(t)}
            >
                <div class="line-clamp-2 break-words text-sm font-medium">{t.title}</div>
                <div class="mt-1 flex flex-wrap gap-x-3 text-xs text-muted-foreground">
                    {#if t.releaseGroup}<span>{t.releaseGroup}</span>{/if}
                    {#if t.resolution}<span>{t.resolution}</span>{/if}
                    {#if t.size}<span>{t.size}</span>{/if}
                    <span>S {t.seeders ?? 0}</span>
                    <span>L {t.leechers ?? 0}</span>
                </div>
            </button>
        {/each}
        {#if searched && results.length === 0}
            <p class="py-6 text-center text-sm text-muted-foreground">{i18n.t("watch.torrent_no_results")}</p>
        {/if}
        {#if results.length < found.length}
            <p class="px-2 py-2 text-xs text-muted-foreground">{i18n.t("downloads.direct_links_hidden")}</p>
        {/if}
    {/if}
</div>
