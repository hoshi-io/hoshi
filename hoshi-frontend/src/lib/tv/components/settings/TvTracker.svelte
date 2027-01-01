<script lang="ts">
    import { onDestroy, onMount } from 'svelte';
    import { fade } from '@/utils/transitions';
    import { toast } from 'svelte-sonner';
    import { invoke } from '@tauri-apps/api/core';
    import BarChart2 from 'phosphor-svelte/lib/ChartBarIcon';
    import Calendar from 'phosphor-svelte/lib/CalendarBlankIcon';
    import Plus from 'phosphor-svelte/lib/PlusIcon';
    import RotateCw from 'phosphor-svelte/lib/ArrowClockwiseIcon';
    import Trash2 from 'phosphor-svelte/lib/TrashIcon';
    import User from 'phosphor-svelte/lib/UserIcon';

    import type { ListConfig } from '@/api/config/types.js';
    import { TrackerSettings, getMergeStrategies, formatDate } from '@/app/trackerSettings.svelte.js';
    import { i18n } from '@/stores/i18n.svelte.js';
    import { Spinner } from '@/components/ui/spinner';
    import TvSettingRow from '@/tv/components/TvSettingRow.svelte';
    import TvSwitch from '@/tv/components/TvSwitch.svelte';
    import TvSegmented from '@/tv/components/TvSegmented.svelte';
    import TvDialog from '@/tv/components/TvDialog.svelte';

    let {
        config = $bindable(),
        onSave
    }: {
        config: ListConfig;
        onSave: () => Promise<void> | void;
    } = $props();

    const connections = new TrackerSettings({
        order: ['anilist', 'mal', 'kitsu', 'shikimori', 'simkl'],
        // TV is anime-only: manga-only trackers (MangaBaka, MangaUpdates) don't apply.
        filter: (t) => !!t.supportedTypes?.some((ty) => ty.toLowerCase() === 'anime')
    });
    const mergeStrategies = $derived(getMergeStrategies(['mangabakaFirst', 'mangaupdatesFirst']));

    // Two-step disconnect (press again within 3s) instead of a confirmation dialog.
    let confirmRemove = $state<string | null>(null);
    let removing = $state<string | null>(null);
    let confirmTimer: ReturnType<typeof setTimeout> | null = null;

    const inputClass =
        'h-12 w-full rounded-md border-2 border-border/60 bg-background px-4 text-lg outline-none ' +
        'focus:border-primary focus:ring-4 focus:ring-primary/40';
    const primaryBtn =
        'flex h-12 w-full items-center justify-center gap-2 rounded-lg bg-primary px-6 text-base font-bold text-primary-foreground outline-none ' +
        'focus:ring-4 focus:ring-primary/50 focus:ring-offset-2 focus:ring-offset-card disabled:opacity-50';
    const secondaryBtn =
        'flex h-12 w-full items-center justify-center rounded-lg border-2 border-border/60 px-6 text-base font-bold outline-none ' +
        'focus:border-primary focus:ring-4 focus:ring-primary/40';

    // Client IDs of the TV-specific clients, whose redirect URL is hoshi://auth (implicit grant).
    const TV_CLIENT_IDS: Record<string, string> = {
        anilist: '55029'
    };

    // Flows where the WebView catches the redirect itself: one login button, no token field.
    const autoLogin = $derived(
        connections.newTrackerAuth?.oauthFlow === 'pkce' ||
        connections.newTrackerAuth?.oauthFlow === 'code' ||
        !!TV_CLIENT_IDS[connections.newTrackerName.toLowerCase()]
    );

    onMount(() => {
        connections.load();
        return connections.listenForAuthRedirect();
    });

    onDestroy(() => {
        if (confirmTimer) clearTimeout(confirmTimer);
    });

    // TV has no browser: log in inside the in-app WebView (AuthWebViewPlugin) and let it
    // catch the hoshi://auth redirect instead of relying on the deep link.
    async function handleAuthStart() {
        const flow = connections.newTrackerAuth?.oauthFlow;
        const isCodeFlow = flow === 'pkce' || flow === 'code';
        // Token flow (AniList, Simkl). With a TV client whose redirect is hoshi://auth the token
        // is caught automatically; without one the person copies it and pastes it in the field.
        const tvClientId = isCodeFlow ? undefined : TV_CLIENT_IDS[connections.newTrackerName.toLowerCase()];

        let result: string | null;
        try {
            result = await invoke<string | null>('auth_webview_open', {
                url: await connections.authorizeUrl(tvClientId),
                redirectPrefixes: isCodeFlow || tvClientId ? ['hoshi://auth'] : []
            });
        } catch (error: any) {
            toast.error(error?.key ? i18n.t(error.key) : i18n.t('error.auth.failed'));
            console.log(error);
            return;
        }

        if (!result) {
            connections.clearVerifier();
            return;
        }
        if (!isCodeFlow && !tvClientId) return;

        // Code flows come back as ?code=..., the implicit grant as #access_token=...
        const url = new URL(result);
        const code = isCodeFlow
            ? url.searchParams.get('code')
            : new URLSearchParams(url.hash.slice(1)).get('access_token');
        if (code) await connections.finalizeAuth(code);
        else toast.error(i18n.t('error.auth.failed'));
    }

    async function onRemoveClick(name: string) {
        if (confirmRemove !== name) {
            confirmRemove = name;
            if (confirmTimer) clearTimeout(confirmTimer);
            confirmTimer = setTimeout(() => (confirmRemove = null), 3000);
            return;
        }
        if (confirmTimer) clearTimeout(confirmTimer);
        confirmRemove = null;
        removing = name;
        await connections.remove(name);
        removing = null;
    }
</script>

<div>
    <header class="space-y-1 pb-2">
        <h2 class="text-3xl font-black tracking-tight">{i18n.t('settings.trackers_section.trackers_title')}</h2>
        <p class="text-base text-muted-foreground">{i18n.t('settings.trackers_section.trackers_desc')}</p>
    </header>

    <TvSettingRow
            label={i18n.t('settings.trackers_section.sync_startup')}
            description={i18n.t('settings.trackers_section.sync_startup_desc')}
    >
        <TvSwitch
                label={i18n.t('settings.trackers_section.sync_startup')}
                bind:checked={config.syncOnStartup}
                onchange={() => onSave()}
        />
    </TvSettingRow>

    <TvSettingRow
            stacked
            label={i18n.t('settings.trackers_section.conflict_strategy')}
            description={i18n.t('settings.trackers_section.conflict_strategy_desc')}
    >
        <TvSegmented
                label={i18n.t('settings.trackers_section.conflict_strategy')}
                bind:value={config.mergeStrategy}
                options={mergeStrategies}
                onchange={() => onSave()}
        />
    </TvSettingRow>

    {#if connections.loading}
        <div in:fade class="flex justify-center border-b border-border/40 py-12">
            <Spinner class="size-10 text-primary" />
        </div>
    {:else}
        <div in:fade class="divide-y divide-border/40 border-b border-border/40">
            {#each connections.trackers as tracker (tracker.name)}
                <div class="flex items-center gap-5 py-5">
                    <div class="relative shrink-0">
                        <div class="flex size-16 items-center justify-center overflow-hidden rounded-md border border-border bg-muted/10 shadow-sm">
                            {#if tracker.connected && tracker.avatarUrl}
                                <img src={tracker.avatarUrl} alt={tracker.displayName_user || tracker.displayName} class="size-full object-cover" />
                            {:else}
                                <img src={tracker.iconUrl} alt={tracker.displayName} class="size-full bg-muted/20 object-contain p-2" />
                            {/if}
                        </div>
                        {#if tracker.connected && tracker.avatarUrl}
                            <div class="absolute -bottom-1 -right-1 flex size-6 items-center justify-center overflow-hidden rounded-md border border-border bg-background p-0.5 shadow-sm">
                                <img src={tracker.iconUrl} alt="" class="size-full object-contain" />
                            </div>
                        {/if}
                    </div>

                    <div class="min-w-0 flex-1 space-y-1">
                        <p class="truncate text-xl font-bold capitalize">
                            {tracker.connected && tracker.displayName_user ? tracker.displayName_user : tracker.displayName}
                        </p>

                        {#if tracker.connected}
                            <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-muted-foreground">
                                <span class="flex min-w-0 items-center gap-1.5">
                                    <User class="size-4 shrink-0" />
                                    <span class="truncate">{tracker.trackerUserId}</span>
                                </span>
                                {#if tracker.totalEntries !== null && tracker.totalEntries !== undefined}
                                    <span class="flex items-center gap-1.5">
                                        <BarChart2 class="size-4" />
                                        <strong>{tracker.totalEntries}</strong>
                                    </span>
                                {/if}
                                {#if tracker.lastSyncedAt}
                                    <span class="flex items-center gap-1.5">
                                        <Calendar class="size-4" />
                                        {i18n.t('settings.trackers_section.synced', { date: formatDate(tracker.lastSyncedAt) })}
                                    </span>
                                {/if}
                            </div>
                        {/if}
                    </div>

                    <div class="flex shrink-0 items-center gap-4">
                        {#if tracker.connected}
                            {#if tracker.syncEnabled !== null}
                                <div class="flex items-center gap-3 text-sm font-semibold">
                                    <span>{i18n.t('list.sync.title')}</span>
                                    <TvSwitch
                                            label={`${i18n.t('list.sync.title')} ${tracker.displayName}`}
                                            checked={tracker.syncEnabled}
                                            onchange={(v) => connections.toggleSync(tracker.name, v)}
                                    />
                                </div>
                            {/if}

                            <button
                                    type="button"
                                    data-sn
                                    onclick={() => connections.openAddDialog(tracker)}
                                    aria-label={i18n.t('list.sync.reconnect')}
                                    class="flex h-12 scroll-my-24 items-center rounded-lg border-2 border-border/60 px-4 outline-none
                                           focus:border-primary focus:ring-4 focus:ring-primary/40"
                            >
                                <RotateCw class="size-5" />
                            </button>

                            <button
                                    type="button"
                                    data-sn
                                    disabled={removing === tracker.name}
                                    onclick={() => onRemoveClick(tracker.name)}
                                    aria-label={i18n.t('settings.trackers_section.disconnect')}
                                    class="flex h-12 scroll-my-24 items-center gap-2 rounded-lg border-2 px-4 text-base font-bold outline-none
                                           focus:ring-4 focus:ring-destructive/50 focus:ring-offset-2 focus:ring-offset-background disabled:opacity-50
                                           {confirmRemove === tracker.name
                                        ? 'border-destructive bg-destructive text-destructive-foreground'
                                        : 'border-border/60 text-destructive'}"
                            >
                                <Trash2 class="size-5" />
                                {#if confirmRemove === tracker.name}
                                    {i18n.t('settings.trackers_section.disconnect')}
                                {/if}
                            </button>
                        {:else}
                            <button
                                    type="button"
                                    data-sn
                                    onclick={() => connections.openAddDialog(tracker)}
                                    class="flex h-12 scroll-my-24 items-center gap-2 rounded-lg border-2 border-border/60 px-5 text-base font-bold outline-none
                                           focus:border-primary focus:ring-4 focus:ring-primary/40"
                            >
                                <Plus class="size-5" />
                                {i18n.t('settings.trackers_section.connect')}
                            </button>
                        {/if}
                    </div>
                </div>
            {/each}
        </div>
    {/if}
</div>

{#if connections.showAddTrackerDialog}
    <TvDialog
            title="{i18n.t('settings.trackers_section.connect')} {connections.newTrackerDisplayName}"
            description={i18n.t('settings.trackers_section.connect_tracker_desc', { name: connections.newTrackerDisplayName })}
            onclose={() => (connections.showAddTrackerDialog = false)}
    >
        {#if autoLogin}
            <div class="space-y-4">
                <p class="text-center text-sm text-muted-foreground">
                    {i18n.t('settings.trackers_section.pkce_redirect_notice')}
                </p>
                <button type="button" data-sn onclick={handleAuthStart} disabled={connections.addingTracker} class={primaryBtn}>
                    {#if connections.addingTracker}<Spinner class="size-4" />{/if}
                    {i18n.t('settings.trackers_section.login_to_service', { name: connections.newTrackerDisplayName })}
                </button>
            </div>
        {:else if connections.newTrackerAuth?.oauthFlow === 'password'}
            <form onsubmit={connections.submit} class="space-y-4">
                <div class="space-y-2">
                    <label for="tv-tracker-user" class="text-base font-bold">{i18n.t('settings.trackers_section.email_or_username')}</label>
                    <input id="tv-tracker-user" data-sn type="text" bind:value={connections.newTrackerUsername} required class={inputClass} />
                </div>
                <div class="space-y-2">
                    <label for="tv-tracker-pass" class="text-base font-bold">{i18n.t('settings.account_section.new_password')}</label>
                    <input id="tv-tracker-pass" data-sn type="password" autocomplete="off" bind:value={connections.newTrackerPassword} required class={inputClass} />
                </div>
                <button type="submit" data-sn disabled={connections.addingTracker} class={primaryBtn}>
                    {#if connections.addingTracker}<Spinner class="size-4" />{/if}
                    {i18n.t('settings.trackers_section.connect_tracker')}
                </button>
            </form>
        {:else}
            <form onsubmit={connections.submit} class="space-y-4">
                <div class="space-y-2">
                    <label for="tv-tracker-token" class="text-base font-bold">{i18n.t('settings.trackers_section.token')}</label>
                    <input
                            id="tv-tracker-token"
                            data-sn
                            type="password"
                            autocomplete="off"
                            placeholder={i18n.t('settings.trackers_section.paste_token')}
                            bind:value={connections.newTrackerToken}
                            required
                            class={inputClass}
                    />
                </div>
                <button type="button" data-sn onclick={handleAuthStart} class={secondaryBtn}>
                    {i18n.t('settings.trackers_section.get_token', { name: connections.newTrackerDisplayName })}
                </button>
                <button type="submit" data-sn disabled={connections.addingTracker} class={primaryBtn}>
                    {#if connections.addingTracker}<Spinner class="size-4" />{/if}
                    {i18n.t('settings.trackers_section.connect_tracker')}
                </button>
            </form>
        {/if}

        <button type="button" data-sn onclick={() => (connections.showAddTrackerDialog = false)} class={secondaryBtn}>
            {i18n.t('content.cancel')}
        </button>
    </TvDialog>
{/if}