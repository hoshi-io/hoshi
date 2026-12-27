import { crossfade as svelteCrossfade } from 'svelte/transition';
import { motionOff } from '@/utils/transitions';

type Pair = ReturnType<typeof svelteCrossfade>;

/** Svelte's crossfade, but still for hidden elements: they measure 0, so their scale would be NaN.
 *  Skipped when motion is off. */
export function crossfade(options: Parameters<typeof svelteCrossfade>[0]): Pair {
    const [send, receive] = svelteCrossfade(options);

    const skipHidden = (transition: Pair[0]): Pair[0] => (node, params) => {
        if (motionOff()) return () => ({ duration: 0 });
        const start = transition(node, params);
        return () => {
            const config = start();
            const { width, height } = node.getBoundingClientRect();
            return width && height ? config : { duration: 0 };
        };
    };

    return [skipHidden(send), skipHidden(receive)];
}
