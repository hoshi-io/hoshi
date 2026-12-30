<script lang="ts">
    import DownloadSimpleIcon from 'phosphor-svelte/lib/DownloadSimpleIcon';
    import * as Popover from '@/components/ui/popover/index';
    import * as Drawer from '@/components/ui/drawer/index';
    import { buttonVariants } from '@/components/ui/button';
    import { downloads } from '@/stores/downloads.svelte';
    import { layoutState } from '@/stores/layout.svelte.js';
    import { i18n } from '@/stores/i18n.svelte.js';
    import { cn } from '@/utils/cn';
    import DownloadsList from './DownloadsList.svelte';

    let open = $state(false);

    // Emptied while open: without this it would open by itself with the next download.
    $effect(() => {
        if (!downloads.hasAny) open = false;
    });

    const count = $derived(downloads.queue.items.length);
    const failed = $derived(downloads.queue.items.some(i => i.status === 'failed'));

    const triggerClass = cn(
        buttonVariants({ variant: 'ghost', size: 'icon' }),
        'group relative size-10 shrink-0 rounded-sm text-foreground lg:text-muted-foreground group-data-[scrolled=true]/top:text-muted-foreground transition-colors duration-150',
        'hover:bg-secondary hover:text-foreground',
        'data-[state=open]:bg-secondary data-[state=open]:text-foreground'
    );
</script>

{#snippet icon()}
    <DownloadSimpleIcon class="size-5" />
    {#if count > 0}
        <span class="absolute top-0.5 right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[10px] font-bold leading-none
                     {failed ? 'bg-destructive text-white' : 'bg-primary text-primary-foreground'}">
            {count > 99 ? '99+' : count}
        </span>
    {/if}
{/snippet}

<!-- Nothing saved or queued: no icon at all. -->
{#if downloads.hasAny}
    {#if layoutState.isCompact}
        <Drawer.Root bind:open>
            <Drawer.Trigger class={triggerClass} aria-label={i18n.t('downloads.title')}>
                {@render icon()}
            </Drawer.Trigger>
            <Drawer.Content class="max-h-[85vh]">
                <DownloadsList onNavigate={() => (open = false)} />
            </Drawer.Content>
        </Drawer.Root>
    {:else}
        <Popover.Root bind:open>
            <Popover.Trigger class={triggerClass} aria-label={i18n.t('downloads.title')}>
                {@render icon()}
            </Popover.Trigger>

            <Popover.Content
                    side="right"
                    align="start"
                    sideOffset={16}
                    collisionPadding={16}
                    onOpenAutoFocus={(e) => e.preventDefault()}
                    class={cn(
                    'flex flex-col overflow-hidden p-0 rounded-sm border border-border/50 bg-popover shadow-xl',
                    'w-80 max-h-[min(34rem,calc(100dvh-2rem))]',
                    'data-[state=open]:duration-200 data-[state=closed]:duration-150',
                    'data-[side=right]:slide-in-from-left-2'
                )}
            >
                <DownloadsList onNavigate={() => (open = false)} />
            </Popover.Content>
        </Popover.Root>
    {/if}
{/if}
