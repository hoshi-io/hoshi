import { call } from "@/api/client";
import type { DownloadItem, DownloadQueueState, EnqueueResult, FinishedDownloads, SavedTitle } from "./types";

export const downloadsApi = {
    enqueue(cid: string, extName: string, itemIds: string[]) {
        return call<EnqueueResult>({
            tauri: { cmd: "enqueue_downloads", args: { cid, ext_name: extName, item_ids: itemIds } },
        });
    },

    /** Everything not saved yet, in the order it will download. */
    getQueue() {
        return call<DownloadQueueState>({
            tauri: { cmd: "get_download_queue", args: {} },
        });
    },

    /** Titles with something saved, most recent first. */
    getSaved() {
        return call<SavedTitle[]>({
            tauri: { cmd: "get_saved_titles", args: {} },
        });
    },

    /** Chapters of one title: saved, queued and failed. */
    getTitle(cid: string) {
        return call<DownloadItem[]>({
            tauri: { cmd: "get_title_downloads", args: { cid } },
        });
    },

    getFinished() {
        return call<FinishedDownloads>({
            tauri: { cmd: "get_finished_downloads", args: {} },
        });
    },

    /** No ids = everything. Same for `resume` and `retry`. */
    pause(ids?: number[]) {
        return call<void>({ tauri: { cmd: "pause_downloads", args: { ids } } });
    },

    resume(ids?: number[]) {
        return call<void>({ tauri: { cmd: "resume_downloads", args: { ids } } });
    },

    retry(ids?: number[]) {
        return call<void>({ tauri: { cmd: "retry_downloads", args: { ids } } });
    },

    /** Cancels queued chapters and deletes saved ones. */
    remove(ids: number[]) {
        return call<void>({ tauri: { cmd: "remove_downloads", args: { ids } } });
    },
};
