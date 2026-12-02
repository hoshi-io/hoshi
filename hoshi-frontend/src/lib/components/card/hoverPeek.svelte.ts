import { layoutState } from "@/stores/layout.svelte";

export const HOVER_DELAY = 420;

export class HoverPeek {
    private key = $state<string | null>(null);
    private timer: ReturnType<typeof setTimeout> | undefined;

    get active() {
        return this.key !== null;
    }

    is(key: string) {
        return this.key === key;
    }

    enter = (key = "") => {
        if (layoutState.isMobile) return;
        clearTimeout(this.timer);
        this.timer = setTimeout(() => (this.key = key), HOVER_DELAY);
    };

    leave = () => {
        clearTimeout(this.timer);
        this.key = null;
    };

    destroy() {
        clearTimeout(this.timer);
    }
}
