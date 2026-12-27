/**
 * Calls back when `node` gets within `margin` of the visible part of the page, and again when it leaves.
 * The page scrolls inside <main>, and browsers ignore the margin unless that is the observer's root.
 */
export function watchNear(node: Element, cb: (near: boolean) => void, margin: string): () => void {
    const io = new IntersectionObserver(
        (entries) => cb(entries[entries.length - 1].isIntersecting),
        { root: node.closest('main'), rootMargin: `${margin} 0px` }
    );
    io.observe(node);
    return () => io.disconnect();
}

/** Calls back once, a screen and a half before `node` is scrolled to: time to fetch and show it. */
export function onceNear(node: Element, cb: () => void): () => void {
    const stop = watchNear(node, (near) => {
        if (!near) return;
        stop();
        cb();
    }, '150%');
    return stop;
}
