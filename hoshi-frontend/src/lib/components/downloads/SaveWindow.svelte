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
    import type { Snippet } from "svelte";
    import * as Dialog from "@/components/ui/dialog";
    import * as Drawer from "@/components/ui/drawer";
    import { layoutState } from "@/stores/layout.svelte.js";

    let { open = $bindable(false), title, description, children }: {
        open: boolean;
        title: string;
        description: string;
        /** Fills the rest of the window, which has a fixed height. */
        children: Snippet;
    } = $props();
</script>

{#if layoutState.isCompact}
    <Drawer.Root bind:open>
        <Drawer.Content class="h-[85dvh] data-[vaul-drawer-direction=bottom]:max-h-[85dvh]">
            <Drawer.Header class="pb-3 text-left">
                <Drawer.Title class="text-lg font-bold tracking-tight">{title}</Drawer.Title>
                <Drawer.Description class="line-clamp-2 break-words">{description}</Drawer.Description>
            </Drawer.Header>
            {@render children()}
        </Drawer.Content>
    </Drawer.Root>
{:else}
    <Dialog.Root bind:open>
        <Dialog.Content class="flex h-[min(44rem,85dvh)] flex-col gap-0 p-0 sm:max-w-xl">
            <Dialog.Header class="px-4 pt-5 pb-3 text-left">
                <Dialog.Title class="pr-8">{title}</Dialog.Title>
                <Dialog.Description class="line-clamp-2 break-words">{description}</Dialog.Description>
            </Dialog.Header>
            {@render children()}
        </Dialog.Content>
    </Dialog.Root>
{/if}
