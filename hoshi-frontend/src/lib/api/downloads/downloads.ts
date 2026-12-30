import { call } from "@/api/client";
import type {
    DownloadItem, DownloadQueueState, EnqueueResult, EpisodeToSave, FinishedDownloads, SavedTitle, TorrentToSave,
} from "./types";

export const downloadsApi = {
    enqueue(cid: string, extName: string, itemIds: string[]) {
        return call<EnqueueResult>({
            tauri: { cmd: "enqueue_downloads", args: { cid, ext_name: extName, item_ids: itemIds } },
        });
    },

    /** `episodes` come from `torrentApi.listEpisodes`. */
    enqueueEpisodes(cid: string, torrent: TorrentToSave, episodes: EpisodeToSave[]) {
        return call<EnqueueResult>({
            tauri: { cmd: "enqueue_episode_downloads", args: { cid, torrent, episodes } },
        });
    },

    /** The episode a torrent session is playing. */
    enqueueWatched(cid: string, extName: string, sessionId: string, number: number, title: string) {
        return call<EnqueueResult>({
            tauri: { cmd: "enqueue_watched_episode", args: { cid, ext_name: extName, session_id: sessionId, number, title } },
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

    /** Chapters or episodes of one title: saved, queued and failed. */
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

    /** Cancels what is queued and deletes what is saved. */
    remove(ids: number[]) {
        return call<void>({ tauri: { cmd: "remove_downloads", args: { ids } } });
    },
};
