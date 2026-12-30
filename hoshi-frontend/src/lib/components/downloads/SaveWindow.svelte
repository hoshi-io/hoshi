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
    }
</script>

<script lang="ts">
    import type { Snippet } from "svelte";
    import * as Dialog from "@/components/ui/dialog";
    import * as Drawer from "@/components/ui/drawer";
    import { layoutState } from "@/stores/layout.svelte.js";
    import { i18n } from "@/stores/i18n.svelte.js";
    import SaveList from "./SaveList.svelte";

    let { open = $bindable(false), description, rows, filters, onSave }: {
        open: boolean;
        description: string;
        rows: SaveRow[];
        filters?: Snippet;
        /** Resolves to false when it failed; the window stays open then. */
        onSave: (ids: string[]) => Promise<boolean>;
    } = $props();

    async function save(ids: string[]) {
        if (await onSave(ids)) open = false;
    }
</script>

{#if layoutState.isCompact}
    <Drawer.Root bind:open>
        <Drawer.Content class="h-[85dvh] data-[vaul-drawer-direction=bottom]:max-h-[85dvh]">
            <Drawer.Header class="pb-3 text-left">
                <Drawer.Title class="text-lg font-bold tracking-tight">{i18n.t('downloads.save_several')}</Drawer.Title>
                <Drawer.Description>{description}</Drawer.Description>
            </Drawer.Header>
            <SaveList {rows} {filters} onSave={save} />
        </Drawer.Content>
    </Drawer.Root>
{:else}
    <Dialog.Root bind:open>
        <Dialog.Content class="flex h-[min(44rem,85dvh)] flex-col gap-0 p-0 sm:max-w-xl">
            <Dialog.Header class="px-4 pt-5 pb-3 text-left">
                <Dialog.Title>{i18n.t('downloads.save_several')}</Dialog.Title>
                <Dialog.Description>{description}</Dialog.Description>
            </Dialog.Header>
            <SaveList {rows} {filters} onSave={save} />
        </Dialog.Content>
    </Dialog.Root>
{/if}
