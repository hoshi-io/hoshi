<script lang="ts">
    import * as ContextMenu from "@/components/ui/context-menu";
    import type { Snippet } from "svelte";
    import { i18n } from "@/stores/i18n.svelte.js";
    import Info from 'phosphor-svelte/lib/InfoIcon';
    import Plus from 'phosphor-svelte/lib/PlusIcon';
    import Trash2 from 'phosphor-svelte/lib/TrashIcon';

    interface Props {
        trigger: Snippet;
        onDetails: () => void;
        onIncrement?: () => void;
        onDelete?: () => void;
    }

    let { trigger, onDetails, onIncrement, onDelete }: Props = $props();

    function handleDelete() {
        if (confirm(i18n.t("list.modal.confirm_delete"))) {
            onDelete?.();
        }
    }
</script>

<ContextMenu.Root>
    <ContextMenu.Trigger class="w-full h-full">
        {@render trigger()}
    </ContextMenu.Trigger>
    <ContextMenu.Content class="w-56 rounded-sm border border-border/60 bg-popover/95 backdrop-blur-md p-1 shadow-md">
        <ContextMenu.Item
                class="font-medium rounded-sm text-sm px-3 py-2 cursor-pointer transition-colors flex items-center gap-2 focus:bg-primary focus:text-primary-foreground"
                onSelect={onDetails} >
            <Info class="w-3.5 h-3.5" /> {i18n.t("list.selection.details")}
        </ContextMenu.Item>

        {#if onIncrement || onDelete}
            <ContextMenu.Separator class="h-px bg-border/50 my-1" />
        {/if}

        {#if onIncrement}
            <ContextMenu.Item
                    class="font-medium rounded-sm text-sm px-3 py-2 cursor-pointer transition-colors flex items-center gap-2 focus:bg-primary focus:text-primary-foreground"
                    onSelect={onIncrement} >
                <Plus class="w-3.5 h-3.5" /> {i18n.t("list.selection.increment")}
            </ContextMenu.Item>
        {/if}

        {#if onDelete}
            <ContextMenu.Item
                    class="font-medium rounded-sm text-sm px-3 py-2 cursor-pointer transition-colors flex items-center gap-2 text-destructive focus:bg-destructive focus:text-destructive-foreground"
                    onSelect={handleDelete} >
                <Trash2 class="w-3.5 h-3.5" /> {i18n.t("list.selection.delete")}
            </ContextMenu.Item>
        {/if}
    </ContextMenu.Content>
</ContextMenu.Root>
