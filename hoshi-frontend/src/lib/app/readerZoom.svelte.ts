import { motionOff } from "@/utils/transitions";

const MAX_SCALE = 5;
const DOUBLE_TAP_SCALE = 2.5;
/** Mouse travel (px) before a press is a drag and not a click. */
const DRAG_SLOP = 5;

type Point = { x: number; y: number };

/** Space before the content: its own at 1×, none once it fills the area. */
function lead(offset: number, area: number, size: number, scale: number) {
    return size * scale >= area ? 0 : offset * (area - size * scale) / (area - size);
}

/**
 * Zoom over the whole reading area, for both manga layouts. The area is a scroll container and its
 * first child gets scaled, so moving around is native scrolling and never leaves the pages.
 */
export class ReaderZoom {
    /** Zoomed in: taps and swipes shouldn't turn pages. */
    active = $state(false);
    /** The current touch was a pinch, or the mouse press a drag: what follows isn't a swipe or a click. */
    handled = false;

    private scale = 1;
    private area: HTMLElement | null = null;
    /** As big as the zoomed content: Chromium doesn't update the scroll range when only a transform changes. */
    private spacer: HTMLElement | null = null;
    private frame = 0;

    /** For {@attach}, on the scroll container. */
    attach = (area: HTMLElement) => {
        this.stop();
        this.area = area;
        this.scale = 1;
        this.active = false;
        const spacer = document.createElement("div");
        spacer.style.cssText = "position: absolute; top: 0; left: 0; visibility: hidden; pointer-events: none;";
        area.append(spacer);
        this.spacer = spacer;

        const listeners = new AbortController();
        const { signal } = listeners;
        area.addEventListener("touchstart", this.onTouchStart, { signal, passive: true });
        // Not passive: a pinch has to stop the native scroll.
        area.addEventListener("touchmove", this.onTouchMove, { signal, passive: false });
        area.addEventListener("touchend", this.onTouchEnd, { signal });
        area.addEventListener("touchcancel", this.onTouchEnd, { signal });
        area.addEventListener("wheel", this.onWheel, { signal, passive: false });
        area.addEventListener("pointerdown", this.onPointerDown, { signal });
        const resized = new ResizeObserver(() => this.reset());
        resized.observe(area);

        return () => {
            listeners.abort();
            resized.disconnect();
            spacer.remove();
            if (this.area !== area) return;
            this.stop();
            this.area = this.spacer = null;
            this.active = false;
        };
    };

    /** Double tap: into that spot, or back out. */
    toggle(x: number, y: number) {
        this.animateTo(this.scale > 1 ? 1 : DOUBLE_TAP_SCALE, { x, y });
    }

    reset() {
        this.stop();
        if (this.scale === 1 || !this.area) return;
        const { left, top } = this.area.getBoundingClientRect();
        this.zoom(1, this.spotAt({ x: left, y: top }), { x: left, y: top });
        this.settle();
    }

    private get content() {
        return this.area?.firstElementChild as HTMLElement | null | undefined;
    }

    /** Where a point of the screen falls in the content (0..1 of its size). */
    private spotAt({ x, y }: Point): Point {
        const rect = this.content?.getBoundingClientRect();
        if (!rect?.width || !rect.height) return { x: 0, y: 0 };
        return { x: (x - rect.left) / rect.width, y: (y - rect.top) / rect.height };
    }

    /** Scales so that `spot` of the content ends up under `at` on the screen. */
    private zoom(scale: number, spot: Point, at: Point) {
        const { area, content, spacer } = this;
        if (!area || !content || !spacer) return;
        const { offsetLeft, offsetTop, offsetWidth, offsetHeight } = content;
        const width = offsetWidth * scale;
        const height = offsetHeight * scale;
        const left = lead(offsetLeft, area.clientWidth, offsetWidth, scale);
        const top = lead(offsetTop, area.clientHeight, offsetHeight, scale);
        const view = area.getBoundingClientRect();

        this.scale = scale;
        this.active = scale > 1;
        content.style.transformOrigin = "0 0";
        content.style.transform = scale === 1
            ? ""
            : `translate(${left - offsetLeft}px, ${top - offsetTop}px) scale(${scale})`;
        spacer.style.width = scale === 1 ? "0" : `${width}px`;
        spacer.style.height = scale === 1 ? "0" : `${height}px`;
        area.scrollLeft = left + spot.x * width - (at.x - view.left);
        area.scrollTop = top + spot.y * height - (at.y - view.top);
    }

    private animateTo(target: number, at: Point) {
        this.stop();
        const spot = this.spotAt(at);
        const from = this.scale;
        const start = performance.now();
        const step = (now: number) => {
            const t = motionOff() ? 1 : Math.min(1, Math.max(0, now - start) / 220);
            this.zoom(t === 1 ? target : from + (target - from) * (1 - (1 - t) ** 3), spot, at);
            if (t < 1) this.frame = requestAnimationFrame(step);
            else this.settle();
        };
        this.begin();
        step(start);
    }

    /** Its own layer only while moving: kept, the zoomed page would stay blurry. */
    private begin() {
        if (this.content) this.content.style.willChange = "transform";
    }

    private settle() {
        if (this.content) this.content.style.willChange = "";
    }

    private stop() {
        cancelAnimationFrame(this.frame);
    }

    // ---- pinch ----
    private pinch: { distance: number; scale: number; spot: Point } | null = null;

    private static fingers({ touches: [a, b] }: TouchEvent) {
        return {
            distance: Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY) || 1,
            middle: { x: (a.clientX + b.clientX) / 2, y: (a.clientY + b.clientY) / 2 },
        };
    }

    private onTouchStart = (e: TouchEvent) => {
        if (e.touches.length === 1) this.handled = false;
        if (e.touches.length !== 2) return;
        this.stop();
        this.handled = true;
        const { distance, middle } = ReaderZoom.fingers(e);
        this.pinch = { distance, scale: this.scale, spot: this.spotAt(middle) };
        this.begin();
    };

    private onTouchMove = (e: TouchEvent) => {
        if (!this.pinch || e.touches.length !== 2) return;
        if (e.cancelable) e.preventDefault();
        const { distance, middle } = ReaderZoom.fingers(e);
        const scale = this.pinch.scale * distance / this.pinch.distance;
        this.zoom(Math.min(MAX_SCALE, Math.max(1, scale)), this.pinch.spot, middle);
    };

    private onTouchEnd = (e: TouchEvent) => {
        if (!this.pinch || e.touches.length >= 2) return;
        this.pinch = null;
        this.settle();
    };

    // ---- mouse ----
    /** Ctrl + wheel, which is also how Chromium reports a trackpad pinch. */
    private onWheel = (e: WheelEvent) => {
        if (!e.ctrlKey && !e.metaKey) return;
        e.preventDefault();
        this.stop();
        const at = { x: e.clientX, y: e.clientY };
        const factor = Math.exp(-Math.min(25, Math.max(-25, e.deltaY)) / 100);
        this.zoom(Math.min(MAX_SCALE, Math.max(1, this.scale * factor)), this.spotAt(at), at);
    };

    private onPointerDown = (e: PointerEvent) => {
        if (e.pointerType !== "mouse") return;
        this.handled = false;
        const { area } = this;
        if (!area || !this.active || e.button !== 0) return;
        const { scrollLeft, scrollTop } = area;
        const drag = new AbortController();
        window.addEventListener("pointermove", (move) => {
            const dx = move.clientX - e.clientX;
            const dy = move.clientY - e.clientY;
            if (!this.handled && Math.hypot(dx, dy) < DRAG_SLOP) return;
            this.handled = true;
            area.scrollTo(scrollLeft - dx, scrollTop - dy);
        }, { signal: drag.signal });
        for (const end of ["pointerup", "pointercancel"]) {
            window.addEventListener(end, () => drag.abort(), { signal: drag.signal });
        }
    };
}
