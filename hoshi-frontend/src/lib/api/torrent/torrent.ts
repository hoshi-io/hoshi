import { call } from "@/api/client";
import type {
    FoundTorrent,
    StopTorrentStreamResponse,
    TorrentChoice,
    TorrentEpisodes,
    TorrentFilters,
    TorrentLiveStats,
    TorrentSearchResult,
    TorrentStreamInfo,
} from "./types";

export const torrentApi = {
    /**
     * For the user to pick from. Without `query`, searches the ways releases are usually named.
     * `packs`: they want several episodes, so any pack of the season fits.
     */
    search(id: string, cid: string, episode: number, query: string | null, packs = false): Promise<FoundTorrent[]> {
        return call<FoundTorrent[]>({
            tauri: { cmd: "search_torrents", args: { ext_name: id, query, cid, episode, packs } },
        });
    },

    getMagnet(id: string, contentId: string): Promise<string> {
        return call<{ magnet: string }>({
            tauri: { cmd: "get_magnet", args: { id, contentId } },
        }).then(res => res.magnet);
    },

    /**
     * Best match for an episode of `cid` according to the user's torrent settings,
     * or `null` if nothing fits. The backend derives title, season and absolute
     * episode number from the content's metadata and relations.
     */
    autoSelect(id: string, cid: string, episode: number, filters: TorrentFilters = {}, page = 1): Promise<TorrentSearchResult | null> {
        return call<{ torrent: TorrentSearchResult | null }>({
            tauri: { cmd: "auto_select_torrent", args: { id, cid, episode, filters, page } },
        }).then(res => res.torrent ?? null);
    },

    /**
     * Adds the torrent and opens a stream session. Pass `magnet` to skip the extension lookup.
     * `packOnly`: fail unless the torrent is a multi-file pack containing `episode`.
     */
    startStream(id: string, contentId: string, cid: string, episode: number, magnet?: string | null, packOnly = false, title?: string): Promise<TorrentStreamInfo> {
        return call<TorrentStreamInfo>({
            tauri: { cmd: "start_torrent_stream", args: { id, contentId, cid: cid, episode: episode, magnet: magnet ?? null, packOnly, title: title ?? null } },
        });
    },

    /** What played this episode before, or the latest pack used for the show on this source. */
    getChoice(id: string, cid: string, episode: number): Promise<TorrentChoice | null> {
        return call<TorrentChoice | null>({
            tauri: { cmd: "get_torrent_choice", args: { id, cid, episode } },
        });
    },

    /** Episodes of the show inside a torrent, without downloading it. A single-file one is taken as `episode`, if given. */
    listEpisodes(id: string, contentId: string, cid: string, episode: number | null, magnet?: string | null): Promise<TorrentEpisodes> {
        return call<TorrentEpisodes>({
            tauri: { cmd: "list_torrent_episodes", args: { ext_name: id, content_id: contentId, magnet: magnet ?? null, cid, episode } },
        });
    },

    /** Starts fetching `episode` from the torrent `sessionId` plays; false when it isn't in there. */
    prefetchEpisode(sessionId: string, cid: string, episode: number): Promise<boolean> {
        return call<{ inTorrent: boolean }>({
            tauri: { cmd: "prefetch_torrent_episode", args: { sessionId, cid, episode } },
        }).then(res => res.inTorrent);
    },

    stopStream(sessionId: string): Promise<StopTorrentStreamResponse> {
        return call<StopTorrentStreamResponse>({
            tauri: { cmd: "stop_torrent_stream", args: { sessionId } },
        });
    },

    /** `null` when the backend has no live session with this id. */
    getStats(sessionId: string): Promise<TorrentLiveStats | null> {
        return call<TorrentLiveStats | null>({
            tauri: { cmd: "get_torrent_stats", args: { sessionId } },
        });
    },
};
