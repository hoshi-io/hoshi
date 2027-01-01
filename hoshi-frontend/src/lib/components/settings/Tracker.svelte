<script lang="ts">
    import { onMount } from "svelte";
    import { goto } from "$app/navigation";
    import { page } from "$app/state";
    import { fade } from "@/utils/transitions";
    import { i18n } from '@/stores/i18n.svelte.js';
    import { openUrl } from "@tauri-apps/plugin-opener";
    import Trash2 from 'phosphor-svelte/lib/TrashIcon';
    import Plus from 'phosphor-svelte/lib/PlusIcon';
    import RotateCw from 'phosphor-svelte/lib/ArrowClockwiseIcon';
    import AlertTriangle from 'phosphor-svelte/lib/WarningIcon';
    import ExternalLink from 'phosphor-svelte/lib/ArrowSquareOutIcon';
    import User from 'phosphor-svelte/lib/UserIcon';
    import Settings2 from 'phosphor-svelte/lib/SlidersIcon';
    import BarChart2 from 'phosphor-svelte/lib/ChartBarIcon';
    import Calendar from 'phosphor-svelte/lib/CalendarBlankIcon';
    import * as AlertDialog from "@/components/ui/alert-dialog";
    import * as Dialog from "@/components/ui/dialog";
    import { Button } from "@/components/ui/button";
    import { Input } from "@/components/ui/input";
    import { Label } from "@/components/ui/label";
    import { Switch } from "@/components/ui/switch";
    import { Spinner } from "@/components/ui/spinner";
    import type { ListConfig } from "@/api/config/types";
    import { TrackerSettings, getMergeStrategies, formatDate } from "@/app/trackerSettings.svelte.js";
    import ResponsiveSelect from "@/components/common/ResponsiveSelect.svelte";
    import SettingsSection from "@/components/settings/parts/SettingsSection.svelte";
    import SettingRow from "@/components/settings/parts/SettingRow.svelte";

    let {
        config = $bindable(),
        onSave
    }: {
        config: ListConfig,
        onSave: () => Promise<void> | void
    } = $props();

    const connections = new TrackerSettings({
        order: ['anilist', 'mal', 'kitsu', 'shikimori', 'mangabaka', 'mangaupdates']
    });
    const mergeStrategies = $derived(getMergeStrategies());

    let showRemoveTrackerAlert = $state(false);
    let trackerToRemove = $state<string | null>(null);
    let removingTracker = $state(false);

    onMount(() => {
        // Sent here by the sync panel because a login expired.
        const reconnect = page.url.searchParams.get("reconnect");
        // Only once: coming back to this tab mounts it again.
        if (reconnect) goto("?tab=tracking", { replaceState: true, noScroll: true, keepFocus: true });
        connections.load().then(() => {
            const tracker = connections.trackers.find((t) => t.name === reconnect);
            if (tracker) connections.openAddDialog(tracker);
        });
        return connections.listenForAuthRedirect();
    });

    async function handleAuthStart() {
        await openUrl(await connections.authorizeUrl());
    }

    async function handleRemoveTracker() {
        if (!trackerToRemove) return;
        removingTracker = true;
        await connections.remove(trackerToRemove);
        removingTracker = false;
        showRemoveTrackerAlert = false;
        trackerToRemove = null;
    }
</script>

<SettingsSection main title={i18n.t('settings.trackers_section.trackers_title')}>
    <SettingRow
            inline
            for="syncOnStartup"
            label={i18n.t("settings.trackers_section.sync_startup")}
            description={i18n.t("settings.trackers_section.sync_startup_desc")}
    >
        <Switch id="syncOnStartup" bind:checked={config.syncOnStartup} onCheckedChange={onSave} />
    </SettingRow>

    <SettingRow
            label={i18n.t("settings.trackers_section.conflict_strategy")}
            description={i18n.t("settings.trackers_section.conflict_strategy_desc")}
    >
        <div class="w-full sm:w-60">
            <ResponsiveSelect
                    items={mergeStrategies}
                    bind:value={config.mergeStrategy}
                    onValueChange={onSave}
                    placeholder={i18n.t('settings.trackers_section.select_strategy')}
                    class="h-11 rounded-sm bg-muted/50 border-input hover:bg-muted font-medium text-sm text-foreground transition-colors"
            />
        </div>
    </SettingRow>

    {#if connections.loading}
        <div in:fade class="flex justify-center py-12 text-muted-foreground border-b border-border/40">
            <Spinner class="h-8 w-8 text-primary" />
        </div>
    {:else}
        <div in:fade class="border-b border-border/40 divide-y divide-border/40">
            {#each connections.trackers as tracker}
                <div class="py-6 space-y-4">
                    <div class="flex items-start justify-between gap-4">
                        <div class="flex items-start gap-4 min-w-0">
                            <div class="relative shrink-0">
                                <div class="h-14 w-14 border border-border shadow-sm rounded-sm overflow-hidden bg-muted/10 flex items-center justify-center">
                                    {#if tracker.connected && tracker.avatarUrl}
                                        <img src={tracker.avatarUrl} alt={tracker.displayName_user || tracker.displayName} class="h-full w-full object-cover" />
                                    {:else}
                                        <img src={tracker.iconUrl} alt={tracker.displayName} class="h-full w-full object-contain p-2 bg-muted/20" />
                                    {/if}
                                </div>

                                {#if tracker.connected && tracker.avatarUrl}
                                    <div class="absolute -bottom-1 -right-1 h-5 w-5 rounded-md bg-background border border-border p-0.5 shadow-sm overflow-hidden flex items-center justify-center">
                                        <img src={tracker.iconUrl} alt="" class="h-full w-full object-contain" />
                                    </div>
                                {/if}
                            </div>

                            <div class="min-w-0 space-y-1">
                                <div class="flex items-center gap-2 flex-wrap">
                                    <Label class="text-[15px] font-semibold capitalize text-foreground">
                                        {tracker.connected && tracker.displayName_user ? tracker.displayName_user : tracker.displayName}
                                    </Label>
                                </div>

                                <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
                                    {#if tracker.connected}
                            <span class="flex items-center gap-1 min-w-0 truncate">
                                <User class="h-3.5 w-3.5 shrink-0 text-muted-foreground/70" />
                                <span class="truncate">{tracker.trackerUserId}</span>
                            </span>

                                        {#if tracker.totalEntries !== null && tracker.totalEntries !== undefined}
                                <span class="flex items-center gap-1 shrink-0">
                                    <BarChart2 class="h-3.5 w-3.5 text-muted-foreground/70" />
                                    <strong>{tracker.totalEntries}</strong>
                                </span>
                                        {/if}

                                        {#if tracker.lastSyncedAt}
                                <span class="flex items-center gap-1 shrink-0">
                                    <Calendar class="h-3.5 w-3.5 text-muted-foreground/70" />
                                    {i18n.t('settings.trackers_section.synced', { date: formatDate(tracker.lastSyncedAt) })}
                                </span>
                                        {/if}

                                        {#if tracker.syncEnabled !== null}
                                            <span class="inline-flex items-center gap-2.5 ml-1 px-2 py-0.5 rounded-lg text-[11px] text-foreground font-medium">
                                                <Settings2 class="h-3 w-3 text-muted-foreground/80" />
                                                <span>{i18n.t('list.sync.title')}</span>
                                                <div class="ml-1 flex items-center">
                                                    <Switch
                                                            id={`sync-${tracker.name}`}
                                                            checked={tracker.syncEnabled}
                                                            onCheckedChange={(v) => connections.toggleSync(tracker.name, v)}
                                                            class="scale-125 origin-center h-4 w-7"
                                                    />
                                                </div>
                                            </span>
                                        {/if}
                                    {/if}
                                </div>

                                {#if tracker.supportedTypes && tracker.supportedTypes.length > 0}
                                    <div class="flex items-center gap-1.5 pt-0.5 flex-wrap">
                                        {#each tracker.supportedTypes as type}
                                <span class="text-[10px] tracking-wide font-bold uppercase bg-muted/40 text-muted-foreground px-1.5 py-0.5 rounded-md border border-border/30">
                                    {type}
                                </span>
                                        {/each}
                                    </div>
                                {/if}
                            </div>
                        </div>

                        <div class="shrink-0 flex items-center gap-2">
                            {#if tracker.connected}
                                {#if tracker.profileUrl}
                                    <Button variant="ghost" size="icon" class="text-muted-foreground hover:text-foreground rounded-sm h-10 w-10 border border-border/40 bg-muted/5"
                                            onclick={() => openUrl(tracker.profileUrl!)} title={i18n.t('settings.trackers_section.view_profile')}>
                                        <ExternalLink class="h-4 w-4" />
                                    </Button>
                                {/if}
                                <Button variant="ghost" size="icon" class="text-muted-foreground hover:text-foreground rounded-sm h-10 w-10 border border-border/40 bg-muted/5"
                                        onclick={() => connections.openAddDialog(tracker)} title={i18n.t('list.sync.reconnect')}>
                                    <RotateCw class="h-4 w-4" />
                                </Button>
                                <Button variant="ghost" size="icon" class="text-muted-foreground hover:text-destructive rounded-sm h-10 w-10 border border-border/40 bg-muted/5"
                                        onclick={() => { trackerToRemove = tracker.name; showRemoveTrackerAlert = true; }}>
                                    <Trash2 class="h-4 w-4" />
                                </Button>
                            {:else}
                                <Button variant="outline" class="rounded-sm h-10 font-bold shadow-sm text-sm px-4"
                                        onclick={() => connections.openAddDialog(tracker)}>
                                    <Plus class="h-4 w-4 mr-1.5" />
                                    {i18n.t('settings.trackers_section.connect')}
                                </Button>
                            {/if}
                        </div>
                    </div>
                </div>
            {/each}
        </div>
    {/if}
</SettingsSection>

<Dialog.Root bind:open={connections.showAddTrackerDialog}>
    <Dialog.Content class="sm:max-w-md sm:rounded-sm">
        <Dialog.Header>
            <Dialog.Title class="capitalize text-xl font-bold">{i18n.t('settings.trackers_section.connect')} {connections.newTrackerDisplayName}</Dialog.Title>
            <Dialog.Description class="text-base">
                {i18n.t('settings.trackers_section.connect_tracker_desc', { name: connections.newTrackerDisplayName })}
            </Dialog.Description>
        </Dialog.Header>

        <div class="py-4">
            {#if connections.newTrackerAuth?.oauthFlow === 'pkce' || connections.newTrackerAuth?.oauthFlow === 'code'}
                <div class="flex flex-col items-center space-y-4">
                    <p class="text-sm text-center text-muted-foreground">
                        {i18n.t('settings.trackers_section.pkce_redirect_notice')}
                    </p>
                    <Button onclick={handleAuthStart} disabled={connections.addingTracker} class="w-full rounded-sm h-11 font-bold">
                        {#if connections.addingTracker}<Spinner class="mr-2 h-4 w-4" />{/if}
                        {i18n.t('settings.trackers_section.login_to_service', { name: connections.newTrackerDisplayName})}
                    </Button>
                </div>
            {:else if connections.newTrackerAuth?.oauthFlow === 'password'}
                <form onsubmit={connections.submit} class="space-y-4">
                    <div class="space-y-2">
                        <Label for="username" class="text-base font-bold">{i18n.t('settings.trackers_section.email_or_username')}</Label>
                        <Input id="username" type="text" placeholder="ejemplo@correo.com" bind:value={connections.newTrackerUsername} required class="rounded-sm h-11 w-full" />
                    </div>
                    <div class="space-y-2">
                        <Label for="password" class="text-base font-bold">{i18n.t('settings.account_section.new_password')}</Label>
                        <Input id="password" type="password" placeholder="••••••••" bind:value={connections.newTrackerPassword} required class="rounded-sm h-11 w-full" />
                    </div>
                    <Button type="submit" disabled={connections.addingTracker} class="w-full rounded-sm h-11 font-bold mt-4">
                        {#if connections.addingTracker}<Spinner class="mr-2 h-4 w-4" />{/if}
                        {i18n.t('settings.trackers_section.connect_tracker')}
                    </Button>
                </form>
            {:else}
                <form onsubmit={connections.submit} class="space-y-4">
                    <div class="space-y-2">
                        <div class="flex items-center justify-between">
                            <Label for="token" class="text-base font-bold">{i18n.t('settings.trackers_section.token')}</Label>
                            <Button variant="link" size="sm" onclick={handleAuthStart} class="text-sm font-bold text-primary p-0 h-auto">
                                {i18n.t('settings.trackers_section.get_token', { name: connections.newTrackerDisplayName })} <ExternalLink class="h-3.5 w-3.5 ml-1" />
                            </Button>
                        </div>
                        <Input id="token" type="password" placeholder={i18n.t('settings.trackers_section.paste_token')} bind:value={connections.newTrackerToken} required class="rounded-sm h-11 w-full" />
                    </div>
                    <Button type="submit" disabled={connections.addingTracker} class="w-full rounded-sm h-11 font-bold mt-4">
                        {#if connections.addingTracker}<Spinner class="mr-2 h-4 w-4" />{/if}
                        {i18n.t('settings.trackers_section.connect_tracker')}
                    </Button>
                </form>
            {/if}
        </div>
    </Dialog.Content>
</Dialog.Root>

<AlertDialog.Root bind:open={showRemoveTrackerAlert}>
    <AlertDialog.Content class="border-destructive/20 sm:rounded-sm">
        <AlertDialog.Header>
            <AlertDialog.Title class="text-destructive flex items-center gap-2 text-xl">
                <AlertTriangle class="h-6 w-6" /> {i18n.t('settings.trackers_section.disconnect_tracker')}
            </AlertDialog.Title>
            <AlertDialog.Description class="text-base">
                {i18n.t('settings.trackers_section.disconnect_tracker_desc')}
            </AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mt-6">
            <AlertDialog.Cancel class="rounded-sm font-bold">{i18n.t('settings.general_section.cancel')}</AlertDialog.Cancel>
            <AlertDialog.Action class="bg-destructive text-destructive-foreground hover:bg-destructive/90 rounded-sm font-bold" onclick={handleRemoveTracker}>
                {#if removingTracker}<Spinner class="h-4 w-4 mr-2" />{/if} {i18n.t('settings.trackers_section.disconnect')}
            </AlertDialog.Action>
        </AlertDialog.Footer>
    </AlertDialog.Content>
</AlertDialog.Root>