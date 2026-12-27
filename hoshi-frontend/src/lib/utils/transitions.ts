import * as svelte from 'svelte/transition';
import { flip as svelteFlip } from 'svelte/animate';
import { themeManager } from '@/stores/theme.svelte';

export type { SlideParams } from 'svelte/transition';

const reducedMotion =
    typeof matchMedia !== 'undefined' ? matchMedia('(prefers-reduced-motion: reduce)') : null;

/** Performance mode, or the OS "reduce motion" setting. */
export const motionOff = () => themeManager.performance || (reducedMotion?.matches ?? false);

/** For scrollTo and friends: an explicit 'smooth' ignores the CSS that turns it off. */
export const scrollBehavior = (): ScrollBehavior => (motionOff() ? 'auto' : 'smooth');

// Svelte's transitions run through element.animate(), which CSS can't turn off. Without a
// duration it skips them entirely, so import them from here and not from svelte/transition.
function skippable<A extends unknown[], C extends svelte.TransitionConfig>(transition: (...args: A) => C) {
    return (...args: A): C | { duration: number } => (motionOff() ? { duration: 0 } : transition(...args));
}

export const fade = skippable(svelte.fade);
export const fly = skippable(svelte.fly);
export const slide = skippable(svelte.slide);
export const scale = skippable(svelte.scale);
export const draw = skippable(svelte.draw);
export const flip = skippable(svelteFlip);
