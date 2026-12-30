<script lang="ts">
    import type { Snippet } from "svelte";

    let {
        title,
        description,
        variant = "default",
        main = false,
        grouped = false,
        class: className = "",
        children
    }: {
        title: string,
        description?: string,
        /** "danger" tints the title and drops the divider; "bare" only drops the divider (e.g. when tabs follow). */
        variant?: "default" | "danger" | "bare",
        /** First section of a settings tab. The sidebar or the top bar already names it, so its title isn't shown. */
        main?: boolean,
        /** On phones, a card with a small title above it, like the settings menu. */
        grouped?: boolean,
        class?: string,
        children: Snippet
    } = $props();

    const titleClass = $derived([
        variant === "danger" ? "text-xl text-destructive" : "text-2xl",
        grouped && "max-md:px-3 max-md:text-[11px] max-md:uppercase max-md:tracking-[0.14em]! max-md:text-muted-foreground/70",
    ]);
    const contentClass = $derived([
        main ? "[&>[data-setting-row]:first-child]:pt-0"
            : variant === "danger" ? "pt-3"
            : variant === "bare" ? "pt-2"
            : "border-t border-border/40",
        grouped && "max-md:overflow-hidden max-md:rounded-xl max-md:border max-md:border-border/40 max-md:bg-muted/20 max-md:pt-0 max-md:[&>[data-setting-row]]:px-4 max-md:[&>[data-setting-row]]:py-3.5 max-md:[&>[data-setting-row]_p]:text-[13px]",
    ]);
</script>

<section class="w-full {className}">
    {#if main}
        <h2 class="sr-only">{title}</h2>
    {:else}
        <header class="mb-2">
            <h2 class={["font-bold tracking-tight", titleClass]}>{title}</h2>
            {#if description}
                <p class="text-sm text-muted-foreground mt-1">{description}</p>
            {/if}
        </header>
    {/if}

    <div class={contentClass}>
        {@render children()}
    </div>
</section>
