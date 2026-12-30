<script lang="ts">
    import * as Dialog from "@/components/ui/dialog";
    import TorrentSearch from "@/components/torrent/TorrentSearch.svelte";
    import { i18n } from "@/stores/i18n.svelte";
    import type { WatchState } from "@/app/watch.svelte.js";

    let { open = $bindable(false), pageState }: { open: boolean; pageState: WatchState } = $props();
</script>

<Dialog.Root bind:open>
    <Dialog.Content class="z-[100] max-w-2xl">
        <Dialog.Header>
            <Dialog.Title>{i18n.t("watch.torrent_pick_title")}</Dialog.Title>
        </Dialog.Header>

        <TorrentSearch
                extension={pageState.selectedExtension ?? ""}
                cid={pageState.cid}
                episode={pageState.epNumber}
                initialQuery={pageState.torrentSearchQuery()}
                listClass="max-h-[60vh]"
                onPick={(t) => {
                    open = false;
                    void pageState.chooseTorrent(t);
                }}
        />
    </Dialog.Content>
</Dialog.Root>
