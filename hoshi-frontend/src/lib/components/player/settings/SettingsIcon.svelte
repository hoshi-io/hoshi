<script lang="ts">
    import type { Component } from "svelte";

    let { icon }: { icon: Component } = $props();
    const Icon = $derived(icon);
</script>

<!-- Parent must have the `group` class. -->
<Icon class="w-5 h-5 shrink-0 text-foreground/80 group-hover:text-foreground transition-colors" />
