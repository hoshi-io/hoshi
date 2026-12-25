<script lang="ts">
    import { proxyApi } from "@/api/proxy";

    let {
        src,
        alt = "",
        class: className = "",
        shouldBlur = false,
        imageHeaders = undefined,
    }: {
        src: string | null | undefined;
        alt?: string;
        class?: string;
        shouldBlur?: boolean;
        imageHeaders?: Record<string, string>;
    } = $props();

    let objectUrl = $state<string | null>(null);
    let isLoaded = $state(false);
    let imgEl = $state<HTMLImageElement | null>(null);

    // Plain strings, so refreshed card data with the same image doesn't restart (or cancel) the load below.
    const url = $derived(src || null);
    const referer = $derived(imageHeaders?.["referer"]);
    const origin = $derived(imageHeaders?.["origin"]);
    const userAgent = $derived(imageHeaders?.["user-agent"]);
    const hasHeaders = $derived(!!imageHeaders && Object.keys(imageHeaders).length > 0);

    $effect(() => {
        if (!url) {
            objectUrl = null;
            isLoaded = false;
            return;
        }

        const target = url;
        const headers = { referer, origin, userAgent };
        const direct = !hasHeaders;

        let revoked = false;
        let blobUrl: string | null = null;
        isLoaded = false;

        const tryDirect = () => new Promise<string>((resolve, reject) => {
            if (!direct) { reject(); return; }

            const img = new Image();
            img.onload = () => resolve(target);
            img.onerror = () => reject();
            img.src = target;
        });

        tryDirect()
            .then(loaded => { if (!revoked) objectUrl = loaded; })
            .catch(() => {
                if (revoked) return;
                proxyApi.fetch({ url: target, ...headers })
                    .then(blob => {
                        if (revoked) return;
                        blobUrl = URL.createObjectURL(blob);
                        objectUrl = blobUrl;
                    })
                    .catch(() => { if (!revoked) objectUrl = target; });
            });

        return () => {
            revoked = true;
            if (blobUrl) URL.revokeObjectURL(blobUrl);
        };
    });

    $effect(() => {
        if (imgEl && !isLoaded && imgEl.complete && imgEl.naturalWidth > 0) {
            isLoaded = true;
        }
    });
</script>

<div class="smart-image-wrapper {className}">
    {#if !isLoaded && src}
        <div class="image-skeleton"></div>
    {/if}

    {#if objectUrl}
        <img
                bind:this={imgEl}
                src={objectUrl}
                {alt}
                loading="lazy"
                onload={() => isLoaded = true}
                class="smart-image {shouldBlur ? 'is-blurred' : ''} {isLoaded ? 'is-loaded' : 'is-loading'}"
        />
    {/if}
</div>

<style>
    img { will-change: transform; }

    .smart-image-wrapper {
        position: relative;
        width: 100%;
        height: 100%;
        overflow: hidden;
        display: flex;
        align-items: center;
        justify-content: center;
        background-color: var(--color-background-secondary, hsl(var(--muted) / 0.3));
    }

    .image-skeleton {
        position: absolute;
        inset: 0;
        background-color: hsl(var(--muted) / 0.5);
        animation: pulse 2s cubic-bezier(0.4, 0, 0.6, 1) infinite;
        z-index: 1;
    }

    @keyframes pulse {
        0%, 100% { opacity: 1; }
        50% { opacity: .4; }
    }

    /* --- Image Pop Animations --- */
    .smart-image {
        width: 100%;
        height: 100%;
        object-fit: cover;
        display: block;
        transition: transform 0.5s cubic-bezier(0.34, 1.56, 0.64, 1), opacity 0.4s ease, filter 0.3s ease;
        will-change: transform, opacity;
    }

    .smart-image.is-loading {
        opacity: 0;
        transform: scale(0.92);
    }

    .smart-image.is-loaded {
        opacity: 1;
        transform: scale(1);
    }

    /* Handle blur explicitly to prevent edge-bleeding */
    .smart-image.is-blurred {
        filter: blur(16px);
        transform: scale(1.15);
    }
</style>