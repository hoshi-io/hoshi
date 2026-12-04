import { toast } from "svelte-sonner";
import { onOpenUrl } from "@tauri-apps/plugin-deep-link";
import { integrationsApi } from "@/api/tracker/tracker";
import type { TrackerInfo } from "@/api/tracker/types";
import type { MergeStrategy } from "@/api/config/types";
import { listStore } from "@/app/list.svelte.js";
import { i18n } from "@/stores/i18n.svelte.js";

const REDIRECT_URI = "hoshi://auth";

export function getMergeStrategies(exclude: MergeStrategy[] = []): { value: MergeStrategy; label: string }[] {
    const all: { value: MergeStrategy; key: string }[] = [
        { value: "keepHighest", key: "conflict_score" },
        { value: "keepLocal", key: "conflict_local" },
        { value: "keepRemote", key: "conflict_remote" },
        { value: "keepLatest", key: "conflict_updated" },
        { value: "anilistFirst", key: "conflict_anilist" },
        { value: "malFirst", key: "conflict_mal" },
        { value: "kitsuFirst", key: "conflict_kitsu" },
        { value: "simklFirst", key: "conflict_simkl" },
        { value: "mangabakaFirst", key: "conflict_mangabaka" },
        { value: "mangaupdatesFirst", key: "conflict_mangaupdates" },
        { value: "shikimoriFirst", key: "conflict_shikimori" },
    ];
    return all
        .filter((s) => !exclude.includes(s.value))
        .map((s) => ({ value: s.value, label: i18n.t(`settings.trackers_section.${s.key}`) }));
}

/** `timestamp` is Unix seconds (the backend stores `strftime('%s')`). */
export function formatDate(timestamp: number): string {
    return new Date(timestamp * 1000).toLocaleDateString(undefined, {
        month: "short",
        day: "numeric",
        hour: "2-digit",
        minute: "2-digit"
    });
}

function generateVerifier() {
    const charset = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    const randomValues = new Uint8Array(64);
    window.crypto.getRandomValues(randomValues);
    let res = "";
    for (let i = 0; i < 64; i++) res += charset[randomValues[i] % charset.length];
    return res;
}

async function sha256Challenge(verifier: string): Promise<string> {
    const digest = await window.crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier));
    let bin = "";
    new Uint8Array(digest).forEach((b) => (bin += String.fromCharCode(b)));
    return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

/** Tracker connections: listing, sync toggles and the add-tracker dialog. Each platform opens the login its own way. */
export class TrackerSettings {
    trackers = $state<TrackerInfo[]>([]);
    loading = $state(true);

    showAddTrackerDialog = $state(false);
    newTrackerName = $state("");
    newTrackerDisplayName = $state("");
    newTrackerToken = $state("");
    newTrackerUsername = $state("");
    newTrackerPassword = $state("");
    newTrackerAuth = $state<any>(null);
    addingTracker = $state(false);

    constructor(private opts: { order: string[]; filter?: (t: TrackerInfo) => boolean }) {}

    private get verifierKey() {
        return `${this.newTrackerName}_verifier`;
    }

    load = async () => {
        this.loading = true;
        try {
            const all = (await integrationsApi.getAll()) || [];
            listStore.updateConnectedTrackers(all);

            const rank = (t: TrackerInfo) => {
                const i = this.opts.order.indexOf(t.name.toLowerCase());
                return i === -1 ? 999 : i;
            };
            this.trackers = all
                .filter(this.opts.filter ?? (() => true))
                .sort((a, b) => {
                    if (a.connected !== b.connected) return a.connected ? -1 : 1;
                    return rank(a) - rank(b);
                });
        } catch (error: any) {
            toast.error(i18n.t(error.key));
        } finally {
            this.loading = false;
        }
    };

    /** Finishes a browser login when the system hands the hoshi://auth redirect back. Returns the cleanup. */
    listenForAuthRedirect(): () => void {
        let unlisten: (() => void) | undefined;
        onOpenUrl((urls) => {
            for (const url of urls) {
                if (!url.startsWith(REDIRECT_URI)) continue;
                const code = new URL(url).searchParams.get("code");
                if (code) {
                    this.finalizeAuth(code);
                    break;
                }
            }
        }).then((un) => (unlisten = un));
        return () => unlisten?.();
    }

    toggleSync = async (trackerName: string, enabled: boolean) => {
        try {
            await integrationsApi.setSyncEnabled(trackerName, enabled);
            const tracker = this.trackers.find((t) => t.name === trackerName);
            if (tracker) tracker.syncEnabled = enabled;
        } catch {
            toast.error(i18n.t("error.system.network"));
            await this.load();
        }
    };

    openAddDialog = (tracker: TrackerInfo) => {
        this.newTrackerName = tracker.name;
        this.newTrackerDisplayName = tracker.displayName;
        this.newTrackerAuth = tracker.auth;
        this.newTrackerToken = "";
        this.newTrackerUsername = "";
        this.newTrackerPassword = "";
        this.showAddTrackerDialog = true;
    };

    /** The login page for the tracker in the dialog. PKCE keeps its verifier until finalizeAuth. */
    async authorizeUrl(clientId: string = this.newTrackerAuth.clientId): Promise<string> {
        const auth = this.newTrackerAuth;
        const params = new URLSearchParams({ client_id: clientId });

        if (auth?.oauthFlow === "pkce") {
            const verifier = generateVerifier();
            localStorage.setItem(this.verifierKey, verifier);
            // MangaBaka requires S256 and an explicit scope list; the others keep `plain`.
            const useS256 = this.newTrackerName === "mangabaka";
            params.set("response_type", "code");
            params.set("code_challenge", useS256 ? await sha256Challenge(verifier) : verifier);
            params.set("code_challenge_method", useS256 ? "S256" : "plain");
            params.set("redirect_uri", REDIRECT_URI);
            if (useS256 && auth.scopes?.length) params.set("scope", auth.scopes.join(" "));
        } else if (auth?.oauthFlow === "code") {
            params.set("response_type", "code");
            params.set("redirect_uri", REDIRECT_URI);
            if (auth.scopes?.length) params.set("scope", auth.scopes.join(" "));
        } else {
            params.set("response_type", "token");
        }
        return `${auth.authUrl}?${params.toString()}`;
    }

    /** Drops a PKCE verifier from a login that was abandoned. */
    clearVerifier() {
        localStorage.removeItem(this.verifierKey);
    }

    finalizeAuth = async (code: string) => {
        this.addingTracker = true;
        try {
            await integrationsApi.add({
                trackerName: this.newTrackerName,
                accessToken: code,
                codeVerifier: localStorage.getItem(this.verifierKey) || undefined
            });
            this.clearVerifier();
            this.showAddTrackerDialog = false;
            await this.load();
        } catch (error: any) {
            toast.error(error?.key ? i18n.t(error.key) : i18n.t("error.auth.failed"));
            console.log(error);
        } finally {
            this.addingTracker = false;
        }
    };

    /** Submits the dialog's pasted token or username/password. */
    submit = async (e: Event) => {
        e.preventDefault();
        const payload: any = { trackerName: this.newTrackerName };

        if (this.newTrackerAuth?.oauthFlow === "password") {
            if (!this.newTrackerUsername || !this.newTrackerPassword) return;
            payload.username = this.newTrackerUsername;
            payload.password = this.newTrackerPassword;
        } else {
            if (!this.newTrackerToken) return;
            payload.accessToken = this.newTrackerToken;
        }

        this.addingTracker = true;
        try {
            await integrationsApi.add(payload);
            this.showAddTrackerDialog = false;
            await this.load();
        } catch (error: any) {
            toast.error(error?.key ? i18n.t(error.key) : i18n.t("error.tracker.connect_failed"));
        } finally {
            this.addingTracker = false;
        }
    };

    remove = async (name: string) => {
        try {
            await integrationsApi.remove(name);
            await this.load();
        } catch {
            toast.error(i18n.t("error.system.network"));
        }
    };
}
