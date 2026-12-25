<script lang="ts">
    import type { Component } from "svelte";
    import SettingsControlRow from "@/components/player/settings/SettingsControlRow.svelte";

    let {
        icon,
        label,
        value,
        min,
        max,
        step,
        onInput
    }: {
        icon?: Component;
        /** "Name (value)", as the translations have it. The value is shown on the right. */
        label: string;
        value: number;
        min: number;
        max: number;
        step: number;
        onInput: (value: number) => void;
    } = $props();

    const parts = $derived(label.match(/^(.*?)\s*[(（](.*)[)）]$/));
    const fill = $derived(((value - min) / (max - min)) * 100);
</script>

<SettingsControlRow {icon} label={parts?.[1] ?? label}>
    {#snippet control()}
        {#if parts}
            <span class="text-xs font-medium tabular-nums text-muted-foreground">{parts[2]}</span>
        {/if}
    {/snippet}
    {#snippet below()}
        <input
                type="range"
                {min}
                {max}
                {step}
                {value}
                oninput={(e) => onInput(Number(e.currentTarget.value))}
                style:--fill="{fill}%"
        />
    {/snippet}
</SettingsControlRow>

<style>
    /* The input is taller than the track, so it's easy to grab. */
    input {
        appearance: none;
        display: block;
        width: 100%;
        height: 1.5rem;
        background: transparent;
        cursor: pointer;
        outline: none;
    }
    input::-webkit-slider-runnable-track {
        height: 0.375rem;
        border-radius: 999px;
        background: linear-gradient(
            to right,
            var(--primary) var(--fill),
            color-mix(in srgb, var(--foreground) 15%, transparent) var(--fill)
        );
    }
    input::-webkit-slider-thumb {
        appearance: none;
        width: 1rem;
        height: 1rem;
        margin-top: -0.3125rem;
        border-radius: 999px;
        background: white;
        border: 2px solid var(--primary);
        box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
        transition: transform 150ms;
    }
    input:hover::-webkit-slider-thumb,
    input:active::-webkit-slider-thumb {
        transform: scale(1.15);
    }
    input:focus-visible::-webkit-slider-thumb {
        box-shadow: 0 0 0 4px color-mix(in srgb, var(--primary) 30%, transparent);
    }
</style>
