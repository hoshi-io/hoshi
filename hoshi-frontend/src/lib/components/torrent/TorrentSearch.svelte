<script lang="ts">
    import { untrack } from "svelte";
    import ArrowUp from 'phosphor-svelte/lib/ArrowUpIcon';
    import Check from 'phosphor-svelte/lib/CheckIcon';
    import { torrentApi } from "@/api/torrent/torrent";
    import type { FoundTorrent } from "@/api/torrent/types";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";
    import { Button } from "@/components/ui/button";
    import { Input } from "@/components/ui/input";
    import { Spinner } from "@/components/ui/spinner";
    import { i18n } from "@/stores/i18n.svelte";
    import { bySeeders, torrentSize, torrentTags } from "@/utils/torrentTags";

    let { extension, cid, episode, initialQuery, several = false, magnetsOnly = false, onPick }: {
        extension: string;
        cid: string;
        episode: number;
        initialQuery: string;
        /** They want more than this episode, so packs come first. */
        several?: boolean;
        /** Leaves out direct links, which only play. */
        magnetsOnly?: boolean;
        onPick: (torrent: FoundTorrent) => void;
    } = $props();

    const ANY = "any";
    const t = (key: string, params?: Record<string, string | number>) => i18n.t(`torrent_picker.${key}`, params);

    let query = $state(untrack(() => initialQuery));
    let found = $state.raw<FoundTorrent[]>([]);
    let loading = $state(false);
    let error = $state<string | null>(null);
    let searched = $state(false);
    let seq = 0; // drops out-of-order responses

    // What they asked for. If no result has it, it doesn't count, so filters never empty the list.
    let fittingOnly = $state(true);
    let kind = $state(untrack(() => (several ? "packs" : ANY)));
    let quality = $state(ANY);
    let group = $state(ANY);
    let language = $state(ANY);
    let sort = $state("seeders");

    const results = $derived(magnetsOnly ? found.filter(r => r.magnet || !r.url) : found);
    const fitting = $derived(results.filter(r => r.fits));
    const fits = $derived(fittingOnly && fitting.length > 0 ? fitting : results);

    interface Option {
        value: string;
        label: string;
        hint: string;
    }

    /** The options there are, the active one and what's left with it. */
    function one(list: FoundTorrent[], wanted: string, options: { value: string; label: string; has: (r: FoundTorrent) => boolean }[]) {
        const counted = options
            .map(o => ({ ...o, left: list.filter(o.has) }))
            .filter(o => o.left.length > 0);
        const active = counted.find(o => o.value === wanted);
        return {
            options: counted.map(({ value, label, left }): Option => ({ value, label, hint: String(left.length) })),
            value: active?.value ?? ANY,
            left: active?.left ?? list,
            useful: counted.some(o => o.left.length < list.length),
        };
    }

    const groupKey = (r: FoundTorrent) => r.parsed.group?.toLowerCase();

    const kinds = $derived(one(fits, kind, [
        { value: "packs", label: t("packs"), has: r => r.parsed.isBatch },
        { value: "singles", label: i18n.t("content.episodes"), has: r => !r.parsed.isBatch },
    ]));
    const qualities = $derived(one(kinds.left, quality,
        [...new Set(kinds.left.map(r => r.parsed.resolution).filter(r => r !== null))]
            .sort((a, b) => parseInt(b) - parseInt(a))
            .map(value => ({ value, label: value, has: r => r.parsed.resolution === value })),
    ));
    const groups = $derived.by(() => {
        const names = new Map(qualities.left.flatMap(r => (r.parsed.group ? [[groupKey(r)!, r.parsed.group] as const] : [])));
        const res = one(qualities.left, group, [...names].map(([value, label]) => ({ value, label, has: r => groupKey(r) === value })));
        return { ...res, options: res.options.sort((a, b) => Number(b.hint) - Number(a.hint) || a.label.localeCompare(b.label)) };
    });
    const languages = $derived(one(groups.left, language, [
        { value: "dual", label: t("dual_audio"), has: r => r.parsed.dualAudio || r.parsed.multiAudio },
        { value: "dub", label: t("dubbed"), has: r => r.parsed.dub },
        { value: "subs", label: t("multi_subs"), has: r => r.parsed.multiSub },
    ]));

    // Unknown sizes and dates go last.
    const SORTS: Record<string, (a: FoundTorrent, b: FoundTorrent) => number> = {
        seeders: bySeeders,
        newest: (a, b) => (Date.parse(b.date ?? "") || 0) - (Date.parse(a.date ?? "") || 0),
        smallest: (a, b) => (a.sizeBytes || Infinity) - (b.sizeBytes || Infinity) || 0,
        largest: (a, b) => (b.sizeBytes || 0) - (a.sizeBytes || 0),
    };
    const shown = $derived([...languages.left].sort(SORTS[sort]));
    const hidden = $derived(results.length - shown.length);

    const selects = $derived([
        { any: t("any_quality"), ...qualities, set: (v: string) => (quality = v) },
        { any: t("any_group"), ...groups, set: (v: string) => (group = v) },
        { any: t("any_language"), ...languages, set: (v: string) => (language = v) },
    ]);

    function showAll() {
        fittingOnly = false;
        kind = quality = group = language = ANY;
    }

    // Searches on open and when the source changes, not while typing.
    $effect(() => {
        void extension;
        untrack(() => void search());
    });

    async function search() {
        const typed = query.trim();
        // As it came, the core knows better ways to search for it.
        const untouched = typed === initialQuery.trim();
        if (!extension || (!typed && !untouched)) return;

        const mine = ++seq;
        loading = true;
        error = null;
        try {
            const res = await torrentApi.search(extension, cid, episode, untouched ? null : typed, several);
            if (mine !== seq) return;
            found = res;
        } catch (e: any) {
            if (mine !== seq) return;
            error = i18n.t(e?.key ?? "error.system.unknown");
            found = [];
        } finally {
            if (mine === seq) {
                loading = false;
                searched = true;
            }
        }
    }

    const formatDate = (iso: string | null | undefined) => {
        const date = new Date(iso ?? "");
        return Number.isNaN(date.getTime()) ? null : date.toLocaleDateString(i18n.locale, { year: "numeric", month: "short", day: "numeric" });
    };

    const SELECT_CLASS = "h-8 data-[size=default]:h-8 w-auto max-w-48 rounded-sm border-input bg-muted/50 text-xs font-medium";
</script>

<!-- On a phone in landscape there's no room to keep the top in place, so everything scrolls. -->
<div class="flex min-h-0 flex-1 flex-col [@media(max-height:30rem)]:block [@media(max-height:30rem)]:overflow-y-auto">
    <form class="flex gap-2 px-4 pb-3" onsubmit={(e) => { e.preventDefault(); void search(); }}>
        <Input bind:value={query} placeholder={i18n.t("watch.torrent_search_placeholder")} class="min-w-0 flex-1 rounded-sm" />
        <Button type="submit" class="rounded-sm" disabled={loading}>{i18n.t("watch.torrent_search")}</Button>
    </form>

    {#if results.length > 0 && !loading}
        <!-- Faded at the end where it scrolls, as a hint that there's more. -->
        <div class="flex shrink-0 items-center gap-2 overflow-x-auto px-4 pb-3 max-lg:pr-10 max-lg:[mask-image:linear-gradient(to_right,black_calc(100%-3rem),transparent)] lg:flex-wrap">
            {#if fitting.length > 0 && fitting.length < results.length}
                <button
                        type="button"
                        aria-pressed={fittingOnly}
                        onclick={() => (fittingOnly = !fittingOnly)}
                        class="flex h-8 shrink-0 items-center gap-1.5 rounded-sm border px-3 text-xs font-semibold outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring
                               {fittingOnly ? 'border-primary bg-primary/10 text-primary' : 'border-input bg-muted/50 hover:bg-muted'}"
                >
                    {#if fittingOnly}<Check weight="bold" class="size-3" />{/if}
                    {t(several ? "this_season" : "this_episode")}
                </button>
            {/if}
            {#if kinds.useful}
                <div class="flex h-8 shrink-0 rounded-sm border border-input bg-muted/50 p-0.5">
                    {#each [{ value: ANY, label: i18n.t("list.all"), hint: String(fits.length) }, ...kinds.options] as option (option.value)}
                        {@const active = kinds.value === option.value}
                        <button
                                type="button"
                                aria-pressed={active}
                                onclick={() => (kind = option.value)}
                                class="rounded-[3px] px-2.5 text-xs font-semibold outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring
                                       {active ? 'bg-background text-foreground shadow-sm' : 'text-muted-foreground hover:text-foreground'}"
                        >
                            {option.label}<span class="font-medium tabular-nums opacity-60">&nbsp;{option.hint}</span>
                        </button>
                    {/each}
                </div>
            {/if}
            {#each selects as select (select.any)}
                {#if select.useful}
                    <div class="shrink-0">
                        <ResponsiveSelect
                                bind:value={() => select.value, select.set}
                                label={select.any}
                                items={[{ value: ANY, label: select.any }, ...select.options]}
                                class="{SELECT_CLASS} {select.value === ANY ? '' : 'border-primary bg-primary/10 text-primary'}"
                        />
                    </div>
                {/if}
            {/each}
            <div class="shrink-0 lg:ml-auto">
                <ResponsiveSelect
                        bind:value={sort}
                        label={i18n.t("list.sort_by")}
                        items={[
                            { value: "seeders", label: t("most_seeders") },
                            { value: "newest", label: i18n.t("reader.sort_newest") },
                            { value: "smallest", label: t("smallest") },
                            { value: "largest", label: t("largest") },
                        ]}
                        class={SELECT_CLASS}
                />
            </div>
        </div>
    {/if}

    <div class="min-h-0 flex-1 overflow-y-auto overscroll-contain border-t border-border/40 pb-[max(0.5rem,env(safe-area-inset-bottom))] [@media(max-height:30rem)]:overflow-visible">
        {#if loading}
            <div class="flex justify-center py-10"><Spinner class="size-6 text-muted-foreground" /></div>
        {:else if error}
            <p class="px-4 py-10 text-center text-sm text-destructive">{error}</p>
        {:else}
            <ul>
                {#each shown as r (r.id)}
                    {@const tags = torrentTags(r)}
                    {@const size = torrentSize(r)}
                    {@const date = formatDate(r.date)}
                    <!-- There can be a few hundred. -->
                    <li class="[contain-intrinsic-size:auto_4rem] [content-visibility:auto]">
                        <button
                                type="button"
                                onclick={() => onPick(r)}
                                class="flex w-full items-center gap-3 border-b border-border/40 px-4 py-2.5 text-left outline-none transition-colors hover:bg-muted/40 focus-visible:bg-muted/40"
                        >
                            <span class="w-13 shrink-0 rounded-sm bg-muted py-1 text-center text-xs font-bold tabular-nums {r.parsed.resolution ? '' : 'text-muted-foreground'}">
                                {r.parsed.resolution ?? "—"}
                            </span>
                            <span class="min-w-0 flex-1">
                                <span class="flex flex-wrap items-center gap-x-2 gap-y-1">
                                    {#if r.parsed.group}<span class="max-w-full truncate text-sm font-semibold">{r.parsed.group}</span>{/if}
                                    {#if tags.pack}
                                        <span class="rounded-[4px] bg-primary px-1.5 py-0.5 text-[11px] leading-none font-bold text-primary-foreground">{tags.pack}</span>
                                    {:else if tags.episode}
                                        <span class="text-xs font-medium">{tags.episode}</span>
                                    {/if}
                                    {#each tags.details as tag (tag)}
                                        <span class="rounded-[4px] border border-border px-1.5 py-0.5 text-[11px] leading-none font-medium text-muted-foreground">{tag}</span>
                                    {/each}
                                </span>
                                <span class="mt-1 line-clamp-2 text-xs break-words text-muted-foreground">{r.title}</span>
                            </span>
                            <span class="flex shrink-0 flex-col items-end gap-1 text-xs tabular-nums">
                                <span class="flex flex-col items-end gap-1 font-medium sm:flex-row sm:gap-3">
                                    {#if size}<span>{size}</span>{/if}
                                    {#if r.seeders != null}
                                        <span
                                                class="flex items-center justify-end gap-0.5 sm:min-w-12 {r.seeders > 0 ? 'text-emerald-600 dark:text-emerald-400' : 'text-destructive'}"
                                                title="{r.seeders} {i18n.t('watch.torrent_seeders')}"
                                        >
                                            <ArrowUp weight="bold" class="size-3" />{r.seeders}
                                        </span>
                                    {/if}
                                </span>
                                {#if date}<span class="hidden text-muted-foreground sm:block">{date}</span>{/if}
                            </span>
                        </button>
                    </li>
                {/each}
            </ul>
            {#if searched && results.length === 0}
                <p class="px-4 py-10 text-center text-sm text-muted-foreground">{i18n.t("watch.torrent_no_results")}</p>
            {/if}
            {#if hidden > 0}
                <p class="px-4 py-3 text-center text-xs text-muted-foreground">
                    {t("more_hidden", { count: hidden })} ·
                    <button type="button" class="font-semibold text-foreground underline-offset-4 hover:underline" onclick={showAll}>{i18n.t("content.show_all")}</button>
                </p>
            {/if}
            {#if results.length < found.length}
                <p class="px-4 py-3 text-center text-xs text-muted-foreground">{i18n.t("downloads.direct_links_hidden")}</p>
            {/if}
        {/if}
    </div>
</div>
