<script lang="ts">
    import type { Component } from "svelte";
    import SettingsIcon from "@/components/player/settings/SettingsIcon.svelte";
    import SegmentedControl from "@/components/settings/parts/SegmentedControl.svelte";

    // Not a SettingsControlRow: that one is a <label>, so tapping its text would press the first segment.
    let {
        icon,
        label,
        options,
        activeId,
        onSelect
    }: {
        icon: Component;
        label: string;
        options: { id: string; label: string }[];
        activeId: string;
        onSelect: (id: string) => void;
    } = $props();

    // Long translations only fit a phone with narrower segments.
    const long = $derived(options.reduce((n, o) => n + o.label.length, 0) > 30);
</script>

<!-- The control sits beside the label if both fit. Otherwise it wraps below and its larger share of the line fills it. -->
<div class="group flex flex-wrap items-center gap-x-3 gap-y-2 w-full min-h-11 px-3 py-2 rounded-sm">
    <span class="flex grow-[999] items-center gap-3 min-w-0">
        <SettingsIcon {icon} />
        <span class="text-sm font-medium text-foreground truncate">{label}</span>
    </span>
    <SegmentedControl
            compact
            {label}
            value={activeId}
            options={options.map(o => ({ value: o.id, label: o.label, class: long ? 'px-1.5' : 'px-2.5' }))}
            onValueChange={onSelect}
    />
</div>
