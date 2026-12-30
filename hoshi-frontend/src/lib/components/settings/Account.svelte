<script lang="ts">
    import { usersApi } from "@/api/users/users";
    import type { UserPrivate } from "@/api/users/types";
    import { toast } from "svelte-sonner";
    import { i18n } from "@/stores/i18n.svelte.js";

    import * as Avatar from "@/components/ui/avatar";
    import * as AlertDialog from "@/components/ui/alert-dialog";
    import { Button } from "@/components/ui/button";
    import { Input } from "@/components/ui/input";
    import { Label } from "@/components/ui/label";
    import { Spinner } from "@/components/ui/spinner";
    import SettingsSection from "@/components/settings/parts/SettingsSection.svelte";
    import SettingRow from "@/components/settings/parts/SettingRow.svelte";

    import Trash2 from 'phosphor-svelte/lib/TrashIcon';
    import AlertTriangle from 'phosphor-svelte/lib/WarningIcon';
    import Camera from 'phosphor-svelte/lib/CameraIcon';

    let { user, onUpdate, onDeleted }: {
        user: UserPrivate,
        onUpdate: () => Promise<void>,
        onDeleted: () => void
    } = $props();

    const savedUsername = $derived(user.username);
    let username = $state("");
    let savingUsername = $state(false);
    const canSaveUsername = $derived(username.trim() !== "" && username !== savedUsername);

    // Depends on the name alone, so changing the avatar doesn't undo what's being typed.
    $effect(() => {
        username = savedUsername;
    });

    let savingAvatar = $state(false);
    let fileInput: HTMLInputElement | undefined = $state();

    let currentPassword = $state("");
    let newPassword = $state("");
    let confirmPassword = $state("");
    let savingPassword = $state(false);

    let canSavePassword = $derived(
        newPassword.length >= 2 &&
        newPassword === confirmPassword &&
        (!user.hasPassword || currentPassword.length > 0)
    );

    // Only flag a mismatch once the person has started typing the confirmation.
    let passwordMismatch = $derived(confirmPassword.length > 0 && confirmPassword !== newPassword);

    let showDeleteAlert = $state(false);
    let deletingAccount = $state(false);
    let deletePassword = $state("");

    const fieldClass = "rounded-sm h-11 w-full sm:w-72";

    function handleFileSelect(e: Event) {
        const input = e.target as HTMLInputElement;
        const file = input.files?.[0];
        // So that picking the same file again also counts as a change.
        input.value = "";
        if (file) void saveAvatar(file);
    }

    /** Null removes it. */
    async function saveAvatar(file: File | null) {
        savingAvatar = true;
        try {
            if (file) await usersApi.uploadAvatar(file);
            else await usersApi.deleteAvatar();
            await onUpdate();
        } catch (error: any) {
            toast.error(error?.message);
        } finally {
            savingAvatar = false;
        }
    }

    async function handleUpdateUsername(e: Event) {
        e.preventDefault();
        if (!canSaveUsername) return;

        savingUsername = true;
        try {
            await usersApi.updateMe({ username });
            await onUpdate();
        } catch (error: any) {
            toast.error(error?.message);
        } finally {
            savingUsername = false;
        }
    }

    async function handleChangePassword(e: Event) {
        e.preventDefault();

        savingPassword = true;
        try {
            await usersApi.changePassword({ currentPassword, newPassword });

            currentPassword = ""; newPassword = ""; confirmPassword = "";
        } catch (error: any) {
            toast.error(error?.message);
        } finally {
            savingPassword = false;
        }
    }

    async function handleDeleteAccount() {
        if (user.hasPassword && !deletePassword) {
            toast.error(i18n.t('settings.account_section.password_required'));
            return;
        }
        deletingAccount = true;

        try {
            await usersApi.deleteMe({ password: deletePassword });
            showDeleteAlert = false;

            onDeleted();
        } catch (error: any) {
            toast.error(error?.message);
            showDeleteAlert = false;
        } finally {
            deletingAccount = false;
        }
    }
</script>

<div class="space-y-14 w-full">

    <SettingsSection main title={i18n.t('settings.account_section.profile')}>
        <div class="flex items-center gap-4 pb-5 border-b border-border/40">
            <button
                    type="button"
                    class="relative group shrink-0 rounded-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary transition-transform active:scale-95"
                    disabled={savingAvatar}
                    onclick={() => fileInput?.click()}
                    aria-label={i18n.t('settings.account_section.change_avatar')}
            >
                <Avatar.Root class="size-16 border border-border/50 shadow-sm transition-opacity group-hover:opacity-90">
                    {#if user.avatar}
                        <Avatar.Image src={user.avatar} alt={user.username} class="object-cover" />
                    {/if}
                    <Avatar.Fallback class="bg-primary/10 text-primary text-2xl font-bold uppercase">
                        {user.username.charAt(0)}
                    </Avatar.Fallback>
                </Avatar.Root>
                <div class="absolute inset-0 flex items-center justify-center rounded-full bg-black/40 transition-opacity text-white {savingAvatar ? '' : 'opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100'}">
                    {#if savingAvatar}<Spinner class="size-5" />{:else}<Camera class="size-5" />{/if}
                </div>
            </button>
            <input bind:this={fileInput} type="file" accept="image/png, image/jpeg, image/webp" class="hidden" onchange={handleFileSelect} />

            <p class="min-w-0 flex-1 truncate text-xl font-bold tracking-tight">{user.username}</p>

            <div class="flex shrink-0 items-center gap-2 max-sm:flex-col-reverse max-sm:items-end">
                {#if user.avatar}
                    <Button type="button" variant="ghost" disabled={savingAvatar} class="rounded-sm h-10 font-semibold text-muted-foreground hover:text-destructive" onclick={() => saveAvatar(null)}>
                        {i18n.t('settings.account_section.remove')}
                    </Button>
                {/if}
                <Button type="button" variant="outline" disabled={savingAvatar} class="rounded-sm h-10 font-semibold" onclick={() => fileInput?.click()}>
                    <Camera class="size-4" /> {i18n.t('settings.account_section.change_avatar')}
                </Button>
            </div>
        </div>

        <form onsubmit={handleUpdateUsername}>
            <SettingRow
                    for="username"
                    label={i18n.t('settings.account_section.username')}
                    description={i18n.t('settings.account_section.username_desc')}
            >
                <!-- The button sits inside the field, so nothing moves when it appears. -->
                <div class="relative w-full sm:w-72">
                    <Input id="username" bind:value={username} class="rounded-sm h-11 w-full {canSaveUsername ? 'pr-24' : ''}" required />
                    {#if canSaveUsername}
                        <Button type="submit" size="sm" disabled={savingUsername} class="absolute right-1.5 top-1.5 h-8 rounded-sm px-4 font-semibold">
                            {#if savingUsername}<Spinner class="size-4" />{:else}{i18n.t('settings.account_section.save')}{/if}
                        </Button>
                    {/if}
                </div>
            </SettingRow>
        </form>
    </SettingsSection>

    <SettingsSection title={i18n.t('settings.account_section.security')}>
        <form onsubmit={handleChangePassword}>
            {#if user.hasPassword}
                <SettingRow
                        for="currentPassword"
                        label={i18n.t('settings.account_section.current_password')}
                        description={i18n.t('settings.account_section.current_password_desc')}
                >
                    <Input id="currentPassword" type="password" autocomplete="current-password" bind:value={currentPassword} class={fieldClass} required />
                </SettingRow>
            {/if}

            <SettingRow
                    for="newPassword"
                    label={i18n.t('settings.account_section.new_password')}
                    description={i18n.t('settings.account_section.new_password_desc')}
            >
                <Input id="newPassword" type="password" autocomplete="new-password" bind:value={newPassword} class={fieldClass} required />
            </SettingRow>

            <SettingRow
                    for="confirmPassword"
                    label={i18n.t('settings.account_section.confirm_password')}
                    description={i18n.t('settings.account_section.confirm_new_password')}
            >
                <Input
                        id="confirmPassword"
                        type="password"
                        autocomplete="new-password"
                        aria-invalid={passwordMismatch}
                        bind:value={confirmPassword}
                        class="{fieldClass} {passwordMismatch ? 'border-destructive focus-visible:ring-destructive/40' : ''}"
                        required
                />
            </SettingRow>

            <div class="flex justify-end pt-6">
                <Button type="submit" disabled={!canSavePassword || savingPassword} variant="secondary" class="rounded-sm px-8 h-11 font-semibold transition-all">
                    {#if savingPassword}<Spinner class="mr-2 h-4 w-4" />{/if}
                    {i18n.t('settings.account_section.update_password')}
                </Button>
            </div>
        </form>
    </SettingsSection>

    <SettingsSection variant="danger" title={i18n.t('settings.account_section.danger_zone')}>
        <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-4 rounded-sm border border-destructive/30 bg-destructive/5 p-5">
            <div class="space-y-0.5 min-w-0">
                <p class="text-[15px] font-semibold leading-snug">{i18n.t('settings.account_section.delete_account')}</p>
                <p class="text-sm text-muted-foreground leading-snug">{i18n.t('settings.account_section.delete_account_desc')}</p>
            </div>
            <Button type="button" variant="destructive" class="rounded-sm h-11 font-semibold w-full sm:w-auto shrink-0" onclick={() => showDeleteAlert = true}>
                <Trash2 class="mr-2 h-4 w-4" /> {i18n.t('settings.account_section.delete_account')}
            </Button>
        </div>
    </SettingsSection>
</div>

<AlertDialog.Root bind:open={showDeleteAlert}>
    <AlertDialog.Content class="border-destructive/20 sm:rounded-sm">
        <AlertDialog.Header>
            <AlertDialog.Title class="text-destructive flex items-center gap-2 text-xl">
                <AlertTriangle class="h-6 w-6" /> {i18n.t('settings.account_section.are_you_sure')}
            </AlertDialog.Title>
            <AlertDialog.Description class="text-base space-y-4">
                <p>{i18n.t('settings.account_section.delete_warning')}</p>

                {#if user.hasPassword}
                    <div class="space-y-2 pt-2">
                        <Label class="text-foreground">{i18n.t('settings.account_section.verify_password')}</Label>
                        <Input
                                type="password"
                                autocomplete="current-password"
                                bind:value={deletePassword}
                                placeholder="••••••••"
                                class="border-destructive/30 focus-visible:ring-destructive/50"
                        />
                    </div>
                {/if}
            </AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="flex-col sm:flex-row gap-3 sm:gap-2 mt-6">
            <AlertDialog.Cancel class="rounded-sm font-semibold">{i18n.t('content.cancel')}</AlertDialog.Cancel>
            <AlertDialog.Action
                    class="bg-destructive text-destructive-foreground hover:bg-destructive/90 rounded-sm font-semibold"
                    onclick={handleDeleteAccount}
                    disabled={user.hasPassword && !deletePassword}
            >
                {#if deletingAccount}<Spinner class="mr-2 h-4 w-4" />{/if}
                {i18n.t('settings.account_section.confirm_delete')}
            </AlertDialog.Action>
        </AlertDialog.Footer>
    </AlertDialog.Content>
</AlertDialog.Root>