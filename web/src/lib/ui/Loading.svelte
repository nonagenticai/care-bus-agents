<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';

	let { cls = 'muted' }: { cls?: string } = $props();
	const label = $derived(t('common.loading'));
</script>

<p class={cls}>{label}</p>
