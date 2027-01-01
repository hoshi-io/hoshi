import type { ContentType } from '@/api/content/types';
import type { ContinueItem } from '@/api/progress/types';
import type { CoreError } from '@/api/client';
import type { DiscoverQuery, HomeLayout, HomeSection, HomeTab, Label } from '@/api/home/types';
import { homeApi } from '@/api/home/home';
import { progressApi } from '@/api/progress/progress';
import { extensions } from '@/stores/extensions.svelte.js';
import { i18n } from '@/stores/i18n.svelte.js';
import { type NormalizedCard, normalizeDiscoverItem } from '@/utils/normalize';
import { isContentTypeEnabled } from '@/utils/contentTypes';

export function labelText(label: Label): string {
    return label.kind === 'key' ? i18n.t(label.key) : label.text;
}

function queryContentType(query: DiscoverQuery): ContentType {
    if (query.kind === 'tracker') return query.contentType;
    const ext = extensions.installed.find(e => e.id === query.extension);
    const type = ext?.ext_type;
    return type === 'manga' || type === 'novel' ? type : 'anime';
}

/** The section's content type; null for mixed sections (they show whatever types are enabled). */
export function sectionContentType(section: HomeSection): ContentType | null {
    if (section.contentType) return section.contentType;
    return section.source.kind === 'search' ? queryContentType(section.source.query) : null;
}

/** Shown on home: not hidden by the user, and of a content type they discover. */
export function sectionVisible(section: HomeSection): boolean {
    return !section.hidden && isContentTypeEnabled(sectionContentType(section));
}

/** Paged results of one saved search; shared by every section using the same query. */
export class SectionFeed {
    items = $state<NormalizedCard[]>([]);
    loading = $state(false);
    loaded = $state(false);
    error = $state<CoreError | null>(null);
    hasMore = $state(true);
    private page = 0;

    constructor(readonly query: DiscoverQuery) {}

    load() {
        if (this.loaded || this.loading) return Promise.resolve();
        return this.fetchPage(1);
    }

    retry() {
        this.loaded = false;
        this.error = null;
        return this.fetchPage(1);
    }

    more() {
        if (!this.hasMore || this.loading || !this.loaded) return Promise.resolve();
        return this.fetchPage(this.page + 1);
    }

    private async fetchPage(page: number) {
        this.loading = true;
        this.error = null;
        try {
            const res = await homeApi.discover(this.query, page);
            const type = queryContentType(this.query);
            const cards = res.map(item => normalizeDiscoverItem(item, type));
            const seen = new Set(page === 1 ? [] : this.items.map(c => c.key));
            const fresh = cards.filter(c => !seen.has(c.key));
            this.items = page === 1 ? fresh : [...this.items, ...fresh];
            this.page = page;
            this.hasMore = fresh.length > 0;
            this.loaded = true;
        } catch (err) {
            console.error('Failed to load home section', err);
            this.error = err as CoreError;
        } finally {
            this.loading = false;
        }
    }
}

class HomeState {
    layout = $state<HomeLayout | null>(null);
    activeTabId = $state<string | null>(null);
    continueItems = $state<ContinueItem[]>([]);
    loading = $state(false);
    error = $state<CoreError | null>(null);

    hasData = $derived(this.layout !== null);
    tabs = $derived(this.layout?.tabs ?? []);
    visibleTabs = $derived(this.tabs.filter(t => t.sections.some(sectionVisible)));
    activeTab = $derived<HomeTab | null>(
        this.visibleTabs.find(t => t.id === this.activeTabId) ?? this.visibleTabs[0] ?? null
    );

    private feeds = new Map<string, SectionFeed>();

    /** `defaultOnly` ignores the user's layout (TV). */
    async load({ defaultOnly = false } = {}) {
        if (!this.hasData) this.loading = true;
        this.error = null;

        try {
            const [layout, progRes] = await Promise.all([
                defaultOnly ? homeApi.getDefaultLayout() : homeApi.getLayout(),
                progressApi.getContinueWatching(CONTINUE_MAX),
            ]);
            this.setLayout(layout);
            this.continueItems = progRes.items || [];
        } catch (err) {
            console.error('Failed to load home layout', err);
            if (!this.hasData) this.error = err as CoreError;
        } finally {
            this.loading = false;
        }
    }

    async save(layout: HomeLayout) {
        this.setLayout(await homeApi.saveLayout(layout));
    }

    async reset() {
        this.setLayout(await homeApi.resetLayout());
    }

    private setLayout(layout: HomeLayout) {
        // Created here, outside any reaction: Svelte doesn't track state created inside the
        // $derived that reads it, which left the TV hero empty on a cold start.
        for (const tab of layout.tabs) {
            for (const s of tab.sections) {
                if (s.source.kind === 'search') this.feed(s.source.query);
            }
        }
        this.layout = layout;
        if (!layout.tabs.some(t => t.id === this.activeTabId)) {
            this.activeTabId = layout.tabs[0]?.id ?? null;
        }
    }

    feed(query: DiscoverQuery): SectionFeed {
        const key = JSON.stringify(query);
        let feed = this.feeds.get(key);
        if (!feed) {
            feed = new SectionFeed(query);
            this.feeds.set(key, feed);
        }
        return feed;
    }

    heroSection(tab: HomeTab | null): HomeSection | null {
        if (!tab?.hero) return null;
        return tab.sections.find(s => s.id === tab.hero && s.source.kind === 'search') ?? null;
    }

    async refreshContinueWatching() {
        try {
            const progRes = await progressApi.getContinueWatching(CONTINUE_MAX);
            this.continueItems = progRes.items || [];
        } catch (err) {
            console.error('Failed to refresh continue watching items', err);
        }
    }

    getContinueItems(mode: ContentType | null) {
        return mode ? this.continueItems.filter(item => item.contentType === mode) : this.continueItems.slice(0, CONTINUE_MAX);
    }
}

/** Of each type. */
const CONTINUE_MAX = 20;

export const homeState = new HomeState();
