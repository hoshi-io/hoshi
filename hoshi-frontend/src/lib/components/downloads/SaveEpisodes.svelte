<script lang="ts" module>
    /** Torrent source used last, for the next title. */
    let lastSource = "";
</script>

<script lang="ts">
    import ArrowsLeftRight from 'phosphor-svelte/lib/ArrowsLeftRightIcon';
    import type { FullContent } from "@/api/content/types";
    import type { DownloadItem } from "@/api/downloads/types";
    import { storageApi } from "@/api/storage/storage";
    import { torrentApi } from "@/api/torrent/torrent";
    import type { TorrentEpisodes, TorrentSearchResult } from "@/api/torrent/types";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";
    import ResponsiveWindow from "@/components/common/ResponsiveWindow.svelte";
    import TorrentSearch from "@/components/torrent/TorrentSearch.svelte";
    import { Spinner } from "@/components/ui/spinner";
    import { downloads } from "@/stores/downloads.svelte";
    import { extensions } from "@/stores/extensions.svelte.js";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { episodeTitles } from "@/utils/savedEpisodes";
    import { sourceItems } from "@/utils/sources";
    import { torrentQuery } from "@/utils/torrentQuery";
    import SaveList, { type SaveRow } from "./SaveList.svelte";

    let { content, watched, downloadOf }: {
        content: FullContent;
        watched: ReadonlySet<number>;
        downloadOf: ReadonlyMap<number, DownloadItem>;
    } = $props();

    let open = $state(false);
    /** Picking the torrent, waiting for its file list, or picking the episodes. */
    let step = $state<"search" | "reading" | "list">("search");
    let several = $state(false);
    /** The one the button was pressed on; with several, where the search starts. */
    let episode = $state(1);
    let source = $state("");
    let torrent = $state.raw<TorrentSearchResult | null>(null);
    let listing = $state.raw<TorrentEpisodes | null>(null);
    let error = $state<string | null>(null);
    let freeBytes = $state<number | null>(null);
    let token = 0;

    const cid = $derived(content.content.cid);
    const sources = $derived(sourceItems(extensions.torrent, content));
    const titles = $derived(episodeTitles(content));

    const rows = $derived((listing?.episodes ?? []).map((e): SaveRow => ({
        id: String(e.number),
        number: e.number,
        title: i18n.t("content.episode_title", { num: e.number }),
        meta: titles.get(e.number) ?? e.filePath.split("/").pop() ?? null,
        read: watched.has(e.number),
        item: downloadOf.get(e.number),
        sizeBytes: e.sizeBytes,
    })));

    const description = $derived(step === "search" ? i18n.t("watch.torrent_pick_title") : torrent?.title ?? "");

    // Closing it drops whatever was being read.
    $effect(() => {
        if (!open) token++;
    });

    /** Starts from the torrent already used for this episode, or the show's pack. */
    export async function show(number: number, all: boolean) {
        episode = number;
        several = all;
        error = null;
        torrent = listing = null;
        const ids = sources.map(s => s.value);
        ids.sort((a, b) => Number(b === lastSource) - Number(a === lastSource));
        source = ids[0] ?? "";
        const mine = ++token;
        for (const id of ids) {
            const choice = await torrentApi.getChoice(id, cid, number).catch(() => null);
            if (mine !== token) return;
            if (!choice || (all ? !choice.isPack : !choice.exact && !choice.isPack)) continue;
            source = id;
            open = true;
            return void read({ id: choice.torrentId, title: choice.title, magnet: choice.magnet });
        }
        step = "search";
        open = true;
    }

    async function read(picked: TorrentSearchResult) {
        const mine = ++token;
        torrent = picked;
        step = "reading";
        error = null;
        try {
            const res = await torrentApi.listEpisodes(source, picked.id, cid, several ? null : episode, picked.magnet);
            if (mine !== token) return;
            listing = res;
            lastSource = source;
            // Nothing to choose from.
            if (res.episodes.length === 1) {
                if (!await save([String(res.episodes[0].number)]) && mine === token) step = "search";
                return;
            }
            step = "list";
            freeBytes = null;
            storageApi.getStats().then(s => (freeBytes = s.freeBytes)).catch(() => {});
        } catch (e: any) {
            if (mine !== token) return;
            error = i18n.t(e?.key ?? "error.system.unknown");
            step = "search";
        }
    }

    async function save(ids: string[]): Promise<boolean> {
        if (!torrent || !listing) return false;
        const picked = new Set(ids);
        const saved = await downloads.saveEpisodes(
            cid,
            { extName: source, contentId: torrent.id, title: torrent.title, magnet: listing.magnet, isPack: listing.isPack },
            listing.episodes
                .filter(e => picked.has(String(e.number)))
                .map(e => ({ ...e, title: titles.get(e.number) ?? "" })),
        );
        if (saved) open = false;
        return saved;
    }
</script>

{#snippet otherTorrent()}
    <button
            type="button"
            onclick={() => { token++; error = null; step = "search"; }}
            class="flex h-8 items-center gap-2 self-start rounded-sm border border-input bg-muted/50 px-3 text-xs font-semibold outline-none transition-colors hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring"
    >
        <ArrowsLeftRight class="size-4" />
        {i18n.t("downloads.change_torrent")}
    </button>
{/snippet}

<ResponsiveWindow bind:open title={i18n.t(several ? "downloads.save_several" : "downloads.save_episode")} {description} wide={step === "search"}>
    {#if step === "list"}
        <SaveList
                {rows}
                filters={otherTorrent}
                unreadLabel={i18n.t("downloads.all_unwatched")}
                initial={several ? undefined : episode}
                {freeBytes}
                onSave={async (ids) => void await save(ids)}
        />
    {:else if step === "reading"}
        <div class="flex min-h-0 flex-1 flex-col items-center justify-center gap-4 px-4 pb-10 text-center">
            <Spinner class="size-6 text-muted-foreground" />
            <p class="text-sm text-muted-foreground">{i18n.t("downloads.reading_torrent")}</p>
            {@render otherTorrent()}
        </div>
    {:else}
        <div class="flex min-h-0 flex-1 flex-col">
            {#if error}
                <p class="mx-4 mb-3 rounded-sm bg-destructive/10 px-3 py-2 text-xs text-destructive">{error}</p>
            {/if}
            {#if sources.length > 1}
                <div class="mb-3 self-start px-4">
                    <ResponsiveSelect
                            bind:value={source}
                            items={sources}
                            class="w-auto min-w-32 max-w-56 h-8 rounded-sm border-input bg-muted/50 text-xs font-medium"
                    />
                </div>
            {/if}
            <TorrentSearch
                    extension={source}
                    {cid}
                    {episode}
                    initialQuery={torrentQuery(content, episode, several)}
                    {several}
                    magnetsOnly
                    onPick={read}
            />
        </div>
    {/if}
</ResponsiveWindow>
