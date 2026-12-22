<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';

	let {
		loading,
		onclick,
		label,
		small = false,
	}: {
		loading: boolean;
		onclick: () => void;
		label: string;
		small?: boolean;
	} = $props();
</script>

<button class={small ? 'btn sm' : 'btn'} type="button" disabled={loading} {onclick}>
	{loading ? t('common.loading') : label}
</button>
