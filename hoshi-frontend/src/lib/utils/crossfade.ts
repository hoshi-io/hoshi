import { crossfade as svelteCrossfade } from 'svelte/transition';

type Pair = ReturnType<typeof svelteCrossfade>;

/** Svelte's crossfade, but still for hidden elements: they measure 0, so their scale would be NaN. */
export function crossfade(options: Parameters<typeof svelteCrossfade>[0]): Pair {
    const [send, receive] = svelteCrossfade(options);

    const skipHidden = (transition: Pair[0]): Pair[0] => (node, params) => {
        const start = transition(node, params);
        return () => {
            const config = start();
            const { width, height } = node.getBoundingClientRect();
            return width && height ? config : { duration: 0 };
        };
    };

    return [skipHidden(send), skipHidden(receive)];
}
