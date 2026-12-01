<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';

	let { reason, retry }: { reason: string; retry?: () => void } = $props();
</script>

<div class="callout err" role="status">
	<strong>{t('common.unavailable')}</strong>
	<span dir="auto">{reason}</span>
	{#if retry}<span>
			<button class="btn sm" type="button" onclick={retry}>
				{t('ui.unavailable.retry')}
			</button>
		</span>{/if}
</div>
