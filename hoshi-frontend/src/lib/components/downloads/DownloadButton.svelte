<script lang="ts">
    import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon';
    import WarningCircle from 'phosphor-svelte/lib/WarningCircleIcon';
    import Pause from 'phosphor-svelte/lib/PauseIcon';
    import Clock from 'phosphor-svelte/lib/ClockIcon';
    import Trash from 'phosphor-svelte/lib/TrashIcon';
    import X from 'phosphor-svelte/lib/XIcon';
    import { Spinner } from "@/components/ui/spinner";
    import type { DownloadItem } from "@/api/downloads/types";
    import { downloads } from "@/stores/downloads.svelte";
    import { i18n } from "@/stores/i18n.svelte.js";

    let { item, onSave, saveLabel, class: className = "size-9", iconClass = "size-4.5",
        idleClass = "text-muted-foreground/50 hover:text-foreground" }: {
        /** Undefined when it isn't saved or queued. */
        item: DownloadItem | undefined;
        onSave: () => Promise<unknown> | unknown;
        saveLabel?: string;
        class?: string;
        iconClass?: string;
        /** Colors while there's nothing to report. */
        idleClass?: string;
    } = $props();

    const RADIUS = 9;
    const CIRCLE = 2 * Math.PI * RADIUS;

    let busy = $state(false);
    /** Cancelling and deleting take a second press within 3 s. */
    let armed = $state(false);
    let timer: ReturnType<typeof setTimeout> | undefined;

    const status = $derived(item?.status);
    const ratio = $derived(item ? downloads.ratioOf(item) ?? 0 : 0);

    const label = $derived.by(() => {
        if (armed) return i18n.t(status === "done" ? "downloads.confirm_delete" : "downloads.confirm_cancel");
        switch (status) {
            case undefined: return saveLabel ?? i18n.t("downloads.save");
            case "queued": return i18n.t("downloads.queued");
            case "downloading": return i18n.t("downloads.downloading");
            case "paused": return i18n.t("downloads.resume");
            case "failed": return `${i18n.t("downloads.retry")} · ${i18n.t(item?.error ?? "downloads.failed")}`;
            case "done": return i18n.t("downloads.saved");
        }
    });

    function disarm() {
        clearTimeout(timer);
        armed = false;
    }

    // What the second press would do changes with the status (finished while armed: delete, not cancel).
    $effect(() => {
        void status;
        return disarm;
    });

    async function act(action: () => Promise<unknown> | unknown) {
        busy = true;
        try {
            await action();
        } finally {
            busy = false;
        }
    }

    function press() {
        if (!item) return act(onSave);
        const ids = [item.id];
        if (status === "paused") return act(() => downloads.resume(ids));
        if (status === "failed") return act(() => downloads.retry(ids));
        if (armed) {
            disarm();
            return act(() => downloads.remove(ids));
        }
        armed = true;
        clearTimeout(timer);
        timer = setTimeout(() => (armed = false), 3000);
    }
</script>

<button
        type="button"
        onclick={press}
        disabled={busy}
        aria-label={label}
        title={label}
        class="flex {className} shrink-0 items-center justify-center rounded-sm outline-none transition-colors
               hover:bg-muted/60 focus-visible:bg-muted/60
               {armed || status === 'failed' ? 'text-destructive'
                   : status === 'done' || status === 'downloading' ? 'text-primary'
                   : idleClass}"
>
    {#if busy}
        <Spinner class={iconClass} />
    {:else if armed}
        {#if status === "done"}<Trash class={iconClass} />{:else}<X class={iconClass} />{/if}
    {:else if status === "downloading"}
        <svg viewBox="0 0 24 24" class="{iconClass} -rotate-90 {ratio === 0 ? 'animate-spin' : ''}" fill="none" stroke-width="2.5" aria-hidden="true">
            <circle cx="12" cy="12" r={RADIUS} class="stroke-primary/20" />
            <circle
                    cx="12" cy="12" r={RADIUS}
                    class="stroke-primary transition-[stroke-dashoffset] duration-300"
                    stroke-dasharray={CIRCLE}
                    stroke-dashoffset={CIRCLE * (1 - Math.max(ratio, 0.1))}
            />
        </svg>
    {:else if status === "done"}
        <!-- Not a check: that means "read" in the same row. -->
        <DownloadSimple weight="fill" class={iconClass} />
    {:else if status === "failed"}
        <WarningCircle class={iconClass} />
    {:else if status === "paused"}
        <Pause class={iconClass} />
    {:else if status === "queued"}
        <Clock class={iconClass} />
    {:else}
        <DownloadSimple class={iconClass} />
    {/if}
</button>
