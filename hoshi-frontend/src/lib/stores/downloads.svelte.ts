import { listen } from "@tauri-apps/api/event";
import { SvelteMap } from "svelte/reactivity";
import { toast } from "svelte-sonner";
import type { CoreError } from "@/api/client";
import { downloadsApi } from "@/api/downloads/downloads";
import type { DownloadEvent, DownloadItem, DownloadQueueState, SavedTitle } from "@/api/downloads/types";
import { i18n } from "@/stores/i18n.svelte.js";

type Progress = Pick<DownloadItem, "filesDone" | "filesTotal">;

class DownloadStore {
    queue = $state.raw<DownloadQueueState>({ waiting: null, titles: {}, items: [] });
    saved = $state.raw<SavedTitle[]>([]);
    /** Bumped when the lists change, so pages showing one title read theirs again. */
    version = $state(0);
    hasAny = $derived(this.queue.items.length > 0 || this.saved.length > 0);

    /** By download id. Arrives between list reloads, so it's newer than them. */
    private live = new SvelteMap<number, Progress>();
    private started = false;
    private refreshing = false;
    private dirty = false;

    async init() {
        if (this.started) return;
        this.started = true;
        try {
            await listen<DownloadEvent>("downloads", ({ payload }) => this.onEvent(payload));
        } catch (err) {
            console.warn("downloads listener unavailable:", err);
        }
        await this.refresh();
    }

    private onEvent(event: DownloadEvent) {
        if (event.type === "progress") {
            this.live.set(event.id, { filesDone: event.filesDone, filesTotal: event.filesTotal });
        } else if (event.type === "waiting") {
            this.queue = { ...this.queue, waiting: event.reason };
        } else {
            void this.refresh();
        }
    }

    /** Changes come in bursts: while one reload runs, the rest become a single one after it. */
    private async refresh() {
        this.dirty = true;
        if (this.refreshing) return;
        this.refreshing = true;
        try {
            while (this.dirty) {
                this.dirty = false;
                [this.queue, this.saved] = await Promise.all([downloadsApi.getQueue(), downloadsApi.getSaved()]);
                const ids = new Set(this.queue.items.map(i => i.id));
                for (const id of this.live.keys()) if (!ids.has(id)) this.live.delete(id);
                this.version++;
            }
        } catch (e) {
            console.error("Failed to load downloads", e);
        } finally {
            this.refreshing = false;
        }
    }

    progressOf(item: DownloadItem): Progress {
        return this.live.get(item.id) ?? item;
    }

    save = (cid: string, extension: string, itemIds: string[]) =>
        this.run(() => downloadsApi.enqueue(cid, extension, itemIds));
    pause = (ids?: number[]) => this.run(() => downloadsApi.pause(ids));
    resume = (ids?: number[]) => this.run(() => downloadsApi.resume(ids));
    retry = (ids?: number[]) => this.run(() => downloadsApi.retry(ids));
    /** Cancels queued chapters and deletes saved ones. */
    remove = (ids: number[]) => this.run(() => downloadsApi.remove(ids));

    /** Resolves to false when it failed, which the user is told about here. */
    private async run(action: () => Promise<unknown>): Promise<boolean> {
        try {
            await action();
            return true;
        } catch (e) {
            console.error("Download action failed", e);
            toast.error(i18n.t((e as CoreError)?.key || "error.system.unknown"));
            return false;
        }
    }
}

export const downloads = new DownloadStore();
