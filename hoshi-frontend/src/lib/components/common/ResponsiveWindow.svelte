<script lang="ts">
    import type { Snippet } from "svelte";
    import * as Dialog from "@/components/ui/dialog";
    import * as Drawer from "@/components/ui/drawer";
    import { layoutState } from "@/stores/layout.svelte.js";
    import { cn } from "@/utils/cn";

    let { open = $bindable(false), title, description, wide = false, class: className = "", children }: {
        open: boolean;
        title: string;
        description?: string;
        wide?: boolean;
        class?: string;
        /** Fills the rest of the window, which has a fixed height. */
        children: Snippet;
    } = $props();
</script>

{#if layoutState.isCompact}
    <Drawer.Root bind:open>
        <Drawer.Content class={cn("h-[85dvh] data-[vaul-drawer-direction=bottom]:max-h-[85dvh]", className)}>
            <Drawer.Header class="pb-3 text-left">
                <Drawer.Title class="text-lg font-bold tracking-tight">{title}</Drawer.Title>
                {#if description}
                    <Drawer.Description class="line-clamp-2 break-words">{description}</Drawer.Description>
                {/if}
            </Drawer.Header>
            {@render children()}
        </Drawer.Content>
    </Drawer.Root>
{:else}
    <Dialog.Root bind:open>
        <Dialog.Content
                class={cn(
                    "flex h-[min(44rem,85dvh)] flex-col gap-0 p-0 transition-[max-width]",
                    wide ? "sm:max-w-[min(56rem,calc(100%-2rem))]" : "sm:max-w-xl",
                    className,
                )}
        >
            <Dialog.Header class="px-4 pt-5 pb-3 text-left">
                <Dialog.Title class="pr-8">{title}</Dialog.Title>
                {#if description}
                    <Dialog.Description class="line-clamp-2 break-words">{description}</Dialog.Description>
                {/if}
            </Dialog.Header>
            {@render children()}
        </Dialog.Content>
    </Dialog.Root>
{/if}
