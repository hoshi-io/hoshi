/** The <main> that scrolls: the layout's, not one a page has inside it. */
function scroller(node: Element): Element | null {
    let main = node.closest('main');
    for (let outer = main; outer; outer = outer.parentElement?.closest('main') ?? null) main = outer;
    return main;
}

/**
 * Calls back when `node` gets within `margin` of the visible part of the page, and again when it leaves.
 * The page scrolls inside <main>, and browsers ignore the margin unless that is the observer's root.
 */
export function watchNear(node: Element, cb: (near: boolean) => void, margin: string): () => void {
    const io = new IntersectionObserver(
        (entries) => cb(entries[entries.length - 1].isIntersecting),
        { root: scroller(node), rootMargin: `${margin} 0px` }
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
