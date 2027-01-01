import { page } from "$app/state";
import { untrack } from "svelte";

import { contentApi } from "@/api/content/content";
import { extensionsApi } from "@/api/extensions/extensions";
import { torrentApi } from "@/api/torrent/torrent";
import { extensions as extensionsStore } from "@/stores/extensions.svelte.js";
import { type CoreError } from "@/api/client";
import { progressApi } from "@/api/progress/progress";
import { listStore } from "@/app/list.svelte.js";
import { appConfig } from "@/stores/config.svelte.js";
import { i18n } from "@/stores/i18n.svelte.js";
import { primaryMetadata } from "@/api/content/types";
import type { FullContent } from "@/api/content/types";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { goto } from "$app/navigation";

import type { Extension } from "@/api/extensions/types";
import { canUnlink, defaultSource, sourceItems, type SourceItem } from "@/utils/sources";
import { isSavedOnly } from "@/utils/savedChapters";
import { DOWNLOADED, episodeTitles, savedVideoUrl } from "@/utils/savedEpisodes";
import { torrentQuery } from "@/utils/torrentQuery";
import { downloadsApi } from "@/api/downloads/downloads";
import type { DownloadItem } from "@/api/downloads/types";
import { downloads } from "@/stores/downloads.svelte";
import { toast } from "svelte-sonner";
import type { TorrentSearchResult } from "@/api/torrent/types";
import type { PlayerConfig, SubtitleConfig } from "@/api/config/types.js";
import { type as getOsType } from "@tauri-apps/plugin-os";

export interface EpisodeChapter {
    start: number;
    end: number;
    title: string;
}

export const SPEED_STEPS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];

export function formatSpeed(speed: number): string {
    return `${speed}×`;
}

/** Backend keys meaning "this extension has no (valid) entry for the title". */
const NO_MATCH_KEYS = new Set([
    "error.content.no_match_found",
    "error.content.extension_no_match",
]);
/** Shape of `contentApi.play()`'s `data` payload when the result is a video. */
interface PlayVideoData {
    source: {
        url: string;
        subtitles?: { url: string; language?: string; is_default?: boolean }[];
        chapters?: EpisodeChapter[];
    };
    headers?: Record<string, string>;
}

/** Wait before each automatic reload of a broken stream; an error is shown after the last. */
const RECOVERY_DELAYS = [0, 3000, 8000, 15000];

/** What either resolver (extension or torrent) hands to `loadPlay()`. */
interface ResolvedStream {
    url: string;
    headers: Record<string, string>;
    subtitles: SubtitleSource[];
    chapters: EpisodeChapter[];
    torrentSessionId?: string;
    torrent?: TorrentSearchResult;
}

export interface PlaybackTrack {
    id: number;
    track_type: "audio" | "video" | "sub" | string;
    selected: boolean;
    title?: string | null;
    lang?: string | null;
    codec?: string | null;
    bitrate?: number | null;
    w?: number | null;
    h?: number | null;
}

interface NowPlaying {
    cid: string;
    episode: number;
    title: string;
    episodeTitle: string;
    coverImage: string | null;
    nsfw: boolean;
    totalEpisodes: number;
}

/// Changing episode remounts the page; this keeps the title and episode list up meanwhile.
let lastContent: FullContent | null = null;
/** Server and dub picked by hand, so the next episode (a new page) keeps them. */
let lastStreamChoice: { cid: string; extension: string; server: string | null; isDub: boolean } | null = null;
/// On an episode change the new page starts before the old one is destroyed.
let openPlayers = 0;

export class WatchState {
    params      = $derived(page.params as Record<string, string>);
    cid         = $derived(this.params.cid || "");
    epNumber    = $derived(Number(this.params.number));

    isLoadingMeta   = $state(true);
    animeData       = $state<FullContent | null>(null);
    episodeTitle    = $state("");

    animeTitle = $derived.by(() => {
        if (!this.animeData) return "";
        const meta = primaryMetadata(this.animeData, appConfig.data?.content?.preferredMetadataProvider);
        const pref = appConfig.data?.ui?.titleLanguage || "romaji";
        return meta?.titleI18n?.[pref] || meta?.title || "";
    });

    totalEpisodes = $derived.by(() => {
        if (!this.animeData) return 0;
        const meta = primaryMetadata(this.animeData);
        return meta?.epsOrChapters || 0;
    });

    /** Highest episode known from metadata, the episode list or the URL. */
    episodeCount = $derived.by(() => {
        const units = (this.animeData?.contentUnits ?? [])
            .filter((u) => u.contentType?.toLowerCase() === "episode")
            .map((u) => u.unitNumber);
        return Math.max(this.totalEpisodes, this.epNumber || 0, ...units);
    });
    /** Saved and queued episodes of this title. */
    private downloadItems = $state.raw<DownloadItem[]>([]);
    /** Saved episodes, in order. */
    savedNumbers = $derived(
        this.downloadItems.filter(d => d.status === "done").map(d => d.number).sort((a, b) => a - b)
    );
    /** Opened from "Downloaded": the episodes that aren't saved are left out. */
    savedOnly = $derived(isSavedOnly(page.url));
    /** The download of this episode, whatever its state. */
    download = $derived(this.downloadItems.find(d => d.number === this.epNumber));
    private savedVideo = $derived(this.download?.status === "done" ? this.download : null);

    hasEpisodeList = $derived(!!this.animeData && (this.savedOnly ? this.savedNumbers.length : this.episodeCount) > 1);

    // Not the total alone: it is unknown for many airing shows.
    private nextEpisode = $derived(
        this.savedOnly ? this.savedNumbers.find(n => n > this.epNumber) ?? null
            : this.epNumber < this.episodeCount ? this.epNumber + 1 : null
    );
    private prevEpisode = $derived(
        this.savedOnly ? this.savedNumbers.findLast(n => n < this.epNumber) ?? null
            : this.epNumber > 1 ? this.epNumber - 1 : null
    );
    hasNext = $derived(this.nextEpisode !== null);
    hasPrev = $derived(this.prevEpisode !== null);

    extensions = $state<Extension[]>([]);
    selectedExtension = $state<string | null>(null);
    servers             = $state<string[]>([]);
    supportsDub         = $state(false);
    selectedServer      = $state<string | null>(null);
    isDub               = $state(false);

    private extensionSources = $derived(sourceItems(this.extensions, this.animeData));
    extensionItems = $derived.by((): SourceItem[] => this.savedVideo
        ? [{ value: DOWNLOADED, label: i18n.t("downloads.source"), linked: false, nsfw: false }, ...this.extensionSources]
        : this.extensionSources);
    canUnlinkSelected = $derived(canUnlink(this.animeData, this.selectedExtension));

    serverItems     = $derived(this.servers.map(srv => ({ value: srv, label: srv })));

    /// True while a torrent extension is the selected source.
    isTorrent       = $derived(extensionsStore.torrent.some(e => e.id === this.selectedExtension));

    /// Playing the file saved on this device.
    isSaved         = $derived(this.selectedExtension === DOWNLOADED);

    isLoadingPlay   = $state(false);
    error           = $state<CoreError | null>(null);
    isStreamLoaded  = $state(false);
    subtitles       = $state<SubtitleSource[]>([]);
    chapters        = $state<EpisodeChapter[]>([]);
    initialTime     = $state(0);
    currentDuration = $state(0);

    // ---- live playback control state, driven by player controls + events -
    isPaused    = $state(false);
    currentTime = $state(0);
    volume      = $state(100);
    isMuted     = $state(false);
    speed       = $state(1);
    tracks      = $state<PlaybackTrack[]>([]);

    isBuffering  = $state(false);
    bufferedTime = $state(0);
    bufferedFraction = $derived(
        this.currentDuration > 0 ? Math.min(this.bufferedTime / this.currentDuration, 1) : 0
    );

    audioTracks = $derived(this.tracks.filter(t => t.track_type === "audio"));
    subtitleTracks = $derived(this.tracks.filter(t => t.track_type === "sub"));
    videoTracks = $derived(this.tracks.filter(t => t.track_type === "video"));

    isMappingError = $derived(!!this.error?.key?.includes("match"));

    /** The extension couldn't find (or link) this title: the user can pick the right entry. */
    isNoMatchError = $derived(
        !this.isTorrent && !!this.error?.key && NO_MATCH_KEYS.has(this.error.key)
    );
    showMatchDialog = $state(false);

    // ---- torrent playback ------------------------------------------------
    torrentSessionId = $state<string | null>(null);
    selectedTorrent  = $state<TorrentSearchResult | null>(null);
    showTorrentPicker = $state(false);

    // ---- internal state (not read by the UI) ------------------------------
    private currentLoadedCid = $state<string | null>(null);
    private currentLoadedEp  = $state<number | null>(null);
    private destroyed = false;

    /// Bumped by every `loadPlay()` so async work from a superseded load can tell.
    private loadToken = 0;
    /// Resolves once mpv exists; load_stream fails with not_initialized before that.
    private playerReady: Promise<unknown> = Promise.resolve();
    /// The load whose EOF was already acted on (one auto-advance per file).
    private eofHandledFor = -1;
    /// A torrent the user picked by hand; only valid for the current episode/extension.
    private forcedTorrent: TorrentSearchResult | null = null;
    /// Sessions of the previous file, kept alive until the next one has started so a
    /// pack switch reuses the loaded torrent instead of re-fetching its metadata.
    private retiredSessions: string[] = [];
    private nextPrefetchedFor = -1;
    /// Set while a broken stream is being reloaded, until it plays past where it broke.
    private recovery: { position: number; attempts: number; waiting: boolean } | null = null;
    /// What was selected when the stream broke, to select it again.
    private tracksToRestore: { audio?: PlaybackTrack; sub?: PlaybackTrack } | null = null;

    // reset on every load
    private durationFetchInFlight = false;
    private tracksFetchedThisLoad = false;
    private skippedChapterStarts = new Set<number>();

    // progress/list sync driven by player://* events
    private lastSyncTime   = 0;
    private lastSave: Promise<unknown> = Promise.resolve();
    /** What is open in mpv. The route may already be at another episode. */
    private playing: { cid: string; episode: number; extension?: string } | null = null;
    private hasUpdatedList = false;
    private unlistenFns: UnlistenFn[] = [];

    // config -> mpv property sync, each deduped independently
    /// The user changed it before mpv's value arrived.
    private volumeTouched = false;

    private appliedLangPrefs: string | null = null;
    private appliedVideoKey: string | null = null;
    private appliedSubStyleKey: string | null = null;

    isScrubbing = $state(false);

    constructor() {
        openPlayers++;
        invoke("lock_orientation", { orientation: "landscape" }).catch(() => {});
        invoke("enter_fullscreen").catch(() => {});

        // On mobile the mpv core boots itself off the native surface callback
        // (player_surface::android / ios on the Rust side), not off a frontend call.
        const os = getOsType();
        if (os !== "android" && os !== "ios") {
            this.playerReady = invoke("initialize_player").catch(() => {});
        }

        // Episode/content loading — reacts only to route params.
        $effect(() => {
            const { cid, epNumber } = this;
            if (cid && epNumber && (cid !== this.currentLoadedCid || epNumber !== this.currentLoadedEp)) {
                untrack(() => this.loadPageData(cid, epNumber));
            }
        });

        // Saved, finished or deleted while the player is open. The first list comes with the page.
        $effect(() => {
            if (downloads.version > 0) untrack(() => void this.refreshDownloads());
        });

        // Video pipeline + language preference sync — reacts only to
        // `appConfig.data.player` changing, not to playback progress.
        $effect(() => {
            const player = appConfig.data?.player;
            if (!player) return;
            untrack(() => this.applyVideoOptions(player));
            untrack(() => this.applyLangPreferences());
        });

        // Subtitle style sync — reacts only to `appConfig.data.subtitles`
        // changing, kept separate so a video-setting tweak doesn't
        // redundantly resend subtitle properties and vice versa.
        $effect(() => {
            const subs = appConfig.data?.subtitles;
            if (!subs) return;
            untrack(() => this.applySubtitleStyle(subs));
        });

        // Intro/outro auto-skip — the one effect that's *supposed* to run
        // on every position tick, since it needs the current time.
        $effect(() => {
            const skippable = this.currentSkippable;
            const player = appConfig.data?.player;

            if (skippable && player) {
                const shouldAutoSkip =
                    (skippable.type === "intro" && player.autoSkipIntro) ||
                    (skippable.type === "outro" && player.autoSkipOutro);

                if (shouldAutoSkip) {
                    untrack(() => this.executeSkip(skippable.chapter));
                }
            }
        });

        untrack(() => this.attachPlayerListeners());
    }

    private async attachPlayerListeners() {
        const register = async <T,>(event: string, handler: (payload: T) => void) => {
            const unlisten = await listen<T>(event, (e) => handler(e.payload));
            if (this.destroyed) unlisten();
            else this.unlistenFns.push(unlisten);
        };

        await Promise.all([
            register<number>("player://position", (p) => this.handlePlayerProgress(p)),
            register<number>("player://buffered", (p) => { this.bufferedTime = p; }),
            register<void>("player://eof", () => this.handleEof()),
            register<boolean>("player://pause-changed", (p) => { this.isPaused = p; }),
            register<string>("player://error", (p) => this.handlePlayerError(p)),
            register<boolean>("player://buffering", (p) => { this.isBuffering = p; }),
            register<void>("player://interrupted", () => { if (this.isStreamLoaded) void this.recover(); }),
            // OS media keys / media flyout
            register<void>("player://next", () => this.goToNext()),
            register<void>("player://previous", () => this.goToPrevious()),
        ]);
    }

    private handlePlayerError(raw: string) {
        console.error("Player error", raw);
        // Broke while playing, or a reload failed: try again before giving up.
        if (this.recovery?.waiting) return;
        if (this.recovery || (this.isStreamLoaded && this.currentTime > 0 && !this.isTorrent && !this.isSaved)) {
            void this.recover();
            return;
        }
        this.error = { key: "watch.stream_load_failed", message: raw };
        this.isLoadingPlay = false;
        this.isStreamLoaded = false;
    }

    /// Gets a fresh link from the extension and continues where the stream broke.
    private async recover() {
        const r = this.recovery ??= { position: 0, attempts: 0, waiting: false };
        r.position = this.currentTime || r.position || this.initialTime;
        // Without its external subtitles yet, "none selected" isn't the user's choice.
        if (this.tracks.length > 0 && (this.subtitleTracks.length > 0 || this.subtitles.length === 0)) {
            this.tracksToRestore = {
                audio: this.audioTracks.find(t => t.selected),
                sub: this.subtitleTracks.find(t => t.selected),
            };
        }

        const { cid, epNumber } = this;
        const token = ++this.loadToken;
        this.isStreamLoaded = false;

        if (r.attempts >= RECOVERY_DELAYS.length) {
            this.isLoadingPlay = false;
            this.error = { key: "watch.stream_load_failed" };
            await this.haltCurrentPlayback();
            return;
        }

        this.isLoadingPlay = true;
        r.waiting = true;
        await new Promise((resolve) => setTimeout(resolve, RECOVERY_DELAYS[r.attempts++]));
        r.waiting = false;
        if (token !== this.loadToken || cid !== this.cid || epNumber !== this.epNumber) return;
        await this.loadPlay(r.position);
    }

    /// Retry button: continues from where it broke, if it was playing.
    async retry() {
        const position = this.recovery?.position;
        if (!position) return this.loadPlay();
        this.recovery = { position, attempts: 0, waiting: false };
        await this.loadPlay(position);
    }

    private async restoreTracks() {
        const saved = this.tracksToRestore;
        if (!saved) return;
        const same = (a: PlaybackTrack) => (b: PlaybackTrack) => a.title === b.title && a.lang === b.lang;

        const audio = saved.audio && this.audioTracks.find(same(saved.audio));
        if (audio && !audio.selected) await this.setAudioTrack(audio.id);

        const sub = saved.sub && this.subtitleTracks.find(same(saved.sub));
        if (sub && !sub.selected) await this.setSubtitleTrack(sub.id);
        else if (!saved.sub && this.subtitleTracks.some(t => t.selected)) await this.setSubtitleTrack(null);
    }

    // ---- transport controls ---------------------------------------------

    async togglePlay() {
        try {
            this.isPaused = await invoke<boolean>("toggle_pause");
        } catch (e) {
            console.error("Failed to toggle pause", e);
        }
    }

    /** mpv outlives this page, and keeps its volume when the episode changes. Needs a ready player. */
    private async syncVolume() {
        try {
            const [volume, muted] = await Promise.all([
                invoke<number>("get_volume"),
                invoke<boolean>("get_muted"),
            ]);
            if (this.volumeTouched) return;
            this.volume = Math.round(volume);
            this.isMuted = muted;
        } catch (e) {
            console.error("Failed to read volume", e);
        }
    }

    async setVolume(volume: number) {
        this.volumeTouched = true;
        this.volume = volume;
        try {
            await invoke("set_volume", { volume });
            if (this.isMuted && volume > 0) {
                this.isMuted = false;
                await invoke("set_muted", { muted: false });
            }
        } catch (e) {
            console.error("Failed to set volume", e);
        }
    }

    async setSpeed(speed: number) {
        this.speed = speed;
        try {
            await invoke("set_speed", { speed });
        } catch (e) {
            console.error("Failed to set speed", e);
        }
    }

    /** Moves to the next/previous preset in SPEED_STEPS. */
    async stepSpeed(direction: 1 | -1) {
        const next = direction > 0
            ? SPEED_STEPS.find(s => s > this.speed)
            : [...SPEED_STEPS].reverse().find(s => s < this.speed);
        if (next !== undefined) await this.setSpeed(next);
    }

    /** Desktop: copies to clipboard + saves to Pictures/Hoshi. Mobile: opens the share sheet. */
    async takeScreenshot(withSubs: boolean): Promise<{ path: string; copied: boolean }> {
        const t = Math.floor(this.currentTime);
        const ep = String(this.epNumber).padStart(2, "0");
        const time = `${Math.floor(t / 60)}m${String(t % 60).padStart(2, "0")}s`;
        const name = `${this.animeTitle || "Hoshi"} - E${ep} - ${time}`;
        return invoke("take_screenshot", { subtitles: withSubs, name });
    }

    async toggleMute() {
        this.volumeTouched = true;
        this.isMuted = !this.isMuted;
        try {
            await invoke("set_muted", { muted: this.isMuted });
        } catch (e) {
            console.error("Failed to set muted", e);
        }
    }

    async seek(target: number, relative = false) {
        try {
            await invoke("seek", { target, relative });
        } catch (e) {
            console.error("Failed to seek", e);
        }
    }

    async seekRelative(deltaSeconds: number) {
        await this.seek(deltaSeconds, true);
    }

    private async refreshTracks() {
        const token = this.loadToken;
        try {
            const tracks = await invoke<PlaybackTrack[]>("get_tracks");
            if (token === this.loadToken) this.tracks = tracks;
        } catch (e) {
            console.error("Failed to fetch tracks", e);
            if (token === this.loadToken) this.tracks = [];
        }
    }

    /// Chapters embedded in the file (torrent releases, or any source that
    /// supplied none) only exist inside mpv, so read them back from it.
    /// Assumes a `get_chapters` command wrapping `PlaybackHandle::chapters()`.
    private async refreshEmbeddedChapters() {
        if (this.chapters.length > 0) return;
        const token = this.loadToken;
        try {
            const list = await invoke<{ index: number; title: string | null; time: number }[]>("get_chapters");
            if (token !== this.loadToken || list.length === 0) return;

            const duration = this.currentDuration > 0
                ? this.currentDuration
                : await invoke<number>("get_duration").catch(() => 0);
            if (token !== this.loadToken) return;

            this.chapters = list.map((c, i) => ({
                start: c.time,
                end: list[i + 1]?.time ?? Math.max(duration, c.time),
                title: c.title ?? "",
            }));
        } catch (e) {
            console.error("Failed to fetch embedded chapters", e);
        }
    }

    async setAudioTrack(id: number | null) {
        try {
            await invoke("set_audio_track", { id });
        } catch (e) {
            console.error("Failed to set audio track", e);
        }
        await this.refreshTracks();
    }

    async setVideoTrack(id: number) {
        try {
            await invoke("set_video_track", { id });
        } catch (e) {
            console.error("Failed to set video track", e);
        }
        await this.refreshTracks();
    }

    async setSubtitleTrack(id: number | null) {
        try {
            await invoke("set_subtitle_track", { id });
        } catch (e) {
            console.error("Failed to set subtitle track", e);
        }
        await this.refreshTracks();
    }

    /// Switches server within the current extension — triggers a fresh
    /// `loadPlay()` since a different server means a different stream.
    async selectServer(server: string) {
        if (server === this.selectedServer) return;
        this.selectedServer = server;
        this.rememberStreamChoice();
        await this.loadPlay();
    }

    async toggleDub() {
        if (!this.supportsDub) return;
        this.isDub = !this.isDub;
        this.rememberStreamChoice();
        await this.loadPlay();
    }

    private rememberStreamChoice() {
        if (!this.selectedExtension) return;
        lastStreamChoice = {
            cid: this.cid, extension: this.selectedExtension, server: this.selectedServer, isDub: this.isDub,
        };
    }

    private handlePlayerProgress(currentTime: number) {
        // While a new stream is still resolving/opening, mpv can keep
        // reporting ticks from the previous file. Using them would grab the
        // old file's duration/tracks and save its progress under the new
        // episode, so ignore everything until load_stream has returned.
        if (!this.isStreamLoaded) return;

        this.currentTime = currentTime;
        if (this.recovery && currentTime > this.recovery.position + 15) this.recovery = null;

        // The first tick means mpv has opened the file, so its tracks and
        // chapters are known. Don't tie this to duration: it can stay
        // unavailable for a while on streamed files.
        if (!this.tracksFetchedThisLoad) {
            this.tracksFetchedThisLoad = true;
            void this.refreshTracks()
                .then(() => this.restoreTracks())
                .then(() => this.refreshEmbeddedChapters());
        }

        // duration is unavailable (mpv error -10, PROPERTY_UNAVAILABLE)
        // until mpv has actually opened and started decoding the file
        if (this.currentDuration <= 0 && !this.durationFetchInFlight) {
            this.durationFetchInFlight = true;
            const token = this.loadToken;
            invoke<number>("get_duration")
                .then((d) => { if (token === this.loadToken) this.currentDuration = d; })
                .catch(() => {})
                .finally(() => { this.durationFetchInFlight = false; });
        }

        if (!appConfig.data) return;
        const duration = this.currentDuration;

        if (Math.abs(currentTime - this.lastSyncTime) >= 10 || (this.lastSyncTime === 0 && currentTime > 2)) {
            this.saveProgress();
        }

        if (this.nextPrefetchedFor !== this.loadToken && duration > 0 && currentTime / duration >= NEXT_PREFETCH_AT && this.hasNext) {
            this.nextPrefetchedFor = this.loadToken;
            void this.prefetchNextEpisode();
        }

        if (duration > 0 && currentTime / duration >= 0.8) this.updateList();
    }

    private updateList() {
        if (this.hasUpdatedList || !appConfig.data?.content.autoUpdateProgress) return;
        this.hasUpdatedList = true;
        listStore
            .autoUpdateProgress(this.cid, this.epNumber, this.totalEpisodes)
            .catch((e) => console.error("List sync failed", e));
    }

    /** `ended`: it played to the end, whatever the last tick said. */
    private saveProgress(ended = false) {
        const { playing, currentTime, currentDuration: duration } = this;
        if (!playing) return;
        this.lastSyncTime = currentTime;
        this.lastSave = progressApi.updateAnimeProgress({
            ...playing,
            timestampSeconds: Math.floor(ended && duration > 0 ? duration : currentTime),
            episodeDurationSeconds: duration > 0 ? Math.floor(duration) : undefined,
            completed: duration > 0 && (ended || currentTime / duration >= ENDED_AT),
        }).catch(() => {});
    }

    /** Saves are seconds apart: the last one before closing or changing episode. */
    private saveLastProgress() {
        if (this.isStreamLoaded && this.currentTime > 2 && this.currentTime !== this.lastSyncTime) this.saveProgress();
        this.playing = null;
    }

    private streamOpts(): { server?: string; category?: string } {
        const opts: { server?: string; category?: string } = {};
        if (this.selectedServer) opts.server = this.selectedServer;
        if (this.supportsDub && this.isDub) opts.category = "dub";
        return opts;
    }

    /// Near the end of an episode: resolve the next one's stream (play_content caches it
    /// in the backend, same server/category), or for a torrent pack, start fetching the
    /// next file from the same torrent.
    private async prefetchNextEpisode() {
        const next = this.epNumber + 1;
        if (this.isSaved || this.savedNumbers.includes(next)) return;
        if (this.isTorrent) {
            if (!this.torrentSessionId) return;
            await torrentApi.prefetchEpisode(this.torrentSessionId, this.cid, next).catch(() => false);
            return;
        }
        if (!this.selectedExtension) return;
        await contentApi.play(this.cid, this.selectedExtension, next, this.streamOpts()).catch(() => {});
    }

    private handleEof() {
        if (!this.isStreamLoaded || this.eofHandledFor === this.loadToken) return;
        this.eofHandledFor = this.loadToken;
        // Skipping the ending can get here without a tick in between.
        this.saveProgress(true);
        this.updateList();
        if (appConfig.data?.player.autoplayNextEpisode) this.goToNext();
    }

    private async applyLangPreferences() {
        const player = appConfig.data?.player;
        if (!player) return;
        const key = `${player.preferredSubLang}|${player.preferredDubLang}`;
        if (key === this.appliedLangPrefs) return;
        this.appliedLangPrefs = key;

        try {
            await invoke("set_lang_preferences", {
                subLang: player.preferredSubLang || undefined,
                dubLang: player.preferredDubLang || undefined,
            });
        } catch (e) {
            console.error("Failed to set lang preferences", e);
        }
    }

    private async applyVideoOptions(player: PlayerConfig) {
        const key = JSON.stringify([
            player.hwdec, player.scaleAlgorithm, player.interpolation, player.deband,
            player.anime4kMode, player.anime4kTier, player.videoFit, player.lowPower,
        ]);
        if (key === this.appliedVideoKey) return;
        this.appliedVideoKey = key;

        const low = player.lowPower;
        const scale = low ? "bilinear" : player.scaleAlgorithm;
        // mpv's "fast" profile, or its defaults. With all of it off mpv uses its simplest renderer.
        const renderOptions = [
            ["dscale", low ? "bilinear" : "hermite"],
            ["dither", low ? "no" : "fruit"],
            ["correct-downscaling", low ? "no" : "yes"],
            ["linear-downscaling", low ? "no" : "yes"],
            ["sigmoid-upscaling", low ? "no" : "yes"],
            ["hdr-compute-peak", low ? "no" : "auto"],
        ];

        try {
            await invoke("set_player_options", {
                options: [
                    ["hwdec", player.hwdec],
                    ["scale", scale],
                    ["cscale", scale],
                    ["keepaspect", player.videoFit === "fill" ? "no" : "yes"],
                    ["panscan", player.videoFit === "cover" ? "1" : "0"],
                    ["interpolation", player.interpolation && !low ? "yes" : "no"],
                    ["deband", player.deband && !low ? "yes" : "no"],
                    ["anime4kMode", player.anime4kMode],
                    ["anime4kTier", low ? "off" : player.anime4kTier],
                    ...renderOptions,
                ],
            });
        } catch (e) {
            console.error("Failed to apply video options", e);
        }
    }

    private async applySubtitleStyle(subs: SubtitleConfig) {
        const key = JSON.stringify(subs);
        if (key === this.appliedSubStyleKey) return;
        this.appliedSubStyleKey = key;

        try {
            await invoke("set_player_options", {
                options: [
                    ["sub-font", subs.font],
                    ["sub-font-size", String(subs.fontSize)],
                    ["sub-color", subs.color],
                    ["sub-border-color", subs.borderColor],
                    ["sub-border-size", String(subs.borderSize)],
                    ["sub-back-color", subs.backgroundColor ?? "#00000000"],
                    ["sub-shadow-color", subs.shadowColor],
                    ["sub-shadow-offset", String(subs.shadowOffset)],
                    ["sub-pos", String(subs.position)],
                    ["sub-scale", String(subs.scale)],
                    ["sub-justify", subs.justify],
                    ["sub-delay", String(subs.delay)],
                    ["sub-ass-override", subs.forceStyle ? "force" : "no"],
                    ["sub-filter-sdh", subs.sdhFilter ? "yes" : "no"],
                    ["sub-filter-sdh-harder", subs.sdhFilterHarder ? "yes" : "no"],
                ],
            });
        } catch (e) {
            console.error("Failed to apply subtitle style", e);
        }
    }

    goToNext() {
        if (this.nextEpisode !== null) this.goToEpisode(this.nextEpisode);
    }

    goToPrevious() {
        if (this.prevEpisode !== null) this.goToEpisode(this.prevEpisode);
    }

    goToEpisode(episode: number) {
        if (!Number.isFinite(episode) || episode < 1) return;
        if (this.totalEpisodes > 0 && episode > this.episodeCount) return;
        if (episode === this.epNumber) return;

        const segments = page.url.pathname.split("/");
        segments[segments.length - 1] = String(episode);
        goto(segments.join("/") + (this.savedOnly ? "?source=downloaded" : ""));
    }

    /** After a manual match: refresh the content (new extension source) and retry this episode. */
    async onMatched() {
        this.showMatchDialog = false;
        try {
            this.animeData = await contentApi.get_by_cid(this.cid);
        } catch (e) {
            console.error("Failed to refresh content after match", e);
        }
        await this.loadPlay();
    }

    async loadPageData(targetCid: string, targetEp: number) {
        try {
            this.forcedTorrent = null;
            this.currentLoadedEp = targetEp;
            if (!this.animeData && lastContent?.content.cid === targetCid) {
                this.animeData = lastContent;
                this.updateEpisodeTitle(targetEp);
            }
            const stale = () => this.cid !== targetCid || this.epNumber !== targetEp;

            if (!extensionsStore.initialized) {
                await extensionsStore.load();
            }

            this.downloadItems = await downloadsApi.getTitle(targetCid).catch(() => []);
            if (stale()) return;

            if (!this.savedVideo && extensionsStore.anime.length + extensionsStore.torrent.length === 0) {
                this.currentLoadedCid = targetCid;
                this.extensions = [];
                this.error = { key: "watch.no_extensions" };
                this.isLoadingMeta = false;
                this.isLoadingPlay = false;
                return;
            }

            if (targetCid !== this.currentLoadedCid) {
                this.isLoadingMeta = true;
                const contentRes = await contentApi.get_by_cid(targetCid);
                if (stale()) return;
                this.animeData = lastContent = contentRes;
                this.updateEpisodeTitle(targetEp);

                this.extensions = [...extensionsStore.anime, ...extensionsStore.torrent];
                this.currentLoadedCid = targetCid;
                if (this.savedVideo) await this.selectExtension(DOWNLOADED);
                else await this.selectUsualSource();
                if (stale()) return;

                this.isLoadingMeta = false;
            } else {
                this.updateEpisodeTitle(targetEp);
                if (this.savedVideo) await this.selectExtension(DOWNLOADED);
                else if (this.isSaved) await this.selectUsualSource();
                else await this.loadPlay();
            }

        } catch (e: any) {
            console.error("Error in loadPageData:", e);
            this.error = e.key ? e : { key: "error.system.unknown", message: e.message };
            this.isLoadingMeta = false;
        }
    }

    /** The source this show was last watched with, or the best one for it. */
    private async selectUsualSource() {
        const { cid, epNumber } = this;
        const lastExtension = await progressApi.getContentProgress(cid)
            .then(r => r.lastExtension ?? null)
            .catch(() => null);
        if (this.destroyed || cid !== this.cid || epNumber !== this.epNumber) return;
        const ext = defaultSource(this.extensionSources, this.animeData, lastExtension);
        if (ext) {
            await this.selectExtension(ext);
        } else {
            this.error = { key: this.extensions.length ? "watch.no_matching_sources" : "watch.no_extensions" };
            this.isLoadingPlay = false;
        }
    }

    private async refreshDownloads() {
        const cid = this.cid;
        const items = await downloadsApi.getTitle(cid).catch(() => null);
        if (items && cid === this.cid) this.downloadItems = items;
    }

    /** Keeps the episode being streamed: the same torrent finishes downloading it. */
    async saveEpisode() {
        if (!this.torrentSessionId || !this.selectedExtension) return;
        const title = episodeTitles(this.animeData).get(this.epNumber) ?? "";
        await downloads.saveWatched(this.cid, this.selectedExtension, this.torrentSessionId, this.epNumber, title);
    }

    private updateEpisodeTitle(ep: number) {
        const unit = this.animeData?.contentUnits?.find((u: any) => u.unitNumber === ep);

        const isGenericTitle = unit?.title?.trim().toLowerCase() === `episode ${ep}`;

        this.episodeTitle = (unit?.title && !isGenericTitle)
            ? i18n.t("watch.episode_with_title", { num: ep, title: unit.title })
            : i18n.t("watch.episode_number", { num: ep });
    }

    /// Drops the selected extension's link to this entry (e.g. a wrong match)
    /// and moves to the next default source.
    async unlinkSelectedExtension() {
        const ext = this.selectedExtension;
        if (!ext || !this.canUnlinkSelected) return;
        try {
            this.animeData = await contentApi.deleteExtensionMapping(this.cid, ext);
        } catch (e: any) {
            this.error = e.key ? e : { key: "error.system.unknown" };
            return;
        }
        const next = defaultSource(this.extensionSources.filter(i => i.value !== ext), this.animeData, null) ?? ext;
        await this.selectExtension(next);
    }

    async selectExtension(ext: string) {
        this.forcedTorrent = null;
        this.selectedExtension = ext;
        this.servers = [];
        this.supportsDub = false;
        this.selectedServer = null;
        this.isDub = false;

        if (!this.isTorrent && !this.isSaved) {
            try {
                const s = await extensionsApi.getSettings(ext);
                // a newer selection (e.g. a torrent extension) took over
                // while this request was in flight; don't apply stale servers
                if (this.selectedExtension !== ext) return;
                this.servers = s.episodeServers ?? [];
                this.supportsDub = s.supportsDub ?? false;
                const kept = lastStreamChoice?.cid === this.cid && lastStreamChoice.extension === ext ? lastStreamChoice : null;
                this.selectedServer = this.servers.find(server => server === kept?.server) ?? this.servers[0] ?? null;
                this.isDub = this.supportsDub && !!kept?.isDub;
            } catch {}
        }

        await this.loadPlay();
        await this.refreshLinksAfterPlay(ext);
    }

    /// Playing through an unlinked extension links it in the core; refetch so
    /// the source list marks it (and offers unlinking) without a reload.
    private async refreshLinksAfterPlay(ext: string) {
        if (this.isTorrent || this.isSaved || !this.isStreamLoaded || this.selectedExtension !== ext) return;
        if (this.animeData?.extensionSources?.some(s => s.extensionName === ext)) return;
        const cid = this.cid;
        try {
            const fresh = await contentApi.get_by_cid(cid);
            if (this.cid === cid) this.animeData = fresh;
        } catch {}
    }

    private async resolveStream(token: number, refresh: boolean): Promise<ResolvedStream | null> {
        if (this.isTorrent) return this.resolveTorrentStream(token);
        if (!this.isSaved) return this.resolveAnimeStream(refresh);
        if (!this.savedVideo) throw { key: "error.download.video_missing" } as CoreError;
        return { url: savedVideoUrl(this.savedVideo), headers: {}, subtitles: [], chapters: [] };
    }

    private async resolveAnimeStream(refresh = false): Promise<ResolvedStream> {
        const res = await contentApi.play(this.cid, this.selectedExtension!, this.epNumber, { ...this.streamOpts(), refresh });
        if (res.type?.toLowerCase() !== "video") throw { key: "watch.no_stream" } as CoreError;

        const data = res.data as unknown as PlayVideoData;
        return {
            url: data.source.url,
            headers: data.headers ?? {},
            subtitles: (data.source.subtitles ?? []).map((s): SubtitleSource => {
                const { lang, variant } = parseSubtitleLabel(s.language ?? "");
                return { url: s.url, title: s.language, lang, variant, isDefault: !!s.is_default };
            }),
            chapters: data.source.chapters ?? [],
        };
    }

    private async pickTorrent(): Promise<TorrentSearchResult> {
        const cid = this.animeData?.content.cid;
        if (!cid) throw { key: "watch.no_metadata_for_query" } as CoreError;

        const picked = await torrentApi.autoSelect(this.selectedExtension!, cid, this.epNumber);
        if (!picked) throw { key: "watch.no_torrent_match" } as CoreError;
        return picked;
    }

    private async resolveTorrentStream(token: number): Promise<ResolvedStream | null> {
        const ext = this.selectedExtension!;
        let torrent = this.forcedTorrent;
        let info: Awaited<ReturnType<typeof torrentApi.startStream>> | null = null;

        // What played this episode before, or a pack used for the show: beats a new search.
        // A pack only counts if it really holds this episode (packOnly).
        if (!torrent) {
            const saved = await torrentApi.getChoice(ext, this.cid, this.epNumber).catch(() => null);
            if (saved) {
                const candidate: TorrentSearchResult = { id: saved.torrentId, title: saved.title, magnet: saved.magnet };
                info = await torrentApi
                    .startStream(ext, candidate.id, this.cid, this.epNumber, candidate.magnet, !saved.exact, candidate.title)
                    .catch(() => null);
                if (info) torrent = candidate;
            }
        }

        torrent ??= await this.pickTorrent();

        // Debrid results are already a playable link: no torrent session.
        if (!info && torrent.url && !torrent.magnet) {
            return { url: torrent.url, headers: {}, subtitles: [], chapters: [], torrent };
        }

        info ??= await torrentApi.startStream(ext, torrent.id, this.cid, this.epNumber, torrent.magnet, false, torrent.title);

        if (token !== this.loadToken) {
            void this.stopTorrentSession(info.sessionId);
            return null;
        }

        return {
            url: info.url,
            headers: {},
            subtitles: [],
            chapters: [],
            torrentSessionId: info.sessionId,
            torrent,
        };
    }

    private async stopTorrentSession(sessionId: string) {
        await torrentApi.stopStream(sessionId).catch(() => {});
    }

    async chooseTorrent(torrent: TorrentSearchResult) {
        this.forcedTorrent = torrent;
        await this.loadPlay();
    }

    /// What the manual picker's search box starts with.
    torrentSearchQuery(): string {
        return torrentQuery(this.animeData, this.epNumber);
    }

    // ---- loading a stream ---------------------------------------------------

    private resetPlaybackState() {
        this.saveLastProgress();
        this.isLoadingPlay = true;
        this.isStreamLoaded = false;
        this.error = null;
        this.subtitles = [];
        this.chapters = [];
        this.currentDuration = 0;
        this.durationFetchInFlight = false;
        this.tracksFetchedThisLoad = false;
        this.currentTime = 0;
        this.tracks = [];
        this.bufferedTime = 0;
        this.lastSyncTime = 0;
        this.hasUpdatedList = false;
        this.skippedChapterStarts = new Set();
        this.selectedTorrent = null;
    }

    private async fetchResumeTime(): Promise<number> {
        if (!appConfig.data?.player.resumeFromLastPos) return 0;
        try {
            await this.lastSave;
            const res = await progressApi.getContentProgress(this.cid);
            const prog = res.animeProgress.find((p: any) => p.episode === this.epNumber);
            if (!prog) return 0;
            // A finished episode left near its end starts over; one being watched again goes on.
            const length = prog.episodeDurationSeconds ?? 0;
            const ended = prog.completed && (length <= 0 || prog.timestampSeconds / length >= ENDED_AT);
            return ended ? 0 : prog.timestampSeconds;
        } catch {
            return 0;
        }
    }

    private buildNowPlaying(): NowPlaying {
        const meta = primaryMetadata(this.animeData, appConfig.data?.content?.preferredMetadataProvider);
        return {
            cid: this.cid,
            episode: this.epNumber,
            title: this.animeTitle,
            episodeTitle: this.episodeTitle,
            coverImage: meta?.coverImage ?? null,
            nsfw: this.animeData?.content?.nsfw ?? false,
            totalEpisodes: this.totalEpisodes,
        };
    }

    /// Core flow: get the resume position, ask the extension for a source,
    /// then hand url + headers + subtitles + chapters + start position to
    /// mpv in one `load_stream` call. `resumeAt` reloads a broken stream (see `recover`).
    async loadPlay(resumeAt?: number) {
        if (!this.selectedExtension) return;
        const recovering = resumeAt !== undefined;
        if (!recovering) {
            this.recovery = null;
            this.tracksToRestore = null;
        }

        this.resetPlaybackState();
        const token = ++this.loadToken;

        await this.playerReady;
        if (token !== this.loadToken) return;

        // Stop the old file now, not when the new one is ready.
        await this.haltCurrentPlayback();
        if (token !== this.loadToken) return;

        try {
            const initialTime = resumeAt ?? await this.fetchResumeTime();
            this.initialTime = initialTime;

            const stream = await this.resolveStream(token, recovering);

            if (!stream || token !== this.loadToken) return;

            this.torrentSessionId = stream.torrentSessionId ?? null;
            this.selectedTorrent = stream.torrent ?? null;
            this.subtitles = stream.subtitles;
            this.chapters = stream.chapters;

            await invoke("wait_for_player_ready").catch(() => {});
            if (token !== this.loadToken) return;
            await this.syncVolume();
            if (token !== this.loadToken) return;
            // mpv keeps speed across files; each episode starts at normal speed.
            if (!recovering) await this.setSpeed(1);
            if (token !== this.loadToken) return;
            await invoke("load_stream", {
                url: stream.url,
                headers: this.toHeaderList(stream.headers),
                subtitles: this.subtitles,
                chapters: this.chapters,
                startPosition: initialTime > 0 ? initialTime : undefined,
                nowPlaying: this.buildNowPlaying(),
            });
            // A newer load started while mpv was opening this one; it owns the player now.
            // If the page was left instead, destroy()'s stop may have reached mpv first.
            if (token !== this.loadToken) {
                if (this.destroyed) invoke("stop_playback").catch(() => {});
                return;
            }

            this.playing = {
                cid: this.cid,
                episode: this.epNumber,
                // Watching the saved copy doesn't change which source the show uses.
                extension: this.isSaved ? undefined : this.selectedExtension ?? undefined,
            };
            this.isStreamLoaded = true;
            await this.refreshTracks();
            if (this.tracksToRestore) return; // done on the first tick

            const preferredId = this.pickPreferredSubtitleTrack();
            if (preferredId !== null) await this.setSubtitleTrack(preferredId);
        } catch (e: any) {
            console.error("loadPlay failed", e);
            if (token !== this.loadToken) return;
            if (recovering && !this.isTorrent && !this.isSaved) {
                void this.recover();
                return;
            }
            // The file was deleted from outside the app.
            if (this.isSaved && e?.key === "error.download.video_missing") {
                toast.error(i18n.t(e.key));
                await this.refreshDownloads();
                if (token === this.loadToken) await this.selectUsualSource();
                return;
            }
            this.error = e?.key ? e : { key: "error.system.unknown" };

            if (this.isTorrent && (e?.key === "watch.no_torrent_match" || this.isMappingError)) {
                this.showTorrentPicker = true;
            } else if (this.isNoMatchError) {
                this.showMatchDialog = true;
            }
        } finally {
            if (token === this.loadToken) this.isLoadingPlay = false;
            this.releaseRetiredSessions();
        }
    }

    private releaseRetiredSessions() {
        const sessions = this.retiredSessions;
        this.retiredSessions = [];
        for (const id of sessions) void this.stopTorrentSession(id);
    }

    // ---- intro/outro skipping ----------------------------------------------

    currentSkippable = $derived.by(() => {
        const time = this.currentTime;
        for (const chapter of this.chapters) {
            if (time < chapter.start || time >= chapter.end) continue;
            if (this.skippedChapterStarts.has(chapter.start)) continue;

            const label = chapter.title.toLowerCase();
            const isIntro = /intro|opening|^op\b/.test(label);
            const isOutro = /outro|ending|^ed\b/.test(label);

            if (isIntro) return { chapter, type: "intro" as const };
            if (isOutro) return { chapter, type: "outro" as const };
        }
        return null;
    });

    manualSkipChapter = $derived.by(() => {
        const skippable = this.currentSkippable;
        const player = appConfig.data?.player;
        if (!skippable || !player) return null;

        if (skippable.type === "intro" && !player.autoSkipIntro) return skippable.chapter;
        if (skippable.type === "outro" && !player.autoSkipOutro) return skippable.chapter;

        return null;
    });

    executeSkip(chapter: EpisodeChapter | null) {
        if (chapter == null) return;
        this.skippedChapterStarts.add(chapter.start);
        this.seek(chapter.end, false);
    }

    private toHeaderList(headers: Record<string, string>): { key: string; value: string }[] {
        return Object.entries(headers)
            .filter(([, value]) => !!value)
            .map(([key, value]) => ({ key, value }));
    }

    destroy() {
        if (this.destroyed) return;
        this.destroyed = true;
        this.saveLastProgress();
        this.loadToken++;

        for (const unlisten of this.unlistenFns) unlisten();
        this.unlistenFns = [];

        const sessionId = this.torrentSessionId;
        this.torrentSessionId = null;
        this.releaseRetiredSessions();

        if (--openPlayers === 0) {
            invoke("unlock_orientation").catch(() => {});
            invoke("exit_fullscreen").catch(() => {});
            invoke("clear_activity").catch(() => {});
        }
        invoke("stop_playback")
            .catch(() => {})
            .finally(() => { if (sessionId) void this.stopTorrentSession(sessionId); });
    }

    private pickPreferredSubtitleTrack(): number | null {
        const prefs = (appConfig.data?.player.preferredSubLang ?? "")
            .split(",").map(s => s.trim().toLowerCase()).filter(Boolean);

        const findTrackId = (source: SubtitleSource) =>
            this.subtitleTracks.find(t => t.title === source.title)?.id ?? null;

        for (const pref of prefs) {
            const match = this.subtitles.find(s => s.lang === pref && !s.variant);
            if (match) {
                const id = findTrackId(match);
                if (id !== null) return id;
            }
        }
        const def = this.subtitles.find(s => s.isDefault);
        if (def) return findTrackId(def);

        return null;
    }

    /// Silences mpv and releases the previous torrent session.
    private async haltCurrentPlayback() {
        const sessionId = this.torrentSessionId;
        this.torrentSessionId = null;

        await invoke("stop_playback").catch(() => {});

        // Released once the next file has started (see releaseRetiredSessions).
        if (sessionId) this.retiredSessions.push(sessionId);
    }

}

/** From here on an episode counts as watched. */
const ENDED_AT = 0.9;

/** Where in an episode the next one is prepared (stream resolved / torrent file prefetched). */
const NEXT_PREFETCH_AT = 0.85;

export interface SubtitleSource {
    url: string;
    title?: string;
    lang: string | null;
    variant: "forced" | "songs" | "sdh" | null;
    isDefault: boolean;
}

const LANGUAGE_NAME_TO_CODE: Record<string, string> = {
    english: "en",
    spanish: "es",
    "latin american spanish": "es-419",
    japanese: "ja",
    portuguese: "pt",
    "brazilian portuguese": "pt-br",
    french: "fr",
    german: "de",
    italian: "it",
};

function parseSubtitleLabel(raw: string): { lang: string | null; variant: SubtitleSource["variant"] } {
    const [namePart, ...rest] = raw.split(" - ");
    const modifier = rest.join(" - ").trim().toLowerCase();

    let variant: SubtitleSource["variant"] = null;
    if (modifier.includes("forced")) variant = "forced";
    else if (modifier.includes("song")) variant = "songs";
    else if (modifier.includes("sdh") || modifier.includes("hearing")) variant = "sdh";

    return { lang: LANGUAGE_NAME_TO_CODE[namePart.trim().toLowerCase()] ?? null, variant };
}
