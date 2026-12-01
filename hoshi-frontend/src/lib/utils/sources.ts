import type { Extension } from "@/api/extensions/types";
import type { FullContent } from "@/api/content/types";
import { appConfig } from "@/stores/config.svelte.js";
import { i18n } from "@/stores/i18n.svelte.js";

export interface SourceItem {
    value: string;
    label: string;
    /** "Linked", "18+" or both, shown next to the label. */
    hint?: string;
    linked: boolean;
    nsfw: boolean;
}

/**
 * Which extensions a content page offers as sources, in display order:
 * linked ones first, adult ones last on safe content.
 *
 * Hidden: derived-only extensions on tracker entries (they can only create
 * their own entries), and adult extensions on safe content while adult
 * content is off. Anything already linked stays, so a link can be removed.
 */
export function sourceItems(candidates: Extension[], content: FullContent | null): SourceItem[] {
    const linked = new Set(content?.extensionSources?.map(s => s.extensionName) ?? []);
    const isDerived = !!content && content.trackerMappings.length === 0;
    const contentNsfw = !!content?.content.nsfw;
    const showAdult = !!appConfig.data?.general?.showAdultContent;

    const visible = candidates.filter(ext => {
        if (linked.has(ext.id)) return true;
        if (ext.skip_default_processing && !isDerived) return false;
        if (ext.nsfw && !contentNsfw && !showAdult) return false;
        return true;
    });

    const rank = (ext: Extension) =>
        (linked.has(ext.id) ? 0 : 2) + (ext.nsfw && !contentNsfw ? 1 : 0);

    return visible
        .map(ext => {
            const duplicate = visible.some(e => e.id !== ext.id && e.name === ext.name);
            const isLinked = linked.has(ext.id);
            const hints = [
                isLinked ? i18n.t("content.source_linked") : null,
                ext.nsfw ? "18+" : null,
            ].filter(Boolean);
            return {
                ext,
                item: {
                    value: ext.id,
                    label: duplicate && ext.source ? `${ext.name} (${ext.source})` : ext.name,
                    hint: hints.length ? hints.join(" · ") : undefined,
                    linked: isLinked,
                    nsfw: ext.nsfw,
                },
            };
        })
        .sort((a, b) => rank(a.ext) - rank(b.ext) || a.item.label.localeCompare(b.item.label))
        .map(x => x.item);
}

/** The extension that created a derived entry: its oldest source. */
export function creatorSource(content: FullContent | null): string | null {
    if (!content || content.trackerMappings.length > 0) return null;
    const sources = [...(content.extensionSources ?? [])].sort((a, b) => a.createdAt - b.createdAt);
    return sources[0]?.extensionName ?? null;
}

/**
 * Preselected source: the one last used for this entry, else the extension
 * that created a derived entry, else a linked one (never an adult one on safe
 * content), else the first safe one.
 */
export function defaultSource(items: SourceItem[], content: FullContent | null, lastExtension?: string | null): string | null {
    const has = (id: string | null | undefined) => !!id && items.some(i => i.value === id);
    const safeContent = !content?.content.nsfw;

    if (has(lastExtension)) return lastExtension!;
    const creator = creatorSource(content);
    if (has(creator)) return creator;

    const linked = items.find(i => i.linked && !(i.nsfw && safeContent));
    if (linked) return linked.value;

    return (items.find(i => !(i.nsfw && safeContent)) ?? items[0])?.value ?? null;
}

/** A link can go unless it is the only thing a derived entry loads from. */
export function canUnlink(content: FullContent | null, extId: string | null): boolean {
    if (!content || !extId) return false;
    const sources = content.extensionSources ?? [];
    if (!sources.some(s => s.extensionName === extId)) return false;
    return content.trackerMappings.length > 0 || sources.length > 1;
}
