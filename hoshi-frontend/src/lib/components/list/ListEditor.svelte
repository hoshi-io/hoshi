<script lang="ts">
    import * as Dialog from "@/components/ui/dialog";
    import { Input } from "@/components/ui/input";
    import { Label } from "@/components/ui/label";
    import { Button } from "@/components/ui/button";
    import * as Popover from "@/components/ui/popover";
    import { Calendar } from "@/components/ui/calendar";
    import { Textarea } from "@/components/ui/textarea";
    import { Checkbox } from "@/components/ui/checkbox";
    import { listApi } from "@/api/list/list";
    import type { EnrichedListEntry, EntrySource, ListEntryChange, ListStatus, UpsertEntryBody } from "@/api/list/types";
    import { toast } from "svelte-sonner";
    import Trash2 from 'phosphor-svelte/lib/TrashIcon';
    import Save from 'phosphor-svelte/lib/FloppyDiskIcon';
    import Star from 'phosphor-svelte/lib/StarIcon';
    import CheckCircle from 'phosphor-svelte/lib/CheckCircleIcon';
    import CalendarIcon from 'phosphor-svelte/lib/CalendarBlankIcon';
    import Clock from 'phosphor-svelte/lib/ClockIcon';
    import GitMerge from 'phosphor-svelte/lib/GitMergeIcon';
    import AlertTriangle from 'phosphor-svelte/lib/WarningIcon';
    import { Spinner } from "@/components/ui/spinner";
    import { onMount, untrack } from "svelte";
    import {
        CalendarDate,
        DateFormatter,
        getLocalTimeZone,
        parseDate
    } from "@internationalized/date";
    import { cn } from "@/utils/cn";
    import { i18n } from "@/stores/i18n.svelte.js";
    import type { CoreError } from "@/api/client";

    import { listStore } from "@/app/list.svelte.js";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";
    import SmartImage from "@/components/common/SmartImage.svelte";
    import {appConfig} from "@/stores/config.svelte.js";
    import type {ScoreFormat} from "@/api/config/types";
    import { layoutState } from "@/stores/layout.svelte.js";
    import TvDialog from "@/tv/components/TvDialog.svelte";
    import TvChoice from "@/tv/components/TvChoice.svelte";
    import TvSegmented from "@/tv/components/TvSegmented.svelte";
    import TvSlider from "@/tv/components/TvSlider.svelte";
    import TvSwitch from "@/tv/components/TvSwitch.svelte";
    import TvSettingRow from "@/tv/components/TvSettingRow.svelte";
    import TvStepper from "@/tv/components/TvStepper.svelte";

    let {
        open = $bindable(false),
        cid,
        title = i18n.t('list.modal.default_title'),
        contentType = "anime",
        coverImage = "",
        headers
    }: {
        open: boolean;
        cid: string;
        title?: string;
        contentType?: string;
        coverImage?: string;
        headers?: any
    } = $props();

    const TRACKER_META: Record<string, { icon: string; label: string }> = {
        anilist:     { icon: "https://anilist.co/img/icons/favicon-32x32.png",         label: "AniList" },
        myanimelist: { icon: "https://myanimelist.net/favicon.ico",                    label: "MyAnimeList" },
        mal:         { icon: "https://myanimelist.net/favicon.ico",                    label: "MAL" },
        kitsu:       { icon: "https://kitsu.app/favicon.ico",                          label: "Kitsu" },
        simkl:       { icon: "https://simkl.com/favicon.ico",                          label: "Simkl" },
    };

    let scoreFormat = $derived(appConfig.data?.content?.scoreFormat ?? 'point10' as ScoreFormat);

    // Convert 0-10 stored score → display value for the input
    function toDisplayScore(raw: number | string): number | string {
        if (raw === "" || raw === null || raw === undefined) return "";
        const n = typeof raw === "string" ? parseFloat(raw) : raw;
        if (isNaN(n)) return "";
        switch (scoreFormat) {
            case 'point100':      return Math.round(n * 10);
            case 'point5Stars':   return Math.round(n / 2);
            case 'point10Decimal': return n;
            case 'point10':
            default:              return Math.round(n);
        }
    }

    // Convert display value → 0-10 for backend
    function toStoredScore(display: number | string): number | undefined {
        if (display === "" || display === null || display === undefined) return undefined;
        const n = typeof display === "string" ? parseFloat(display) : display;
        if (isNaN(n)) return undefined;
        switch (scoreFormat) {
            case 'point100':      return n / 10;
            case 'point5Stars':   return n * 2;
            case 'point10Decimal':
            case 'point10':
            default:              return n;
        }
    }

    function scoreMax(): number {
        switch (scoreFormat) {
            case 'point100':    return 100;
            case 'point5Stars': return 5;
            default:            return 10;
        }
    }

    function scoreStep(): number {
        return scoreFormat === 'point10Decimal' ? 0.1 : 1;
    }

    function trackerIcon(tracker: string): string {
        return TRACKER_META[tracker.toLowerCase()]?.icon ?? "";
    }
    function trackerLabel(tracker: string): string {
        return TRACKER_META[tracker.toLowerCase()]?.label ?? tracker;
    }

    const df = $derived(new DateFormatter(i18n.locale === 'es' ? 'es-ES' : 'en-US', { dateStyle: "long" }));

    let loading = $state(true);
    /** The dialog opens with the entry already loaded, so it doesn't change size on the way in. */
    let ready = $state(false);
    let submitting = $state(false);
    let isNew = $state(true);
    let totalUnits = $state<number | null>(null);

    let status = $state<ListStatus>("PLANNING");
    let progress = $state<number>(0);
    let score = $state<number | string>("");
    /** The score as loaded: the display format rounds, so an untouched one is saved back as it was. */
    let loadedScore: { shown: string; stored: number | null } | null = null;
    let repeatCount = $state<number>(0);
    let notes = $state<string>("");
    let isPrivate = $state<boolean>(false);

    let startValue = $state<CalendarDate | undefined>();
    let endValue = $state<CalendarDate | undefined>();
    let deleteDialogOpen = $state(false);

    // sources & history
    let sources = $state<EntrySource[]>([]);
    let history = $state<ListEntryChange[]>([]);
    let historyLoading = $state(false);
    let showHistory = $state(false);
    let showSources = $state(false);

    let isTouchDevice = $state(false);

    onMount(() => {
        isTouchDevice = window.matchMedia('(pointer: coarse)').matches;
    });

    function handleStartNativeChange(e: Event) {
        const val = (e.currentTarget as HTMLInputElement).value;
        startValue = val ? parseDate(val) : undefined;
    }

    function handleEndNativeChange(e: Event) {
        const val = (e.currentTarget as HTMLInputElement).value;
        endValue = val ? parseDate(val) : undefined;
    }

    let isAnime = $derived(contentType === "anime");
    let progressLabel = $derived(isAnime ? i18n.t('list.modal.episodes') : i18n.t('list.modal.chapters'));

    // Room for the longest translations; on phones the table scrolls sideways instead of overlapping.
    const COMPARE_LABEL_W = 130;
    const COMPARE_COL_W = 120;
    const compareColumns = $derived(`grid-template-columns: ${COMPARE_LABEL_W}px repeat(${sources.length + 1}, minmax(0, 1fr))`);

    const COMPARE_FIELDS: { key: keyof EntrySource; label: string }[] = $derived([
        { key: "status",      label: i18n.t('list.modal.status') },
        { key: "progress",    label: i18n.t('list.badge_progress') },
        { key: "score",       label: i18n.t('list.modal.score') },
        { key: "startDate",   label: i18n.t('list.modal.start_date') },
        { key: "endDate",     label: i18n.t('list.modal.end_date') },
        { key: "repeatCount", label: i18n.t(isAnime ? 'list.modal.times_rewatched' : 'list.modal.times_reread') },
    ]);

    let statusOptions = $derived([
        { value: "CURRENT",   label: isAnime ? i18n.t('list.modal.watching') : i18n.t('list.modal.reading') },
        { value: "COMPLETED", label: i18n.t('list.completed') },
        { value: "PLANNING",  label: i18n.t('list.planning') },
        { value: "PAUSED",    label: i18n.t('list.paused') },
        { value: "DROPPED",   label: i18n.t('list.dropped') },
        { value: "REPEATING", label: i18n.t('list.repeating') }
    ]);

    const statusLabel = (value: string) =>
        statusOptions.find(o => o.value === value.toUpperCase())?.label ?? value.toLowerCase();

    // Whether any field differs between remotes — used to show conflict indicator
    let hasConflicts = $derived(
        sources.length > 1 && COMPARE_FIELDS.some(f => {
            const vals = sources.map(s => String(s[f.key] ?? "")).filter(v => v !== "");
            return vals.length > 1 && new Set(vals).size > 1;
        })
    );

    $effect(() => {
        // Not tied to the list store: a background sync must not wipe unsaved edits.
        if (open && cid) {
            untrack(() => loadEntry(cid));
            // Loading only takes a moment; if it doesn't, the dialog opens with a spinner.
            const timer = setTimeout(() => (ready = true), 250);
            return () => clearTimeout(timer);
        } else if (!open) {
            // The form stays while the dialog fades out; the next load resets it.
            loadToken++;
            ready = false;
        }
    });

    let loadToken = 0;
    /** The form as it was loaded (null for a new entry): only what was changed gets saved. */
    let loaded: FormValues | null = null;

    type FormValues = Required<Omit<UpsertEntryBody, "cid" | "raiseOnly">>;

    function formValues(): FormValues {
        // An emptied number box isn't a 0.
        const count = (value: unknown, kept = 0) =>
            value === "" || value == null || !Number.isFinite(Number(value)) ? kept : Math.max(0, Math.trunc(Number(value)));
        return {
            status,
            progress: count(progress, loaded?.progress),
            score: scoreToSave(),
            startDate: startValue?.toString() ?? null,
            endDate: endValue?.toString() ?? null,
            repeatCount: count(repeatCount, loaded?.repeatCount),
            notes: notes.trim() || null,
            isPrivate,
        };
    }

    /** Trackers can send partial dates ("2017-10"), which the calendar can't show. */
    function safeDate(value?: string | null): CalendarDate | undefined {
        try {
            return value ? parseDate(value.split('T')[0]) : undefined;
        } catch {
            return undefined;
        }
    }

    /** The entry as stored now, or null if it isn't on the list. Throws if it can't be read. */
    async function fetchEntry(id: string): Promise<EnrichedListEntry | null> {
        const res = await listApi.getEntry(id);
        if (res.found && !res.entry) throw { key: "error.system.unknown" };
        return res.entry ?? null;
    }

    async function loadEntry(id: string) {
        const token = ++loadToken;
        loading = true;
        resetForm();

        let existing: EnrichedListEntry | null;
        try {
            existing = await fetchEntry(id);
        } catch (err) {
            if (token !== loadToken) return;
            // An empty form here would overwrite the real entry.
            toast.error(i18n.t((err as CoreError).key ?? "error.system.unknown"));
            open = false;
            return;
        }
        if (token !== loadToken) return;

        isNew = !existing;
        if (existing) {
            status = existing.status;
            progress = existing.progress;
            score = existing.score != null ? toDisplayScore(existing.score) : "";
            loadedScore = { shown: String(score), stored: existing.score ?? null };
            startValue = safeDate(existing.startDate);
            endValue = safeDate(existing.endDate);
            repeatCount = existing.repeatCount ?? 0;
            notes = existing.notes || "";
            isPrivate = existing.isPrivate;
            totalUnits = existing.totalUnits ?? null;
            sources = existing.sources ?? [];
            loaded = formValues();

            historyLoading = true;
            listApi.getEntryHistory(id)
                .then(r => { if (token === loadToken) history = r.changes; })
                .catch(() => {})
                .finally(() => { if (token === loadToken) historyLoading = false; });
        }
        loading = false;
        ready = true;
    }

    function resetForm() {
        status = "PLANNING";
        progress = 0;
        score = "";
        loadedScore = null;
        loaded = null;
        totalUnits = null;
        startValue = undefined;
        endValue = undefined;
        repeatCount = 0;
        notes = "";
        isPrivate = false;
        sources = [];
        history = [];
        showHistory = false;
        showSources = false;
    }

    function scoreToSave(): number | null {
        if (loadedScore && String(score ?? "") === loadedScore.shown) return loadedScore.stored;
        return toStoredScore(score) ?? null;
    }

    async function handleSubmit(e: Event) {
        e.preventDefault();
        if (!open) return; // Clicked again while it fades out.
        submitting = true;

        try {
            const form = formValues();
            let body: UpsertEntryBody = { cid, ...form };

            if (loaded) {
                const before = loaded;
                const changed = Object.fromEntries(
                    Object.entries(form).filter(([key, value]) => value !== before[key as keyof FormValues]),
                ) as Partial<FormValues>;
                if (Object.keys(changed).length === 0) {
                    open = false;
                    return;
                }
                // The status is always sent: use the current one, it may have changed meanwhile.
                const current = changed.status ? null : await fetchEntry(cid);
                const status = changed.status ?? current?.status;
                if (status) body = { ...changed, cid, status };
            }

            await listApi.upsert(body);
            listStore.kickSync();

            const res = await listApi.getEntry(cid);
            if (res.found && res.entry) {
                listStore.upsertLocal(body, res.entry);
            } else {
                console.error("Entry not found after upsert", cid);
            }

            open = false;
        } catch (err) {
            const error = err as CoreError;
            toast.error(i18n.t(error.key));
        } finally {
            submitting = false;
        }
    }

    async function handleDelete() {
        submitting = true;
        try {
            await listApi.delete(cid);
            listStore.deleteLocal(cid);
            listStore.kickSync();
            open = false;
        } catch (err) {
            const error = err as CoreError;
            toast.error(i18n.t(error.key));
        } finally {
            submitting = false;
            deleteDialogOpen = false;
        }
    }

    let confirmDelete = $state(false);
    $effect(() => { if (!open) confirmDelete = false; });

    const starItems = [0, 1, 2, 3, 4, 5].map((n) => ({ value: String(n), label: n === 0 ? '—' : `${n}★` }));

    function fmtDate(d?: CalendarDate): string {
        return d ? df.format(d.toDate(getLocalTimeZone())) : '—';
    }

    function fmtScore(v: number): string {
        if (v === 0) return '—';
        return scoreFormat === 'point10Decimal' ? v.toFixed(1) : String(v);
    }

    function formatChangeField(field: string): string {
        return field.replace(/_/g, ' ');
    }

    function formatChangeDate(dateStr: string): string {
        return new Date(dateStr).toLocaleDateString(i18n.locale === 'es' ? 'es-ES' : 'en-US', {
            month: 'short', day: 'numeric', year: 'numeric'
        });
    }

    function localValueFor(field: string): string {
        switch (field) {
            case "status":      return status;
            case "progress":    return String(progress);
            case "score": return String(scoreToSave() ?? "—");
            case "startDate":   return startValue?.toString() ?? "—";
            case "endDate":     return endValue?.toString() ?? "—";
            case "repeatCount": return String(repeatCount);
            default:            return "—";
        }
    }

    // Whether a specific field has differing values across remotes
    function fieldHasConflict(field: string): boolean {
        const vals = sources.map(s => String((s as any)[field] ?? "").toUpperCase()).filter(v => v !== "");
        return vals.length > 1 && new Set(vals).size > 1;
    }
</script>

{#if layoutState.isTV}
    <!-- Once loaded: the dialog focuses its first control when it mounts. -->
    {#if open && ready && !loading}
        <TvDialog
                title={title}
                description={isNew ? i18n.t('list.add_to_list') : i18n.t('list.modal.edit')}
                onclose={() => (open = false)}
        >
                <div>
                    <TvSettingRow label={i18n.t('list.modal.status')} stacked>
                        <TvChoice bind:value={status} items={statusOptions} label={i18n.t('list.modal.status')} size="sm" />
                    </TvSettingRow>

                    <TvSettingRow label={i18n.t('list.modal.score')} stacked={scoreFormat === 'point5Stars'}>
                        {#if scoreFormat === 'point5Stars'}
                            <TvSegmented
                                    bind:value={() => String(Number(score) || 0), (v) => (score = v === '0' ? '' : Number(v))}
                                    options={starItems}
                                    label={i18n.t('list.modal.score')}
                            />
                        {:else}
                            <TvSlider
                                    bind:value={() => Number(score) || 0, (v) => (score = v === 0 ? '' : v)}
                                    min={0}
                                    max={scoreMax()}
                                    step={scoreStep()}
                                    label={i18n.t('list.modal.score')}
                                    format={fmtScore}
                            />
                        {/if}
                    </TvSettingRow>

                    <TvSettingRow label={progressLabel}>
                        <TvStepper
                                bind:value={progress}
                                min={0}
                                max={totalUnits ?? Infinity}
                                label={progressLabel}
                        />
                    </TvSettingRow>

                    <TvSettingRow label={isAnime ? i18n.t('list.modal.times_rewatched') : i18n.t('list.modal.times_reread')}>
                        <TvStepper bind:value={repeatCount} min={0} label={i18n.t('list.modal.times_rewatched')} />
                    </TvSettingRow>

                    <TvSettingRow label={i18n.t('list.modal.private')}>
                        <TvSwitch bind:checked={isPrivate} label={i18n.t('list.modal.private')} />
                    </TvSettingRow>

                    <TvSettingRow label={i18n.t('list.modal.start_date')}>
                        <span class="text-lg font-semibold text-muted-foreground">{fmtDate(startValue)}</span>
                    </TvSettingRow>

                    <TvSettingRow label={i18n.t('list.modal.end_date')}>
                        <span class="text-lg font-semibold text-muted-foreground">{fmtDate(endValue)}</span>
                    </TvSettingRow>
                </div>

                <div class="flex items-center justify-between gap-3 pt-2">
                    {#if !isNew}
                        <button
                                type="button"
                                data-sn
                                disabled={submitting}
                                onclick={() => (confirmDelete ? handleDelete() : (confirmDelete = true))}
                                onblur={() => (confirmDelete = false)}
                                class="flex h-12 items-center gap-2 rounded-md bg-destructive/20 px-5 text-lg font-bold text-destructive outline-none
                                       focus:scale-105 focus:bg-destructive focus:text-destructive-foreground focus:ring-4 focus:ring-destructive/50"
                        >
                            <Trash2 class="size-5" />
                            {confirmDelete ? i18n.t('list.modal.confirm_again') : ''}
                        </button>
                    {:else}
                        <span></span>
                    {/if}

                    <div class="flex gap-3">
                        <button
                                type="button"
                                data-sn
                                disabled={submitting}
                                onclick={() => (open = false)}
                                class="h-12 rounded-md bg-muted/30 px-6 text-lg font-semibold outline-none
                                       focus:scale-105 focus:ring-4 focus:ring-primary/70"
                        >
                            {i18n.t('list.modal.cancel')}
                        </button>
                        <button
                                type="button"
                                data-sn
                                disabled={submitting}
                                onclick={handleSubmit}
                                class="flex h-12 items-center gap-2 rounded-md bg-primary px-6 text-lg font-bold text-primary-foreground outline-none
                                       focus:scale-105 focus:ring-4 focus:ring-primary/70"
                        >
                            {#if submitting}
                                <Spinner class="size-5 animate-spin" />
                            {:else}
                                <Save class="size-5" />
                            {/if}
                            {isNew ? i18n.t('list.modal.save') : i18n.t('list.modal.update')}
                        </button>
                    </div>
                </div>
        </TvDialog>
    {/if}
{:else}
    <Dialog.Root bind:open={() => open && ready, (v) => (open = v)}>
        <Dialog.Content class="w-[95vw] sm:max-w-2xl lg:max-w-3xl bg-background border-border p-0 overflow-hidden sm:rounded-sm shadow-lg z-[100] flex flex-col max-h-[95dvh] sm:max-h-[90dvh]">

            {#if loading}
                <div class="h-64 flex flex-col items-center justify-center gap-4 text-muted-foreground">
                    <Spinner class="h-8 w-8 animate-spin text-primary" />
                    <p class="font-bold">{i18n.t('list.modal.loading')}</p>
                </div>
            {:else}
                <div class="relative z-10 px-6 pt-[max(1.5rem,env(safe-area-inset-top))] pb-1 flex items-center gap-5 w-full">
                    {#if coverImage}
                        <div class="aspect-auto w-30 object-cover">
                            <SmartImage
                                    src={coverImage}
                                    alt={title}
                                    imageHeaders={headers}
                                    class="md:w-20 md:h-28 rounded-sm shadow-lg border border-border/50 hidden sm:block"
                            />
                        </div>
                    {/if}
                    <div class="min-w-0">
                        <h2 class="text-xl md:text-2xl font-black text-foreground line-clamp-2 leading-tight drop-shadow-md tracking-tight">{title}</h2>
                        <p class="text-sm text-muted-foreground font-bold mt-1.5 uppercase tracking-wider">{isNew ? i18n.t('list.add_to_list') : i18n.t('list.modal.edit')}</p>

                        {#if sources.length > 0}
                            <div class="flex items-center gap-2 mt-2 flex-wrap">
                                {#each sources as source}
                                    {@const icon = trackerIcon(source.tracker)}
                                    {@const label = trackerLabel(source.tracker)}
                                    <div class="inline-flex items-center gap-1.5 px-2 py-1 rounded-sm bg-black/30">
                                        {#if icon}
                                            <img src={icon} alt={label} class="w-5.5 h-5.5" />
                                        {/if}
                                        {#if source.syncedAt}
                                            <span class="text-[10px] text-white">· {formatChangeDate(source.syncedAt)}</span>
                                        {/if}
                                    </div>
                                {/each}
                                {#if hasConflicts}
                                    <div class="inline-flex items-center gap-1 px-2 py-1 rounded-md bg-yellow-500/15 border border-yellow-500/30">
                                        <AlertTriangle class="w-3 h-3 text-yellow-500" />
                                        <span class="text-[11px] font-bold text-yellow-500">{i18n.t('list.modal.conflicts')}</span>
                                    </div>
                                {/if}
                            </div>
                        {/if}
                    </div>
                </div>

                <form onsubmit={handleSubmit} class="flex-1 p-6 pt-4 space-y-6 overflow-y-auto hide-scrollbar">
                    <div class="grid grid-cols-2 gap-5">
                        <div class="col-span-2 space-y-2">
                            <Label for="status" class="font-bold text-foreground/90">{i18n.t('list.modal.status')}</Label>
                            <ResponsiveSelect
                                    bind:value={status}
                                    items={statusOptions}
                                    label={i18n.t('list.modal.status')}
                                    class="h-11 bg-muted/50 font-semibold"
                            />
                        </div>

                        <div class="col-span-1 space-y-2">
                            <Label for="score" class="font-bold text-foreground/90">{i18n.t('list.modal.score')}</Label>
                            {#if scoreFormat === 'point5Stars'}
                                <div class="flex items-center gap-1 h-11">
                                    {#each [1, 2, 3, 4, 5] as star}
                                        <button
                                                type="button"
                                                class="text-2xl transition-colors {Number(score) >= star ? 'text-amber-400' : 'text-muted-foreground/30'} hover:text-amber-300"
                                                onclick={() => score = score === star ? "" : star}
                                        >★</button>
                                    {/each}
                                    {#if score !== ""}
                                        <button type="button" class="text-xs text-muted-foreground ml-1 hover:text-foreground" onclick={() => score = ""}>✕</button>
                                    {/if}
                                </div>
                            {:else}
                                <div class="relative flex items-center">
                                    <Star class="absolute left-3.5 h-4 w-4 text-muted-foreground" />
                                    <Input
                                            id="score"
                                            type="number"
                                            step={scoreStep()}
                                            min="0"
                                            max={scoreMax()}
                                            bind:value={score}
                                            class="pl-10 h-11 rounded-sm bg-muted/50 border-input focus-visible:ring-1 focus-visible:ring-primary/50 font-semibold"
                                    />
                                </div>
                            {/if}
                        </div>

                        <div class="col-span-1 space-y-2">
                            <Label for="progress" class="font-bold text-foreground/90 truncate">{progressLabel}</Label>
                            <div class="relative flex items-center">
                                <CheckCircle class="absolute left-3.5 h-4 w-4 text-muted-foreground" />
                                <Input id="progress" type="number" min="0" bind:value={progress} class="pl-10 h-11 rounded-sm bg-muted/50 border-input focus-visible:ring-1 focus-visible:ring-primary/50 font-semibold" />
                            </div>
                        </div>
                    </div>

                    <div class="grid grid-cols-2 gap-5">
                        <div class="col-span-1 flex flex-col gap-2">
                            <Label class="font-bold text-foreground/90 px-1 truncate">{i18n.t('list.modal.start_date')}</Label>
                            {#if isTouchDevice}
                                <div class="relative flex items-center">
                                    <CalendarIcon class="absolute left-3.5 h-4 w-4 text-muted-foreground pointer-events-none" />
                                    <Input type="date" value={startValue ? startValue.toString() : ""} onchange={handleStartNativeChange} class={cn("pl-10 h-11 w-full font-semibold rounded-sm bg-muted/50 border-input text-xs", !startValue && "text-muted-foreground font-medium")} />
                                </div>
                            {:else}
                                <Popover.Root>
                                    <Popover.Trigger>
                                        {#snippet child({ props })}
                                            <Button variant="outline" class={cn("w-full justify-start text-left font-semibold h-11 rounded-sm bg-muted/50 border-input hover:bg-muted px-2", !startValue && "text-muted-foreground font-medium")} {...props}>
                                                <CalendarIcon class="mr-1 h-4 w-4 shrink-0" />
                                                <span class="truncate text-xs">{startValue ? df.format(startValue.toDate(getLocalTimeZone())) : i18n.t('list.modal.select_date')}</span>
                                            </Button>
                                        {/snippet}
                                    </Popover.Trigger>
                                    <Popover.Content class="w-auto p-0 rounded-sm z-[110]" align="start">
                                        <Calendar type="single" bind:value={startValue} initialFocus captionLayout="dropdown" />
                                    </Popover.Content>
                                </Popover.Root>
                            {/if}
                        </div>

                        <div class="col-span-1 flex flex-col gap-2">
                            <Label class="font-bold text-foreground/90 px-1 truncate">{i18n.t('list.modal.end_date')}</Label>
                            {#if isTouchDevice}
                                <div class="relative flex items-center">
                                    <CalendarIcon class="absolute left-3.5 h-4 w-4 text-muted-foreground pointer-events-none" />
                                    <Input type="date" value={endValue ? endValue.toString() : ""} onchange={handleEndNativeChange} class={cn("pl-10 h-11 w-full font-semibold rounded-sm bg-muted/50 border-input text-xs", !endValue && "text-muted-foreground font-medium")} />
                                </div>
                            {:else}
                                <Popover.Root>
                                    <Popover.Trigger>
                                        {#snippet child({ props })}
                                            <Button variant="outline" class={cn("w-full justify-start text-left font-semibold h-11 rounded-sm bg-muted/50 border-input hover:bg-muted px-2", !endValue && "text-muted-foreground font-medium")} {...props}>
                                                <CalendarIcon class="mr-1 h-4 w-4 shrink-0" />
                                                <span class="truncate text-xs">{endValue ? df.format(endValue.toDate(getLocalTimeZone())) : i18n.t('list.modal.select_date')}</span>
                                            </Button>
                                        {/snippet}
                                    </Popover.Trigger>
                                    <Popover.Content class="w-auto p-0 rounded-sm z-[110]" align="start">
                                        <Calendar type="single" bind:value={endValue} initialFocus captionLayout="dropdown" />
                                    </Popover.Content>
                                </Popover.Root>
                            {/if}
                        </div>
                    </div>

                    <div class="grid grid-cols-2 gap-5">
                        <div class="col-span-1 space-y-2">
                            <Label for="repeat" class="font-bold text-foreground/90 truncate">{isAnime ? i18n.t('list.modal.times_rewatched') : i18n.t('list.modal.times_reread')}</Label>
                            <Input id="repeat" type="number" min="0" bind:value={repeatCount} class="h-11 rounded-sm bg-muted/50 border-input focus-visible:ring-1 focus-visible:ring-primary/50 font-semibold" />
                        </div>

                        <div class="col-span-1 flex items-end">
                            <div class="flex items-center space-x-3 bg-muted/50 p-3 rounded-sm border border-input w-full h-11">
                                <Checkbox id="isPrivate" bind:checked={isPrivate} />
                                <Label for="isPrivate" class="font-bold cursor-pointer text-sm truncate">{i18n.t('list.modal.private')}</Label>
                            </div>
                        </div>
                    </div>

                    <div class="space-y-2">
                        <Label for="notes" class="font-bold text-foreground/90">{i18n.t('list.modal.notes')}</Label>
                        <Textarea id="notes" bind:value={notes} class="min-h-[100px] rounded-sm bg-muted/50 border-input focus-visible:ring-1 focus-visible:ring-primary/50 font-medium resize-none" />
                    </div>

                    {#if !isNew && sources.length > 1}
                        <div class="border-t border-border/40 pt-4 space-y-2">
                            <button
                                    type="button"
                                    class="flex items-center gap-2 text-xs font-bold text-muted-foreground hover:text-foreground transition-colors w-full"
                                    onclick={() => showSources = !showSources}
                            >
                                <GitMerge class="h-3.5 w-3.5 shrink-0" />
                                <span>{i18n.t("list.modal.merge")}</span>
                                {#if hasConflicts}
                                <span class="inline-flex items-center gap-0.5 text-[10px] font-bold text-yellow-500">
                                    <AlertTriangle class="w-3 h-3" /> {i18n.t("list.modal.conflict")}
                                </span>
                                {/if}
                                <span class="ml-auto opacity-50 text-[10px]">{showSources ? '▲' : '▼'}</span>
                            </button>

                            {#if showSources}
                                <div class="rounded-md border border-border/40 overflow-x-auto text-xs">
                                    <div style="min-width: {COMPARE_LABEL_W + COMPARE_COL_W * (sources.length + 1)}px">
                                    <div class="grid bg-muted/20 border-b border-border/40 font-bold text-muted-foreground"
                                         style={compareColumns}>
                                        <div class="px-3 py-2">{i18n.t('list.modal.field')}</div>
                                        <div class="px-3 py-2 flex items-center gap-1.5">
                                            <span class="w-2 h-2 rounded-full bg-primary inline-block shrink-0"></span>
                                            <span class="truncate">{i18n.t('list.modal.merged')}</span>
                                        </div>
                                        {#each sources as source}
                                            {@const icon = trackerIcon(source.tracker)}
                                            {@const label = trackerLabel(source.tracker)}
                                            <div class="px-3 py-2 flex items-center gap-1.5">
                                                {#if icon}
                                                    <img src={icon} alt={label} class="w-3.5 h-3.5 rounded-sm shrink-0" />
                                                {/if}
                                                <span class="truncate">{label}</span>
                                            </div>
                                        {/each}
                                    </div>

                                    {#each COMPARE_FIELDS as field}
                                        {@const conflict = fieldHasConflict(field.key)}
                                        <div class="grid border-b border-border/30 last:border-0 {conflict ? 'bg-yellow-500/5' : ''}"
                                             style={compareColumns}>
                                            <div class="px-3 py-2 font-bold text-muted-foreground flex items-center gap-1">
                                                {#if conflict}
                                                    <AlertTriangle class="w-3 h-3 text-yellow-500 shrink-0" />
                                                {/if}
                                                {field.label}
                                            </div>
                                            <div class="px-3 py-2 font-semibold text-foreground">
                                                {field.key === 'status' ? statusLabel(status) : localValueFor(field.key)}
                                            </div>
                                            {#each sources as source}
                                                {@const val = source[field.key]}
                                                {@const displayVal = val != null ?
                                                    (field.key === 'status' ? statusLabel(String(val)) : String(val))
                                                    : "—"}
                                                {@const isWinner = String(val ?? "").toUpperCase() === localValueFor(field.key).toUpperCase()}
                                                <div class="px-3 py-2 {isWinner ? 'text-foreground' : 'text-muted-foreground'}">
                                                    {displayVal}
                                                    {#if isWinner && conflict}
                                                        <span class="text-[9px] text-primary font-bold ml-1 uppercase">{i18n.t('list.modal.used')}</span>
                                                    {/if}
                                                </div>
                                            {/each}
                                        </div>
                                    {/each}
                                    </div>
                                </div>
                            {/if}
                        </div>
                    {/if}

                    {#if !isNew}
                        <div class="border-t border-border/40 pt-4 space-y-2">
                            <button
                                    type="button"
                                    class="flex items-center gap-2 text-xs font-bold text-muted-foreground hover:text-foreground transition-colors w-full"
                                    onclick={() => showHistory = !showHistory}
                            >
                                <Clock class="h-3.5 w-3.5 shrink-0" />
                                <span>{i18n.t('list.modal.history')}</span>
                                <span class="ml-auto opacity-50 text-[10px]">{showHistory ? '▲' : '▼'}</span>
                            </button>

                            {#if showHistory}
                                {#if historyLoading}
                                    <div class="flex justify-center py-4">
                                        <Spinner class="h-4 w-4 animate-spin text-muted-foreground" />
                                    </div>
                                {:else if history.length === 0}
                                    <p class="text-xs text-muted-foreground text-center py-3">{i18n.t('list.modal.no_history')}</p>
                                {:else}
                                    <div class="space-y-0.5 max-h-48 overflow-y-auto hide-scrollbar">
                                        {#each history as change}
                                            <div class="flex items-center justify-between gap-3 px-2 py-1.5 rounded-md hover:bg-muted/20 text-xs">
                                                <div class="flex items-center gap-2 min-w-0">
                                                    <span class="font-bold text-foreground/60 capitalize shrink-0">{formatChangeField(change.field)}</span>
                                                    {#if change.oldValue}
                                                        <span class="text-muted-foreground line-through truncate max-w-[60px]">{change.oldValue}</span>
                                                        <span class="text-muted-foreground shrink-0">→</span>
                                                    {/if}
                                                    <span class="text-foreground font-semibold truncate">{change.newValue}</span>
                                                </div>
                                                <div class="flex items-center gap-1.5 shrink-0 text-muted-foreground/50 text-[10px]">
                                                    {#if change.tracker}
                                                        {@const icon = trackerIcon(change.tracker)}
                                                        {#if icon}
                                                            <img src={icon} alt={change.tracker} class="w-3 h-3 rounded-sm opacity-60" />
                                                        {:else}
                                                            <span class="uppercase font-bold text-primary/60">{change.tracker}</span>
                                                        {/if}
                                                        <span>·</span>
                                                    {/if}
                                                    <span>{formatChangeDate(change.changedAt)}</span>
                                                </div>
                                            </div>
                                        {/each}
                                    </div>
                                {/if}
                            {/if}
                        </div>
                    {/if}
                </form>

                <Dialog.Footer class="px-5 pt-5 pb-[max(1.25rem,env(safe-area-inset-bottom))] border-t border-border bg-muted/10">
                    <div class="flex items-center justify-between w-full gap-3">
                        <div class="flex shrink-0">
                            {#if !isNew}
                                <Button type="button" variant="destructive" size="icon" class="h-11 w-11 rounded-sm shadow-sm" onclick={handleDelete} disabled={submitting}>
                                    <Trash2 class="h-5 w-5" />
                                </Button>
                            {:else}
                                <div class="w-0 sm:w-11"></div>
                            {/if}
                        </div>

                        <div class="flex items-center gap-3 flex-1 sm:flex-initial justify-end">
                            <Button
                                    type="button"
                                    variant="outline"
                                    class="flex-1 sm:w-32 h-11 rounded-sm font-bold border-border/50 hover:bg-muted/20"
                                    disabled={submitting}
                                    onclick={() => open = false}
                            >
                                {i18n.t('list.modal.cancel')}
                            </Button>
                            <Button
                                    type="submit"
                                    onclick={handleSubmit}
                                    class="flex-1 sm:w-32 h-11 rounded-sm font-bold shadow-sm"
                                    disabled={submitting}
                            >
                                {#if submitting}
                                    <Spinner class="h-4 w-4 mr-2 animate-spin" />
                                    <span class="truncate">{i18n.t('list.modal.saving')}</span>
                                {:else}
                                    <Save class="h-4 w-4 mr-2" />
                                    <span class="truncate">{isNew ? i18n.t('list.modal.save') : i18n.t('list.modal.update')}</span>
                                {/if}
                            </Button>
                        </div>
                    </div>
                </Dialog.Footer>
            {/if}
        </Dialog.Content>
    </Dialog.Root>
{/if}

<style>
    :global([data-dialog-close]) {
        display: none !important;
    }

    :global(input[type="date"]::-webkit-calendar-picker-indicator) {
        background: transparent;
        bottom: 0;
        color: transparent;
        cursor: pointer;
        height: auto;
        left: 0;
        position: absolute;
        right: 0;
        top: 0;
        width: auto;
    }
</style>