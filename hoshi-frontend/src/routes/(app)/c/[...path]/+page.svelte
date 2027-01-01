<script lang="ts">
    import { fade } from "@/utils/transitions";

    import { i18n } from "@/stores/i18n.svelte.js";
    import { primaryMetadata } from "@/api/content/types";
    import Episodes from "@/components/content/Episodes.svelte";
    import Chapters from "@/components/content/Chapters.svelte";
    import CastAndStaff from "@/components/content/CastAndStaff.svelte";
    import Relations from "@/components/content/Relations.svelte";
    import TrackerManager from "@/components/settings/TrackerManager.svelte";
    import ExtensionManager from '@/components/settings/ExtensionManager.svelte';
    import { appConfig } from "@/stores/config.svelte";

    import { Button } from "@/components/ui/button";
    import { Spinner } from "@/components/ui/spinner";
    import AlertCircle from 'phosphor-svelte/lib/WarningCircleIcon';

    import { ContentDetailState, type ResumeTarget } from "@/app/content.svelte";
    import { layoutState } from "@/stores/layout.svelte";
    import ContentHero from "@/components/hero/ContentHero.svelte";
    import ListEditorButton from "@/components/list/ListEditorButton.svelte";
    import { progressApi } from "@/api/progress/progress";
    import type { AnimeProgress, ChapterProgress } from "@/api/progress/types";
    import MergeContent from "@/components/content/MergeContent.svelte";

    const detail = new ContentDetailState();

    let showTrackerModal = $state(false);
    let showExtensionModal = $state(false);
    let showMergeModal = $state(false);

    let animeProgress = $state<AnimeProgress[]>([]);
    let chapterProgress = $state<ChapterProgress[]>([]);
    let lastExtension = $state<string | null | undefined>(undefined);
    let progressFor = '';
    /** Linking another page by hand changes what the chapter list should show. */
    let linksChanged = $state(0);
    let resume = $state<ResumeTarget | null>(null);

    $effect(() => {
        layoutState.showBack = true;
        layoutState.backUrl = null;
        layoutState.headerAction = headerAction;
    });

    // Without this the bar shows the previous page's title while loading.
    $effect(() => {
        if (detail.isLoading) layoutState.title = '';
    });

    $effect(() => {
        const cid = detail.fullContent?.content.cid;
        if (!cid || progressFor === cid) return;

        progressFor = cid;
        progressApi.getContentProgress(cid).then(res => {
            animeProgress = res.animeProgress ?? [];
            chapterProgress = res.chapterProgress ?? [];
            lastExtension = res.lastExtension ?? null;
        }).catch(() => {
            // Progress failing is non-fatal — degrade silently
            lastExtension = null;
        });
    });

</script>

{#snippet headerAction()}
    {#if detail.fullContent}
        {@const meta = primaryMetadata(detail.fullContent, appConfig.data?.content?.preferredMetadataProvider)}
        {@const pref = appConfig.data?.ui?.titleLanguage || 'romaji'}
        {@const displayTitle = meta?.titleI18n?.[pref] || meta?.title || ''}

        <div class="sm:hidden">
            <ListEditorButton
                    cid={detail.fullContent.content.cid}
                    title={displayTitle}
                    contentType={detail.fullContent.content.contentType}
                    coverImage={meta?.coverImage}
                    headers={detail.headers}
                    size="icon"
                    variant="ghost"
            />
        </div>
    {/if}
{/snippet}

<svelte:head>
    {#if detail.isLoading}
        <title>{i18n.t('content.loading')}</title>
    {:else if detail.error}
        <title>{i18n.t('content.error')}</title>
    {:else if detail.fullContent}
        {@const meta = primaryMetadata(detail.fullContent, appConfig.data?.content?.preferredMetadataProvider)}
        {@const pref = appConfig.data?.ui?.titleLanguage || 'romaji'}
        {@const title = meta?.titleI18n?.[pref] || meta?.title || i18n.t('content.details')}
        <title>{title}</title>
    {/if}
</svelte:head>

<div class="min-h-screen bg-background">
    {#if detail.isLoading}
        <div class="flex h-[85vh] w-full items-center justify-center">
            <Spinner class="w-10 h-10 text-muted-foreground/20" />
        </div>

    {:else if detail.error}
        <div class="flex h-[85vh] flex-col items-center justify-center gap-4">
            <AlertCircle class="w-12 h-12 text-destructive opacity-20" />
            <p class="text-lg text-muted-foreground font-medium">{i18n.t(detail.error?.key || 'error.generic')}</p>
            <Button variant="outline" class="rounded-full" onclick={() => detail.retry()}>
                {i18n.t('content.retry')}
            </Button>
        </div>

    {:else if detail.fullContent}
        {@const meta = primaryMetadata(detail.fullContent, appConfig.data?.content?.preferredMetadataProvider)}
        {@const isMovie = meta?.subtype === 'MOVIE'}
        {@const pref = appConfig.data?.ui?.titleLanguage || 'romaji'}
        {@const displayTitle = meta?.titleI18n?.[pref] || meta?.title || ''}
        {@const isAdultContent = detail.fullContent.content.nsfw || meta?.genres?.some(g => ['hentai', 'adult'].includes(g.toLowerCase()))}
        {@const isAnime = detail.fullContent.content.contentType === 'anime'}
        {@const hasCastOrStaff = (meta?.characters?.length ?? 0) > 0 || (meta?.staff?.length ?? 0) > 0}
        {@const hasRelations = detail.relations.length > 0}

        <ContentHero
                fullContent={detail.fullContent}
                {meta}
                {displayTitle}
                {isAnime}
                bind:showTrackerModal
                bind:showExtensionModal
                bind:showMergeModal
                onWatchNow={() => detail.watchNow()}
                headers={detail.headers}
                {resume}
        />

        <div class="relative z-10 w-full max-w-[1800px] mx-auto px-4 md:px-8 lg:pl-32 lg:pr-12 mt-10 pb-24 space-y-10" in:fade={{ delay: 250, duration: 400 }}>

            {#if !isMovie || isAnime}
                <section id="units" class="space-y-4 scroll-mt-24">
                    {#if isAnime}
                        <Episodes
                                content={detail.fullContent}
                                epsOrChapters={meta?.epsOrChapters}
                                {isMovie}
                                duration={meta?.episodeDuration}
                                progress={animeProgress}
                                bind:resume
                        />
                    {:else}
                        {#key linksChanged}
                            <Chapters
                                    content={detail.fullContent}
                                    progress={chapterProgress}
                                    {lastExtension}
                                    onContentChange={(fresh) => detail.fullContent = fresh}
                                    bind:resume
                            />
                        {/key}
                    {/if}
                </section>
            {/if}

            {#if hasCastOrStaff}
                <CastAndStaff characters={meta?.characters || []} staff={meta?.staff || []} />
            {/if}

            {#if hasRelations}
                <div class="pt-2 border-t border-border/20">
                    <Relations relations={detail.relations} />
                </div>
            {/if}

        </div>

        <TrackerManager bind:open={showTrackerModal} cid={detail.fullContent.content.cid} trackers={detail.fullContent.trackerMappings} metadata={meta} />
        <ExtensionManager bind:open={showExtensionModal} cid={detail.fullContent.content.cid} metadata={meta} isNsfw={isAdultContent} extensions={detail.fullContent.extensionSources} contentType={detail.fullContent.content.contentType} onSuccess={async () => { await detail.refresh(); linksChanged++; }} />
        <MergeContent
                bind:open={showMergeModal}
                cid={detail.fullContent.content.cid}
                displayTitle={displayTitle}
                coverImage={meta?.coverImage}
                contentType={detail.fullContent.content.contentType}
        />
    {/if}
</div>