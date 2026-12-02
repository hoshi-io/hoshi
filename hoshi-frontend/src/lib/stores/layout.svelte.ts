import type { Snippet } from 'svelte';
import { type as osType } from '@tauri-apps/plugin-os';

export type ListEditorPayload = {
    cid: string;
    title: string;
    contentType: string;
    coverImage?: string;
    headers?: Record<string, string>;
};


function detectMobileOs() {
    try { return ["android", "ios"].includes(osType()); } catch { return false; }
}

export const COMPACT_QUERY = "(max-width: 767.98px)";

export const layoutState = $state({
    title: "Hoshi",
    showBack: false,
    backUrl: null as string | null,
    headerAction: undefined as Snippet | undefined,

    // layout / device
    isMobile: false,
    // Phone-sized screen: drawers instead of dialogs/popovers. Tablets aren't compact, even though they're touch.
    isCompact: typeof window !== "undefined" && window.matchMedia(COMPACT_QUERY).matches,
    isTouchDevice: false,   // set by the initApp callback (root layout)
    isMobileOs: detectMobileOs(),   // Android/iOS, whatever the screen size: no desktop-only features (IDE, Discord)
    isAndroidTv: false,     // the physical device is an Android TV (plugin check)
    isTV: false,            // the TV layout is showing (derived from the /tv route in root)

    // modals
    switchProfileOpen: false,
    listEditor: null as ListEditorPayload | null,
    listEditorOpen: false,
});

export function openListEditor(payload: ListEditorPayload) {
    layoutState.listEditor = payload;
    layoutState.listEditorOpen = true;
}