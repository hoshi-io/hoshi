<script lang="ts" module>
    import type { DownloadItem } from "@/api/downloads/types";

    /** One chapter or episode. */
    export interface SaveRow {
        id: string;
        number: number;
        title: string;
        meta: string | null;
        read: boolean;
        /** Its download, if it's saved or on its way. */
        item: DownloadItem | undefined;
        /** Only known for episodes. */
        sizeBytes?: number;
    }
</script>

<script lang="ts">
    import { onMount, tick, type Snippet } from "svelte";
    import Check from 'phosphor-svelte/lib/CheckIcon';
    import CheckCircle from 'phosphor-svelte/lib/CheckCircleIcon';
    import Clock from 'phosphor-svelte/lib/ClockIcon';
    import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon';
    import { formatBytes, t as storageText } from "@/app/storage.svelte.js";
    import { Button } from "@/components/ui/button";
    import { Input } from "@/components/ui/input";
    import { Spinner } from "@/components/ui/spinner";
    import { i18n } from "@/stores/i18n.svelte.js";

    let { rows, filters, unreadLabel = i18n.t('downloads.all_unread'), initial, freeBytes = null, onSave }: {
        rows: SaveRow[];
        filters?: Snippet;
        unreadLabel?: string;
        /** Number that starts ticked. */
        initial?: number;
        /** Free space, to warn when the chosen ones don't fit. */
        freeBytes?: number | null;
        onSave: (ids: string[]) => Promise<void>;
    } = $props();

    let selected = $state.raw<ReadonlySet<number>>(new Set());
    let from = $state("");
    let to = $state("");
    let saving = $state(false);
    let list = $state<HTMLElement>();

    // Saving a failed or paused one again puts it back in the queue.
    const isFree = ({ item }: SaveRow) => !item || item.status === "failed" || item.status === "paused";

    const free = $derived(rows.filter(isFree));
    const unread = $derived(free.filter(r => !r.read));
    const chosen = $derived(free.filter(r => selected.has(r.number)));
    const totalBytes = $derived(chosen.reduce((sum, r) => sum + (r.sizeBytes ?? 0), 0));
    const tooBig = $derived(freeBytes !== null && totalBytes > freeBytes);

    const picks = $derived([
        ...[5, 10].filter(n => unread.length > n)
            .map(n => ({ label: i18n.t('downloads.next_count', { count: n }), rows: unread.slice(0, n), count: null })),
        ...(unread.length > 0 && unread.length < free.length
            ? [{ label: unreadLabel, rows: unread, count: unread.length }] : []),
        ...(free.length > 0 ? [{ label: i18n.t('list.all'), rows: free, count: free.length }] : []),
    ]);
    const isPicked = (pick: SaveRow[]) => pick.length === chosen.length && pick.every(r => selected.has(r.number));

    function select(next: SaveRow[]) {
        selected = new Set(next.map(r => r.number));
        void scrollTo(next[0]);
    }

    function pick(next: SaveRow[]) {
        from = to = "";
        select(isPicked(next) ? [] : next);
    }

    function toggle(number: number) {
        const next = new Set(selected);
        if (!next.delete(number)) next.add(number);
        selected = next;
    }

    const parse = (text: string) => text.trim() ? Number(text.replace(",", ".")) : NaN;

    /** An empty end means the first or the last one. */
    function pickRange() {
        const [start, end] = [parse(from), parse(to)];
        select(Number.isNaN(start) && Number.isNaN(end) ? [] : free.filter(r => !(r.number < start) && !(r.number > end)));
    }

    async function scrollTo(row: SaveRow | undefined) {
        if (!row) return;
        await tick();
        const el = list?.children[rows.indexOf(row)] as HTMLElement | undefined;
        // Not scrollIntoView (moves the page behind) nor client rects (scaled while the window opens).
        if (list && el) list.scrollTop = el.offsetTop - list.offsetTop;
    }

    onMount(() => {
        const first = free.find(r => r.number === initial);
        if (first) select([first]);
        else void scrollTo(unread[0]);
    });

    async function save() {
        saving = true;
        try {
            await onSave(chosen.map(r => r.id));
        } finally {
            saving = false;
        }
    }
</script>

<div class="flex flex-col gap-3 border-b border-border/40 px-4 pb-3">
    {@render filters?.()}

    <div class="flex flex-wrap gap-2">
        {#each picks as { label, rows: next, count } (label)}
            {@const active = isPicked(next)}
            <button
                    type="button"
                    aria-pressed={active}
                    onclick={() => pick(next)}
                    class="h-8 rounded-sm border px-3 text-xs font-semibold outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring
                           {active ? 'border-primary bg-primary text-primary-foreground' : 'border-input bg-muted/50 hover:bg-muted'}"
            >
                {label}{#if count !== null}<span class="tabular-nums opacity-60">&nbsp;· {count}</span>{/if}
            </button>
        {/each}
    </div>

    {#if free.length > 1}
        <div class="flex items-center gap-3 text-xs font-medium text-muted-foreground">
            <label class="flex items-center gap-2">
                {i18n.t('downloads.from')}
                <Input bind:value={from} oninput={pickRange} inputmode="decimal" placeholder={String(rows[0].number)} class="h-8 w-20 rounded-sm" />
            </label>
            <label class="flex items-center gap-2">
                {i18n.t('downloads.to')}
                <Input bind:value={to} oninput={pickRange} inputmode="decimal" placeholder={String(rows[rows.length - 1].number)} class="h-8 w-20 rounded-sm" />
            </label>
        </div>
    {/if}
</div>

<ul bind:this={list} class="min-h-0 flex-1 overflow-y-auto overscroll-contain py-1">
    {#each rows as row (row.number)}
        {@const taken = !isFree(row)}
        {@const checked = !taken && selected.has(row.number)}
        <!-- Long series have over a thousand of these. -->
        <li class="[contain-intrinsic-size:auto_3rem] [content-visibility:auto]">
            <button
                    type="button"
                    role="checkbox"
                    aria-checked={checked}
                    disabled={taken}
                    onclick={() => toggle(row.number)}
                    class="flex min-h-12 w-full lg:min-h-11 items-center gap-3 px-4 py-1.5 text-left outline-none transition-colors enabled:hover:bg-muted/40 focus-visible:bg-muted/40"
            >
                {#if taken}
                    {@const done = row.item?.status === "done"}
                    {@const Icon = done ? DownloadSimple : Clock}
                    <span class="flex size-4.5 shrink-0 items-center justify-center {done ? 'text-primary' : 'text-muted-foreground'}" title={i18n.t(done ? 'downloads.saved' : 'downloads.queued')}>
                        <Icon weight={done ? "fill" : "regular"} class="size-4.5" />
                    </span>
                {:else}
                    <span class="flex size-4.5 shrink-0 items-center justify-center rounded-[4px] border {checked ? 'border-primary bg-primary text-primary-foreground' : 'border-input bg-muted/30'}">
                        {#if checked}<Check weight="bold" class="size-3" />{/if}
                    </span>
                {/if}
                <span class="min-w-0 flex-1 {taken || row.read ? 'text-muted-foreground' : ''}">
                    <span class="block truncate text-sm font-medium">{row.title}</span>
                    {#if row.meta}<span class="block truncate text-xs text-muted-foreground">{row.meta}</span>{/if}
                </span>
                {#if row.sizeBytes}
                    <span class="shrink-0 text-xs tabular-nums text-muted-foreground">{formatBytes(row.sizeBytes)}</span>
                {/if}
                {#if row.read}
                    <span class="shrink-0 text-muted-foreground" title={storageText('finished')}>
                        <CheckCircle class="size-4" aria-label={storageText('finished')} />
                    </span>
                {/if}
            </button>
        </li>
    {/each}
</ul>

{#if tooBig}
    <p class="border-t border-border/40 bg-destructive/10 px-4 py-2 text-xs text-destructive">{i18n.t('downloads.waiting_low_disk')}</p>
{/if}
<div class="flex items-center justify-end gap-2 border-t border-border/40 px-4 pt-3 pb-[max(0.75rem,env(safe-area-inset-bottom))]">
    {#if totalBytes > 0}
        <span class="mr-auto text-sm font-medium tabular-nums {tooBig ? 'text-destructive' : ''}">{formatBytes(totalBytes)}</span>
    {/if}
    {#if chosen.length > 0}
        <Button variant="ghost" class="rounded-sm" onclick={() => { from = to = ""; selected = new Set(); }}>{i18n.t('list.selection.clear')}</Button>
    {/if}
    <Button class="min-w-32 rounded-sm" disabled={saving || chosen.length === 0} onclick={save}>
        {#if saving}<Spinner class="size-4" />{:else}<DownloadSimple class="size-4" />{/if}
        <span>
            {i18n.t('list.modal.save')}{#if chosen.length > 0}<span class="tabular-nums opacity-70">&nbsp;· {chosen.length}</span>{/if}
        </span>
    </Button>
</div>
