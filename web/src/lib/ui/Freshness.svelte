<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';

	let {
		resource,
	}: { resource: { refreshing: boolean; updatedAt: Date | null; refresh: () => Promise<void> } } = $props();
</script>

<div class="row">
	<button class="btn sm" disabled={resource.refreshing} onclick={() => resource.refresh()}>
		{resource.refreshing ? t('shell.freshness.refreshing') : t('shell.freshness.refresh')}
	</button><span class="muted" role="status">
		{resource.updatedAt
			? t('shell.freshness.updated', { time: resource.updatedAt.toLocaleTimeString() })
			: t('shell.freshness.not_yet')}
	</span>
</div>
