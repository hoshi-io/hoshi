<script lang="ts">
    import EmptyState from "@/components/common/EmptyState.svelte";
    import { i18n } from "@/stores/i18n.svelte.js";
    import { scheduleStore } from "@/app/schedule.svelte.js";
    import { untrack } from "svelte";

    import { Skeleton } from "@/components/ui/skeleton";
    import { Badge } from "@/components/ui/badge";
    import CalendarIcon from 'phosphor-svelte/lib/CalendarBlankIcon';
    import AlertCircle from 'phosphor-svelte/lib/WarningCircleIcon';
    import RefreshCw from 'phosphor-svelte/lib/ArrowsClockwiseIcon';
    import ListFilter from 'phosphor-svelte/lib/FunnelIcon';
    import { fade } from "svelte/transition";
    import { layoutState } from "@/stores/layout.svelte.js";
    import CardWrapper from "@/components/card/CardWrapper.svelte";
    import {Button} from "@/components/ui/button";
    import PageHeader from "@/components/common/PageHeader.svelte";
    import LazyCardGrid from "@/components/card/LazyCardGrid.svelte";
    import SegmentedControl from "@/components/settings/parts/SegmentedControl.svelte";
    import CalendarMonth from "@/components/schedule/CalendarMonth.svelte";
    import ListIcon from 'phosphor-svelte/lib/ListIcon';
    import { viewPrefs } from "@/stores/viewPrefs.svelte";

    $effect(() => {
        layoutState.title    = i18n.t("schedule.title");
        layoutState.showBack = false;
        layoutState.backUrl  = null;
        layoutState.headerAction = refreshButton;
    });

    // The list view loads its "days ahead" window; changing it refetches (the store compares the window).
    // The calendar loads its own month.
    $effect(() => {
        viewPrefs.data.scheduleDaysAhead;
        if (viewPrefs.data.scheduleView === 'calendar') return;
        untrack(() => scheduleStore.load());
    });

    function getMs(ts: number) {
        return ts > 1e11 ? ts : ts * 1000;
    }

    const calendar = $derived(viewPrefs.data.scheduleView === 'calendar');
    // The first view covers the "days ahead" setting, so it's only called a week when it is one.
    const viewOptions = $derived([
        {
            value: 'list' as const,
            icon: ListIcon,
            label: viewPrefs.data.scheduleDaysAhead === 7
                ? i18n.t('schedule.view_week')
                : i18n.t('schedule.days', { num: viewPrefs.data.scheduleDaysAhead }),
        },
        { value: 'calendar' as const, icon: CalendarIcon, label: i18n.t('schedule.view_calendar') },
    ]);
    const busy = $derived(calendar ? scheduleStore.monthLoading : scheduleStore.isLoading);

    const PAGE_SIZE = 30;
    let limit = $state(PAGE_SIZE);

    const total = $derived(scheduleStore.groups.reduce((n, g) => n + g.items.length, 0));
    const hasMore = $derived(limit < total);

    const visibleGroups = $derived.by(() => {
        let left = limit;
        const out: (typeof scheduleStore.groups[number] & { count: number })[] = [];
        for (const g of scheduleStore.groups) {
            if (left <= 0) break;
            out.push({ ...g, items: g.items.slice(0, left), count: g.items.length });
            left -= g.items.length;
        }
        return out;
    });
</script>

<svelte:head>
    <title>{i18n.t("schedule.title")}</title>
</svelte:head>

{#snippet viewToggle()}
    <div class="flex items-center rounded-sm bg-muted/50 p-0.5" role="radiogroup" aria-label={i18n.t('schedule.view')}>
        {#each viewOptions as { value: view, icon: Icon, label } (view)}
            {@const on = viewPrefs.data.scheduleView === view}
            <button
                    type="button"
                    role="radio"
                    aria-checked={on}
                    title={label}
                    aria-label={label}
                    onclick={() => viewPrefs.set({ scheduleView: view })}
                    class="grid h-9 w-9 place-items-center rounded-sm transition-colors {on ? 'bg-background text-foreground shadow-sm' : 'text-muted-foreground hover:text-foreground'}"
            >
                <Icon class="size-[18px]" />
            </button>
        {/each}
    </div>
{/snippet}

{#snippet refreshButton()}
    <Button
            variant="ghost"
            size="icon"
            class="h-10 w-10 rounded-sm hover:bg-muted/50"
            onclick={() => calendar ? scheduleStore.loadMonth(true) : scheduleStore.load(true)}
            disabled={busy}
    >
        <RefreshCw class="w-[22px] h-[22px] {busy ? 'animate-spin' : ''}" />
    </Button>
{/snippet}

<!-- Desktop only; smaller screens have these on the page. -->
{#snippet headerActions()}
    <div class="flex items-center gap-0.5">
        {@render viewToggle()}
        <Button
                variant="ghost"
                size="icon"
                class="h-10 w-10 rounded-sm hover:bg-muted/50 {scheduleStore.myListOnly ? 'text-primary bg-primary/10 hover:bg-primary/15' : ''}"
                onclick={() => scheduleStore.toggleMyList()}
                title={scheduleStore.myListOnly ? i18n.t('schedule.showing_my_list') : i18n.t('schedule.show_my_list')}
        >
            <ListFilter class="w-[22px] h-[22px]" />
        </Button>

        {@render refreshButton()}
    </div>
{/snippet}

<main class="bg-background px-4 md:px-8 lg:pl-32 lg:pr-12 lg:pt-20 pb-16 w-full max-w-[2000px] mx-auto space-y-5 lg:space-y-10 pt-5">
    <div class="hidden lg:block">
        <PageHeader title={i18n.t("schedule.upcoming_episodes")} actions={headerActions} />
    </div>

    <div class="flex items-center justify-between gap-2 lg:hidden">
        <div class="min-w-0">
            <SegmentedControl
                    compact
                    label={i18n.t('schedule.view')}
                    value={viewPrefs.data.scheduleView}
                    options={viewOptions.map(({ value, label }) => ({ value, label, class: 'px-3' }))}
                    onValueChange={(v) => viewPrefs.set({ scheduleView: v as typeof viewPrefs.data.scheduleView })}
            />
        </div>
        <button
                type="button"
                aria-pressed={scheduleStore.myListOnly}
                onclick={() => scheduleStore.toggleMyList()}
                class="h-10 min-w-0 truncate rounded-sm px-4 text-sm font-semibold transition-colors duration-200 {scheduleStore.myListOnly ? 'bg-primary/15 text-primary' : 'bg-muted/50 text-muted-foreground active:text-foreground'}"
        >
            {i18n.t('schedule.my_list_filter')}
        </button>
    </div>

    <section class="relative w-full">
        {#if viewPrefs.data.scheduleView === 'calendar'}
            <CalendarMonth />
        {:else if scheduleStore.isLoading}
            <div class="space-y-12">
                {#each Array(3) as _, i (i)}
                    <div class="space-y-6">
                        <Skeleton class="h-8 w-48 rounded-sm" />
                        <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 2xl:grid-cols-6 gap-4">
                            {#each Array(5) as __, j (j)}
                                <Skeleton class="aspect-[2/3] w-full rounded-sm" />
                            {/each}
                        </div>
                    </div>
                {/each}
            </div>

        {:else if scheduleStore.error}
            <div class="flex flex-col items-center justify-center py-32 text-center space-y-5 border border-dashed rounded-sm border-destructive/30 bg-destructive/5" in:fade>
                <div class="bg-destructive/10 text-destructive p-6 rounded-full shadow-sm border border-destructive/20">
                    <AlertCircle class="h-12 w-12" />
                </div>
                <div class="space-y-2 px-6">
                    <h3 class="text-2xl font-bold text-destructive">{i18n.t(scheduleStore.error.key)}</h3>
                    <button
                            class="text-sm font-medium mt-6 px-4 py-2 border border-destructive/20 text-destructive rounded-sm hover:bg-destructive/10 transition-colors"
                            onclick={() => scheduleStore.load()}
                    >
                        {i18n.t("reader.retry")}
                    </button>
                </div>
            </div>

        {:else if scheduleStore.groups.length === 0}
            <div in:fade>
                <EmptyState icon={CalendarIcon} class="min-h-[55vh]" title={i18n.t("schedule.empty_title")} description={i18n.t("schedule.empty_desc")} />
            </div>

        {:else}
            {#each visibleGroups as group, gi (group.key)}
                <div class="relative z-10" in:fade={{ duration: 400 }}>
                    <div class="flex items-center gap-2 mb-3 z-20 {gi > 0 ? 'pt-7' : ''} lg:gap-4 lg:mb-6 lg:pt-10 lg:px-14 lg:-ml-[5px]">
                        <h2 class="text-xl lg:text-2xl font-bold tracking-tight {group.isToday ? 'text-primary' : 'text-foreground'}">
                            {group.header}
                        </h2>
                        <span class="text-sm font-semibold tabular-nums text-muted-foreground lg:hidden">{group.count}</span>
                        {#if group.isToday}
                            <Badge variant="default" class="hidden lg:inline-flex uppercase tracking-widest text-[10px] font-bold">
                                {i18n.t("schedule.airing_today")}
                            </Badge>
                        {/if}
                        <div class="h-[1px] flex-1 bg-border/40 ml-4 hidden sm:block"></div>
                    </div>

                    <LazyCardGrid
                            items={group.items}
                            keyFn={(i) => `${i.trackerId}-${i.episode}`}
                            hasMore={hasMore && gi === visibleGroups.length - 1}
                            onLoadMore={() => (limit += PAGE_SIZE)}
                            class="lg:pl-16"
                            gridClass="grid grid-cols-2 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 2xl:grid-cols-8 gap-4"
                    >
                        {#snippet cardContent(item)}
                            <CardWrapper {...item.card} disablePreview={true}>
                                {#snippet overlay()}
                                    <div class="flex items-end justify-between px-2 pb-2 w-full"
                                         style="padding-top: 2rem;">
                                            <span class="text-[10px] font-black uppercase tracking-wider text-white">
                                                {i18n.t("schedule.episode_number", { num: item.episode })}
                                            </span>
                                        <span class="bg-primary/90 backdrop-blur-sm text-primary-foreground text-[10px] font-bold px-2 py-1 rounded-sm">
                                                {viewPrefs.formatTime(getMs(item.airingAt))}
                                            </span>
                                    </div>
                                {/snippet}
                            </CardWrapper>
                        {/snippet}
                    </LazyCardGrid>
                </div>
            {/each}
        {/if}
    </section>
</main>
