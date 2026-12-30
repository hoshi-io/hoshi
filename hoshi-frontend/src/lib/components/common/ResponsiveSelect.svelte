<script lang="ts" generics="T extends string = string">
    import { untrack } from "svelte";
    import * as Select from "@/components/ui/select";
    import { cn } from "@/utils/cn";
    import { layoutState } from "@/stores/layout.svelte.js";

    interface Item {
        value: string;
        label: string;
        hint?: string;
    }

    interface Props {
        value?: T;
        items?: Item[];
        placeholder?: string;
        class?: string;
        label?: string;
        onValueChange?: (value: T) => void;
    }

    let {
        value = $bindable(),
        items = [],
        placeholder = "select...",
        class: className = "",
        label = "",
        onValueChange
    }: Props = $props();

    const isDesktop = $derived(!layoutState.isCompact);
    let prevValue: T | undefined = untrack(() => value);


    let selectedLabel = $derived(
        items.find((i) => i.value === value)?.label || placeholder
    );

    $effect(() => {
        if (value !== prevValue) {
            prevValue = value;
            onValueChange?.(value as T);
        }
    });
</script>

{#if isDesktop}
    <Select.Root
            type="single"
            value={value ?? ""}
            onValueChange={(v) => (value = v as T)}
    >
        <Select.Trigger class={cn("w-full", className)}>
            {selectedLabel}
        </Select.Trigger>
        <Select.Content class="z-999 pointer-events-auto">
            {#each items as item (item.value)}
                <Select.Item value={item.value} label={item.label}>
                    {item.label}
                    {#if item.hint}
                        <span class="ml-auto pl-3 text-[11px] text-muted-foreground">{item.hint}</span>
                    {/if}
                </Select.Item>
            {/each}
        </Select.Content>
    </Select.Root>
{:else}
    <!-- No wrapper: `class` sizes the control itself, like the desktop trigger, and the arrow stays inside it. -->
    <select
            value={value ?? ""}
            onchange={(e) => (value = e.currentTarget.value as T)}
            aria-label={label || undefined}
            class={cn(
            "native-select block h-10 w-full rounded-sm border border-input bg-background py-2 pr-8 pl-3 text-sm ring-offset-background focus:outline-none focus:ring-2 focus:ring-ring focus:ring-offset-2 disabled:cursor-not-allowed disabled:opacity-50 appearance-none",
            className
        )}
    >
        {#if !value}
            <option value="" disabled selected>{placeholder}</option>
        {/if}
        {#each items as item (item.value)}
            <option value={item.value}>
                {item.hint ? `${item.label} · ${item.hint}` : item.label}
            </option>
        {/each}
    </select>
{/if}

<style>
    .native-select {
        background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='16' height='16' viewBox='0 0 24 24' fill='none' stroke='%23888' stroke-opacity='.8' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m6 9 6 6 6-6'/%3E%3C/svg%3E");
        background-repeat: no-repeat;
        background-position: right 0.5rem center;
    }
</style>
