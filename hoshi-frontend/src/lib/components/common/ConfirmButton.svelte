<script lang="ts">
    import Trash from 'phosphor-svelte/lib/TrashIcon';
    import { i18n } from "@/stores/i18n.svelte.js";

    /** Deletes on the second press, within 3 s of the first. */
    let { label, iconOnly = false, disabled = false, onconfirm }: {
        label: string;
        iconOnly?: boolean;
        disabled?: boolean;
        onconfirm: () => unknown;
    } = $props();

    let armed = $state(false);
    let busy = $state(false);
    let timer: ReturnType<typeof setTimeout> | undefined;

    const text = $derived(armed ? i18n.t("downloads.confirm_delete") : label);

    $effect(() => () => clearTimeout(timer));

    async function press() {
        clearTimeout(timer);
        if (!armed) {
            armed = true;
            timer = setTimeout(() => (armed = false), 3000);
            return;
        }
        armed = false;
        busy = true;
        try {
            await onconfirm();
        } finally {
            busy = false;
        }
    }
</script>

<button
        type="button"
        onclick={press}
        disabled={disabled || busy}
        title={iconOnly ? text : undefined}
        aria-label={iconOnly ? text : undefined}
        class="inline-flex shrink-0 items-center justify-center gap-2 rounded-sm text-sm font-medium transition-colors disabled:pointer-events-none disabled:opacity-40
               {iconOnly ? 'size-9' : 'h-10 border px-3'}
               {armed
                   ? 'border-destructive bg-destructive text-destructive-foreground'
                   : iconOnly
                       ? 'text-muted-foreground hover:bg-destructive/10 hover:text-destructive'
                       : 'border-border bg-background text-destructive hover:bg-destructive/10'}"
>
    <Trash class="size-4" />
    {#if !iconOnly}{text}{/if}
</button>
