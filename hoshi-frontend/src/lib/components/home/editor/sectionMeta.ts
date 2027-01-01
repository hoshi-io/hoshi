import type { HomeSection } from '@/api/home/types';
import { extensions } from '@/stores/extensions.svelte.js';
import { i18n } from '@/stores/i18n.svelte.js';
import { TRACKER_NAMES } from './presets';

/** Has its own search text or filters. */
export function isFiltered(section: HomeSection): boolean {
    if (section.source.kind !== 'search' || section.source.query.kind !== 'extension') return false;
    const { query, filters } = section.source.query;
    return !!query || Object.keys(filters ?? {}).length > 0;
}

/** Where the section comes from and what's special about it, in one line. */
export function sectionMeta(section: HomeSection, hero: string | null): string {
    const src = section.source;
    let source: string;
    if (src.kind === 'builtin') source = i18n.t('home.edit.source_builtin');
    else if (src.query.kind === 'tracker') source = TRACKER_NAMES[src.query.tracker] ?? src.query.tracker;
    else {
        const extId = src.query.extension;
        source = extensions.installed.find(e => e.id === extId)?.name ?? extId;
    }
    const parts = [source];
    if (section.contentType) parts.push(i18n.t(`home.${section.contentType}`));
    if (isFiltered(section)) parts.push(i18n.t('home.edit.filtered'));
    if (hero === section.id) parts.push(i18n.t('home.edit.hero'));
    if (section.hidden) parts.push(i18n.t('home.edit.hidden'));
    return parts.join(' · ');
}
