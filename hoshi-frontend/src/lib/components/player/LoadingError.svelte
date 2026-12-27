<script lang="ts">
    import { Spinner } from "@/components/ui/spinner";
    import AlertCircle from 'phosphor-svelte/lib/WarningCircleIcon';
    import {i18n} from "@/stores/i18n.svelte.js";

    let {
        isLoading,
        large = false,
        error,
        onFixMatch,
        onRetry,
    }: {
        isLoading: boolean;
        /** Matches the size of the mobile play button, which the spinner replaces. */
        large?: boolean;
        error?: { key?: string; message?: string } | null;
        /** Shown as a button when the extension couldn't match this title. */
        onFixMatch?: () => void;
        onRetry?: () => void;
    } = $props();
</script>

{#if isLoading}
    <div class="absolute inset-0 z-30 flex items-center justify-center pointer-events-none">
        <Spinner class="{large ? 'size-12' : 'size-10'} text-white" />
    </div>
{/if}

{#if error}
    <div class="absolute inset-x-0 top-20 z-30 flex justify-center px-6 pointer-events-none">
        <div class="pointer-events-auto max-w-lg w-full bg-destructive/10 border border-destructive/30 text-destructive-foreground p-3.5 rounded-sm shadow-lg backdrop-blur-md flex items-start gap-3">
            <AlertCircle class="w-5 h-5 text-destructive shrink-0 mt-0.5" />
            <div class="flex-1 text-xs space-y-0.5">
                <p class="font-semibold text-destructive">
                    {error.key ? i18n.t(error.key) : i18n.t('watch.playback_error')}
                </p>
                {#if error.message}
                    <p class="text-destructive/80 leading-relaxed">
                        {error.message}
                    </p>
                {/if}
                {#if onFixMatch}
                    <button
                            type="button"
                            onclick={onFixMatch}
                            class="mt-2 rounded-sm bg-destructive/20 px-2.5 py-1 font-semibold text-destructive hover:bg-destructive/30 transition-colors"
                    >
                        {i18n.t('watch.fix_match')}
                    </button>
                {:else if onRetry}
                    <button
                            type="button"
                            onclick={onRetry}
                            class="mt-2 rounded-sm bg-destructive/20 px-2.5 py-1 font-semibold text-destructive hover:bg-destructive/30 transition-colors"
                    >
                        {i18n.t('content.retry')}
                    </button>
                {/if}
            </div>
        </div>
    </div>
{/if}