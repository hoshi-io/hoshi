<script lang="ts">
    import * as Dialog from '@/components/ui/dialog';
    import * as Drawer from '@/components/ui/drawer';
    import { Button } from '@/components/ui/button';
    import { Textarea } from '@/components/ui/textarea';
    import type { CoreError } from '@/api/client';
    import { homeApi } from '@/api/home/home';
    import { homeEditor } from '@/app/homeEditor.svelte.js';
    import { labelText, sectionContentType } from '@/app/home.svelte.js';
    import { tabIcon } from '@/components/home/icons';
    import { i18n } from '@/stores/i18n.svelte.js';
    import { layoutState } from '@/stores/layout.svelte.js';
    import { isContentTypeEnabled } from '@/utils/contentTypes';
    import type { SkippedSection, TabPreview } from '@/api/home/types';
    import { sectionMeta } from './sectionMeta';

    let { open = $bindable(false), onadded }: { open: boolean; onadded: (id: string) => void } = $props();

    let text = $state('');
    let preview = $state<TabPreview | null>(null);
    let error = $state<string | null>(null);

    const Icon = $derived(tabIcon(preview?.tab.icon ?? ''));
    const sections = $derived(preview?.tab.sections ?? []);
    const typesOff = $derived(sections.some(s => !isContentTypeEnabled(sectionContentType(s))));

    $effect(() => {
        if (!open) { text = ''; return; }
        const code = text.trim();
        preview = null;
        error = null;
        if (!code) return;

        let stale = false;
        const timer = setTimeout(async () => {
            try {
                const res = await homeApi.previewTab(code);
                if (!stale) preview = res;
            } catch (err) {
                if (!stale) error = (err as CoreError)?.key || 'error.home.invalid_tab_code';
            }
        }, 150);
        return () => { stale = true; clearTimeout(timer); };
    });

    function reasonText(reason: SkippedSection['reason']) {
        switch (reason.kind) {
            case 'missingExtension': return i18n.t('home.edit.needs_extension', { name: reason.name });
            case 'adult': return i18n.t('home.edit.needs_adult');
            default: return i18n.t('home.edit.needs_update');
        }
    }

    function add() {
        if (!preview) return;
        const id = homeEditor.importTab($state.snapshot(preview.tab) as TabPreview['tab']);
        open = false;
        if (id) onadded(id);
    }
</script>

{#snippet row(title: string, detail: string, muted = false)}
    <li class="border-b border-border/40 py-2.5 last:border-b-0">
        <p class="truncate text-sm font-semibold {muted ? 'text-muted-foreground' : ''}">{title}</p>
        <p class="mt-0.5 truncate text-sm text-muted-foreground">{detail}</p>
    </li>
{/snippet}

{#snippet body()}
    <Textarea
            bind:value={text}
            aria-label={i18n.t('home.edit.import_tab')}
            aria-invalid={error !== null}
            placeholder="hoshi-tab:…"
            spellcheck={false}
            autocapitalize="off"
            autocomplete="off"
            class="max-h-28 min-h-20 resize-none break-all font-mono text-sm"
    />

    {#if error}
        <p role="alert" class="text-sm text-destructive">{i18n.t(error)}</p>
    {:else if preview}
        <div class="flex items-center gap-3">
            <span class="grid size-10 shrink-0 place-items-center rounded-md bg-muted"><Icon class="size-5" /></span>
            <p class="min-w-0 truncate text-lg font-bold">{labelText(preview.tab.title)}</p>
        </div>

        {#if sections.length > 0}
            <ul>
                {#each sections as section (section.id)}
                    {@render row(labelText(section.title), sectionMeta(section, preview.tab.hero))}
                {/each}
            </ul>
            {#if typesOff}
                <p class="text-sm text-muted-foreground">{i18n.t('home.edit.import_types_off')}</p>
            {/if}
        {/if}

        {#if preview.skipped.length > 0}
            <div>
                <p class="text-sm font-bold text-foreground/90">{i18n.t('home.edit.import_skipped')}</p>
                <ul>
                    {#each preview.skipped as s, i (i)}
                        {@render row(s.title ? labelText(s.title) : i18n.t('home.edit.unknown_section'), reasonText(s.reason), true)}
                    {/each}
                </ul>
            </div>
        {/if}
    {/if}
{/snippet}

{#snippet actions()}
    <Button variant="outline" onclick={() => open = false}>{i18n.t('home.edit.cancel')}</Button>
    <Button onclick={add} disabled={sections.length === 0}>{i18n.t('home.edit.add_tab')}</Button>
{/snippet}

{#if layoutState.isCompact}
    <Drawer.Root bind:open>
        <Drawer.Content class="max-h-[90dvh]">
            <Drawer.Header class="text-left">
                <Drawer.Title class="text-xl font-bold tracking-tight">{i18n.t('home.edit.import_tab')}</Drawer.Title>
                <Drawer.Description>{i18n.t('home.edit.import_desc')}</Drawer.Description>
            </Drawer.Header>
            <div class="min-h-0 flex-1 space-y-5 overflow-y-auto px-4 pb-4 pt-1">
                {@render body()}
            </div>
            <Drawer.Footer class="flex-row justify-end gap-2 border-t border-border/40 pb-safe">
                {@render actions()}
            </Drawer.Footer>
        </Drawer.Content>
    </Drawer.Root>
{:else}
    <Dialog.Root bind:open>
        <Dialog.Content class="flex max-h-[85vh] w-[95vw] flex-col gap-0 p-0 sm:max-w-lg">
            <Dialog.Header class="border-b border-border/40 p-6 pb-4">
                <Dialog.Title class="text-xl font-bold tracking-tight">{i18n.t('home.edit.import_tab')}</Dialog.Title>
                <Dialog.Description>{i18n.t('home.edit.import_desc')}</Dialog.Description>
            </Dialog.Header>
            <div class="min-h-0 flex-1 space-y-5 overflow-y-auto p-6">
                {@render body()}
            </div>
            <Dialog.Footer class="flex-row justify-end gap-2 border-t border-border/40 p-4">
                {@render actions()}
            </Dialog.Footer>
        </Dialog.Content>
    </Dialog.Root>
{/if}
