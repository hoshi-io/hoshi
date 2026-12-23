const AXIS_SLOP = 8;
/** Share of the sheet that must be dragged to open/close it, unless it was flicked. */
const SNAP_AT = 0.3;
const FLICK_PX_PER_MS = 0.4;

/** Episode list state: open/closed, and following the finger during a vertical swipe on mobile. */
export class EpisodeSheet {
    open = $state(false);
    /** Measured by the component that renders it. */
    height = $state(0);
    /** Mounted on first use, so its thumbnails aren't fetched for nothing. */
    used = $state(false);
    private drag = $state<number | null>(null);

    dragging = $derived(this.drag !== null);
    /** Visible height in px. */
    reveal = $derived(Math.max(0, Math.min(this.drag ?? (this.open ? this.height : 0), this.height)));
    fraction = $derived(this.height > 0 ? this.reveal / this.height : 0);

    private start: { x: number; y: number } | null = null;
    private last = { y: 0, t: 0 };
    private velocity = 0; // px/ms, up is positive

    toggle() {
        this.used = true;
        this.open = !this.open;
    }

    touchStart(e: TouchEvent) {
        const { clientX: x, clientY: y } = e.touches[0];
        this.start = { x, y };
        this.last = { y, t: e.timeStamp };
        this.velocity = 0;
    }

    /** True once the touch is a swipe that moves the sheet. */
    touchMove(e: TouchEvent): boolean {
        if (!this.start) return false;
        const { clientX: x, clientY: y } = e.touches[0];
        const up = this.start.y - y;

        if (this.drag === null) {
            const across = Math.abs(x - this.start.x);
            if (Math.max(across, Math.abs(up)) < AXIS_SLOP) return false;
            if (across > Math.abs(up) || (this.open ? up > 0 : up < 0)) {
                this.start = null;
                return false;
            }
            this.used = true;
        }

        this.drag = (this.open ? this.height : 0) + up;
        const dt = e.timeStamp - this.last.t;
        if (dt > 0) this.velocity = (this.last.y - y) / dt;
        this.last = { y, t: e.timeStamp };
        return true;
    }

    touchEnd() {
        this.start = null;
        if (this.drag === null) return;
        if (Math.abs(this.velocity) > FLICK_PX_PER_MS) this.open = this.velocity > 0;
        else this.open = this.fraction > (this.open ? 1 - SNAP_AT : SNAP_AT);
        this.drag = null;
    }
}
