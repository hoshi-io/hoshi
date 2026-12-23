/** Reading position as a share (0..1) of the text's characters: the same in any font size or layout. */

type TextIndex = { nodes: Text[]; starts: number[]; total: number };

function indexText(root: Element): TextIndex {
    const nodes: Text[] = [];
    const starts: number[] = [];
    let total = 0;
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
        const node = walker.currentNode as Text;
        if (!node.data.trim()) continue;
        nodes.push(node);
        starts.push(total);
        total += node.length;
    }
    return { nodes, starts, total };
}

/** First index in 0..count for which `test` is true (it must stay true from there on). */
function firstWhere(count: number, test: (i: number) => boolean): number {
    let lo = 0;
    let hi = count;
    while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (test(mid)) hi = mid;
        else lo = mid + 1;
    }
    return lo;
}

/** Collapsed whitespace has no box, so this takes the next character that does. */
function charRect(node: Text, offset: number): DOMRect {
    const range = document.createRange();
    for (let i = offset; i < node.length; i++) {
        range.setStart(node, i);
        range.setEnd(node, i + 1);
        const rect = range.getClientRects()[0];
        if (rect?.height) return rect;
    }
    range.selectNodeContents(node);
    const rects = range.getClientRects();
    return rects[rects.length - 1] ?? node.parentElement!.getBoundingClientRect();
}

/** Position of the first character whose box is `inView` (true from there to the end). Null without text. */
export function textPosition(root: Element, inView: (rect: DOMRect) => boolean): number | null {
    const { nodes, starts, total } = indexText(root);
    if (total === 0) return null;
    const n = firstWhere(nodes.length, (i) => inView(charRect(nodes[i], nodes[i].length - 1)));
    if (n === nodes.length) return 1;
    return (starts[n] + firstWhere(nodes[n].length, (i) => inView(charRect(nodes[n], i)))) / total;
}

/** Box of the character at `position`. Null without text. */
export function textRect(root: Element, position: number): DOMRect | null {
    const { nodes, starts, total } = indexText(root);
    if (total === 0) return null;
    const char = Math.min(total - 1, Math.round(position * total));
    const n = firstWhere(starts.length, (i) => starts[i] > char) - 1;
    return charRect(nodes[n], char - starts[n]);
}
