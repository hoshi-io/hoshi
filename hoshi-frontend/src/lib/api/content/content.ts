import { call } from "@/api/client";
import type {
    FullContent,
    ContentListResponse,
    PlayResponse,
    SearchQuery,
    UpdateTrackerMappingRequest,
    UpdateExtensionMappingRequest,
    Metadata,
    TrackerMapping,
    ExtensionSource,
    ContentType,
    ExtensionSearchResult, RelationGraph, SearchResult,
} from "./types";

export const contentApi = {

    getTrending(mediaType: ContentType, tracker?: string) {
        return call<FullContent[]>({
            tauri: { cmd: "get_trending", args: { media_type: mediaType, tracker } },
        });
    },

    get(source: string, sourceId: string) {
        return call<FullContent>({
            tauri: { cmd: "get_content", args: { source, source_id: sourceId} },
        });
    },

    get_by_cid(cid: string) {
        return call<FullContent>({
            tauri: { cmd: "get_content_by_cid", args: { cid } },
        });
    },

    update(cid: string, meta: Metadata) {
        return call<FullContent>({
            tauri: { cmd: "update_content", args: { cid, meta } },
        });
    },

    search(query: SearchQuery) {
        return call<ContentListResponse>({
            tauri: { cmd: "search", args: { query } },
        });
    },

    getTags(tracker: string) {
        return call<{ name: string; category?: string | null; description?: string | null; isAdult: boolean }[]>({
            tauri: { cmd: "get_tracker_tags", args: { tracker } },
        });
    },

    /** `savedFallback`: when the extension fails, use the list kept with this title's downloads. */
    getItems(cid: string, extName: string, { savedFallback = false } = {}) {
        return call<unknown>({
            tauri: { cmd: "get_content_items", args: { cid, ext_name: extName, saved_fallback: savedFallback } },
        });
    },

    play(cid: string, extName: string, number: number, opts?: { server?: string; category?: string; itemId?: string; refresh?: boolean }) {
        const { itemId, ...rest } = opts ?? {};
        return call<PlayResponse>({
            tauri: { cmd: "play_content_by_number", args: { cid, ext_name: extName, number, item_id: itemId, ...rest } },
        });
    },

    addTrackerMapping(cid: string, mapping: TrackerMapping) {
        return call<void>({
            tauri: { cmd: "add_tracker_mapping", args: { cid, mapping } },
        });
    },

    updateTrackerMapping(cid: string, req: UpdateTrackerMappingRequest) {
        return call<void>({
            tauri: { cmd: "update_tracker_mapping", args: { cid, req } },
        });
    },

    deleteTrackerMapping(cid: string, trackerName: string) {
        return call<void>({
            tauri: { cmd: "delete_tracker_mapping", args: { cid, tracker_name: trackerName } },
        });
    },

    addExtensionSource(cid: string, source: ExtensionSource) {
        return call<number>({
            tauri: { cmd: "add_extension_source", args: { cid, source } },
        });
    },

    deleteExtensionMapping(cid: string, extensionName: string) {
        return call<FullContent>({
            tauri: { cmd: "delete_extension_mapping", args: { cid, extension_name: extensionName } },
        });
    },

    updateExtensionMapping(cid: string, req: UpdateExtensionMappingRequest) {
        return call<FullContent>({
            tauri: { cmd: "update_extension_mapping", args: { cid, req } },
        });
    },

    resolveByTracker(tracker: string, id: string) {
        return call<FullContent>({
            tauri: { cmd: "resolve_by_tracker", args: { tracker, id } },
        });
    },

    resolveByExtension(extName: string, extId: string) {
        return call<FullContent>({
            tauri: { cmd: "resolve_by_extension", args: { ext_name: extName, ext_id: extId } },
        });
    },

    get_relation_tree(cid: string) {
        return call<RelationGraph>({
            tauri: { cmd: "get_relation_tree", args: { cid } },
        });
    },

    searchExtension(extName: string, query: string, filters: any, page: number) {
        return call<ExtensionSearchResult[]>({
            tauri: {
                cmd: "search_extension",
                args: {
                    ext_name: extName,
                    params: {
                        query: query,
                        extension_filters: Object.keys(filters).length > 0
                            ? JSON.stringify(filters)
                            : undefined,
                        page: page,
                    },
                },
            },
        });
    },

    mergeContent(survivorCid: string, loserCid: string) {
        return call<FullContent>({
            tauri: { cmd: "merge_content", args: { survivor_cid: survivorCid, loser_cid: loserCid } },
        });
    },

    searchLibrary(query: string, contentType: string) {
        return call<SearchResult[]>({
            tauri: { cmd: "search_local_content", args: { query, content_type: contentType } },
        });
    },
};