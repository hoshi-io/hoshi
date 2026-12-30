import { downloadsApi } from "@/api/downloads/downloads";
import type { DownloadItem } from "@/api/downloads/types";
import { downloads } from "@/stores/downloads.svelte";

/** Saved and queued chapters or episodes of one title. Call during component init. */
export function useTitleDownloads(cid: () => string) {
    let items = $state.raw<DownloadItem[] | null>(null);

    $effect(() => {
        void downloads.version;
        const id = cid();
        if (!id) return;
        // A newer reload started (or the title changed): this answer is old.
        let stale = false;
        downloadsApi.getTitle(id)
            .then(list => { if (!stale) items = list; })
            .catch(e => {
                console.error("Failed to load this title's downloads", e);
                if (!stale) items ??= [];
            });
        return () => { stale = true; };
    });

    return {
        /** Null until they load. */
        get items() { return items; },
    };
}
