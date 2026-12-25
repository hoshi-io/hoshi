import { goto } from '$app/navigation';
import type { AfterNavigate, BeforeNavigate } from '@sveltejs/kit';

const VIEWERS = ['/watch/', '/read/', '/read-novel/'];
const RESTORE_TIMEOUT = 1500;

const isViewer = (path: string) => VIEWERS.some((v) => path.startsWith(v));
const isDetails = (path: string) => path.startsWith('/c/');
const key = (url: URL) => url.pathname + url.search;

/** Pages behind the current one, starting at a tab. Not the browser history: leaving a viewer
 *  pushes the details page again, so going back there would reopen the viewer. */
let trail: string[] = [];
/** The browser history entry behind this one, when known. */
let previous: string | null = null;
let restoreNext = false;

const scrollTops = new Map<string, number>();

export function saveScroll(nav: BeforeNavigate, el: HTMLElement | null) {
    if (el && nav.from && !isViewer(nav.from.url.pathname)) scrollTops.set(key(nav.from.url), el.scrollTop);
}

function visit(url: URL, fromViewer = false) {
    if (isViewer(url.pathname)) return;
    if (!isDetails(url.pathname)) {
        trail = [key(url)];
        return;
    }
    const known = trail.lastIndexOf(key(url));
    if (known >= 0) trail.length = known + 1;
    // Same show under its other address (/c/<tracker>/<id> and /c/<cid>).
    else if (fromViewer && isDetails(trail.at(-1) ?? '')) trail[trail.length - 1] = key(url);
    else trail.push(key(url));
}

/** Records the navigation; returns where the new page should be scrolled to. */
export function trackNavigation({ from: origin, to, type }: AfterNavigate): number {
    if (!to) return 0;
    // On the first load SvelteKit passes a `from` without a URL, whatever its types say.
    const from = origin?.url ? origin : null;
    const fromViewer = !!from && isViewer(from.url.pathname);

    if (!trail.length && from) visit(from.url);
    visit(to.url, fromViewer);
    previous = from && type !== 'popstate' ? key(from.url) : null;

    const restore = restoreNext || type === 'popstate' || (fromViewer && isDetails(to.url.pathname));
    restoreNext = false;
    return restore ? (scrollTops.get(key(to.url)) ?? 0) : 0;
}

/** Back from a details page: to the page it was opened from. */
export function goBack() {
    const target = trail.at(-2) ?? '/';
    if (target === previous) {
        history.back();
        return;
    }
    restoreNext = true;
    goto(target);
}

/** Lists grow as they load, so keep trying until the spot exists or the user takes over. */
export function restoreScroll(el: HTMLElement, top: number, onDone: () => void): () => void {
    const deadline = performance.now() + RESTORE_TIMEOUT;
    const inputs = ['pointerdown', 'wheel', 'keydown'] as const;
    let frame = 0;

    function stop() {
        cancelAnimationFrame(frame);
        for (const name of inputs) window.removeEventListener(name, stop);
        onDone();
    }

    function step() {
        el.scrollTop = top;
        if (el.scrollTop >= top - 1 || performance.now() > deadline) {
            // The scroll event fires after this frame; it must still count as ours.
            frame = requestAnimationFrame(stop);
            return;
        }
        frame = requestAnimationFrame(step);
    }

    for (const name of inputs) window.addEventListener(name, stop, { passive: true });
    step();
    return stop;
}
