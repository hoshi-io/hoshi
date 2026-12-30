<script lang="ts">
    import ResponsiveWindow from "@/components/common/ResponsiveWindow.svelte";
    import TorrentSearch from "@/components/torrent/TorrentSearch.svelte";
    import { i18n } from "@/stores/i18n.svelte";
    import type { WatchState } from "@/app/watch.svelte.js";

    let { open = $bindable(false), pageState }: { open: boolean; pageState: WatchState } = $props();
</script>

<ResponsiveWindow bind:open title={i18n.t("watch.torrent_pick_title")} wide class="z-[100]">
    <TorrentSearch
            extension={pageState.selectedExtension ?? ""}
            cid={pageState.cid}
            episode={pageState.epNumber}
            initialQuery={pageState.torrentSearchQuery()}
            onPick={(t) => {
                open = false;
                void pageState.chooseTorrent(t);
            }}
    />
</ResponsiveWindow>
