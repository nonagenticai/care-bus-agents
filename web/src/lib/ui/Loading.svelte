<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';

	const label = $derived(t('common.loading'));
</script>

<p class="muted">{label}</p>
