<script lang="ts">
    import { i18n } from '@/stores/i18n.svelte.js';
    import List from 'phosphor-svelte/lib/ListIcon';

    let {
        onclick,
        class: className = "",
    }: {
        onclick?: () => void;
        class?: string;
    } = $props();
</script>

<button
        {onclick}
        aria-label={i18n.t('content.episodes')}
        class="p-2 rounded-lg hover:bg-white/10 transition text-white shrink-0 {className}"
>
    <List class="w-5 h-5" />
</button>