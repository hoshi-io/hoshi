<script lang="ts">
    import { onMount } from "svelte";
    import * as Tabs from "@/components/ui/tabs";
    import { extensions } from "@/stores/extensions.svelte.js";
    import { i18n } from "@/stores/i18n.svelte.js";
    import type { ExtensionsConfig } from "@/api/config/types";
    import { useInstalled, useMarketplace } from "@/app/marketplace.svelte.js";

    import SettingsTabs from "@/components/settings/parts/SettingsTabs.svelte";
    import InstalledExtensions from "@/components/settings/extensions/Installed.svelte";
    import ExtensionMarketplace from "@/components/settings/extensions/Marketplace.svelte";

    let {
        config = $bindable(),
        onSave
    }: {
        config: ExtensionsConfig,
        onSave: () => Promise<void> | void
    } = $props();

    let tab = $state("installed");
    let exploreOpened = $state(false);
    $effect(() => {
        if (tab === "explore") exploreOpened = true;
    });

    const installed = useInstalled();
    const market = useMarketplace({
        config: () => config,
        onSave: () => onSave(),
        enabled: () => exploreOpened
    });

    const tabs = $derived([
        {
            id: "installed",
            label: i18n.t('settings.extension_section.installed_extensions'),
            badge: installed.total > 0 ? { count: installed.total } : undefined
        },
        {
            id: "explore",
            label: i18n.t('marketplace.title'),
            badge: market.updateCount > 0
                ? { count: market.updateCount, primary: true, title: i18n.t('marketplace.updates_available') }
                : undefined
        }
    ]);

    onMount(() => {
        extensions.load();
    });
</script>

<section class="w-full space-y-6">
    <h2 class="sr-only">{i18n.t('settings.extensions')}</h2>

    <SettingsTabs bind:value={tab} {tabs}>

        <Tabs.Content value="installed" class="space-y-6 outline-none">
            <InstalledExtensions {installed} onBrowse={() => (tab = "explore")} />
        </Tabs.Content>

        <Tabs.Content value="explore" class="space-y-6 outline-none">
            <ExtensionMarketplace {market} />
        </Tabs.Content>
    </SettingsTabs>
</section>