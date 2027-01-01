import { page } from "$app/state";
import { goto } from "$app/navigation";
import { listen } from "@tauri-apps/api/event";

import { contentApi } from "@/api/content/content";
import { i18n } from "@/stores/i18n.svelte.js";
import {primaryMetadata} from "@/api/content/types";
import type { ContentUpdate, FullContent } from "@/api/content/types";
import { layoutState } from '@/stores/layout.svelte.js';
import { appConfig } from "@/stores/config.svelte.js";
import {type NormalizedRelation, normalizeRelationCard} from "@/utils/normalize";
import { decodeContentId } from "@/utils/contentId";
import {historyStore} from "@/stores/history.svelte";

/** Where the details page's Continue button goes: the next episode/chapter to watch or read. */
export type ResumeTarget = { number: number; href: string; started: boolean };

export class ContentDetailState {
    isLoading = $state(true);
    error = $state<any>(null);
    fullContent = $state<FullContent | null>(null);

    relations = $state<NormalizedRelation[]>([]);

    params = $derived(page.params as Record<string, string>);
    pathParts = $derived(this.params.path ? this.params.path.split('/') : []);
    source = $derived(this.pathParts.length === 2 ? this.pathParts[0] : "");
    id = $derived(this.pathParts.length === 2 ? decodeContentId(this.pathParts[1]) : "");
    private routeCid = $derived(this.pathParts.length === 1 ? this.pathParts[0] : "");
    /** The loaded one first: the route's can have been merged into another. */
    cid = $derived(this.fullContent?.content.cid || this.routeCid || "");
    headers = $state<Record<string, string> | undefined>(undefined);

    isDerived = $derived(this.fullContent?.trackerMappings.length == 0)

    /** Bumped per load so a slower, older response can't overwrite a newer page. */
    private loadToken = 0;
    /** Updates that came while the entry was loading. */
    private early: ContentUpdate[] = [];
    private refreshing = false;

    constructor() {
        $effect(() => {
            if (this.routeCid) {
                this.loadContentByCid(this.routeCid);
            } else if (this.source && this.id) {
                this.loadContent(this.source, this.id);
            }
        });
        // Entries show what's saved at once; what they were missing comes after.
        $effect(() => {
            const unlisten = listen<ContentUpdate>("content-updated", ({ payload }) => this.onUpdated(payload))
                .catch((err) => {
                    console.warn("content-updated listener unavailable:", err);
                    return () => {};
                });
            return () => void unlisten.then((stop) => stop());
        });
    }

    private onUpdated(update: ContentUpdate) {
        if (this.isLoading || this.refreshing) {
            this.early.push(update);
        } else if (update.cid === this.fullContent?.content.cid) {
            if (update.mergedInto) historyStore.remove(update.cid);
            void this.refresh(update.mergedInto ?? update.cid);
        }
    }

    /** Loads the entry again without hiding it. */
    async refresh(cid = this.cid) {
        const token = this.loadToken;
        this.refreshing = true;
        try {
            const res = await contentApi.get_by_cid(cid);
            if (token === this.loadToken) this.handleResponse(res);
        } catch (e) {
            console.warn("Couldn't refresh the entry:", e);
        }
        if (token === this.loadToken) this.onLoaded();
    }

    private onLoaded() {
        this.refreshing = false;
        const updates = this.early.splice(0);
        // One reload is enough for several of the same entry.
        updates.filter((u, i) => updates.findIndex(o => o.cid === u.cid && o.mergedInto === u.mergedInto) === i)
            .forEach((update) => this.onUpdated(update));
    }

    async loadContentByCid(cid: string) {
        await this.runLoad(() => contentApi.get_by_cid(cid));
    }

    async loadContent(src: string, entryId: string) {
        await this.runLoad(() => contentApi.get(src, entryId));
    }

    private async runLoad(fetcher: () => Promise<FullContent>) {
        const token = ++this.loadToken;
        this.isLoading = true;
        this.error = null;
        this.fullContent = null;
        this.relations = [];
        this.headers = undefined;
        this.early = [];

        try {
            const res = await fetcher();
            if (token !== this.loadToken) return;
            this.handleResponse(res);
            this.isLoading = false;
            this.onLoaded();
        } catch (e) {
            if (token === this.loadToken) this.handleError(e);
        } finally {
            if (token === this.loadToken) this.isLoading = false;
        }
    }

    private handleResponse(res: FullContent) {
        this.fullContent = res;

        const meta = primaryMetadata(res, appConfig.data?.content?.preferredMetadataProvider);
        if (meta) {
            const pref = appConfig.data?.ui?.titleLanguage || 'romaji';
            const title = meta.titleI18n?.[pref] || meta.title || '';
            layoutState.title = title;

            historyStore.add({
                id: res.content.cid,
                title,
                coverImage: meta.coverImage ?? null
            });
        }


        this.relations = (res.relations ?? []).map((relation) => ({
            targetCid: relation.targetCid,
            targetTrackerName: relation.targetTrackerName,
            targetTrackerId: relation.targetTrackerId,
            relationType: relation.relationType,
            card: normalizeRelationCard(relation),
        }));
    }

    private handleError(e: any) {
        this.error = e;
        console.error(e);
        layoutState.title = i18n.t('error.generic');
    }

    /** Movies have no episode list, so they always start at 1. */
    watchNow() {
        if (this.fullContent?.content.contentType === 'anime') {
            goto(`/watch/${this.cid}/1`);
        }
    }

    retry() {
        if (this.cid) {
            this.loadContentByCid(this.cid);
        } else if (this.source && this.id) {
            this.loadContent(this.source, this.id);
        }
    }
}
