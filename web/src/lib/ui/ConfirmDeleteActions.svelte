<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';

	let {
		confirmLabel,
		cancelLabel,
		onconfirm,
		oncancel,
	}: {
		confirmLabel: string;
		cancelLabel?: string;
		onconfirm: () => void;
		oncancel: () => void;
	} = $props();
</script>

<span>
	<button class="btn sm" type="button" onclick={onconfirm}>
		{confirmLabel}
	</button>
	<button class="btn sm" type="button" onclick={oncancel}>
		{cancelLabel ?? t('common.keep_it')}
	</button>
</span>
