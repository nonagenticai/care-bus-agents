<script lang="ts">
	import type { BusEvent } from '$lib/api/types';
	import { plain, summary } from '$lib/console/bus';
	import type { StringKey } from '$lib/i18n/messages';
	import { t } from '$lib/i18n/locale.svelte';

	let {
		event,
		noSummaryKey,
		dir,
	}: {
		event: BusEvent;
		noSummaryKey: StringKey;
		dir?: 'auto' | 'ltr' | 'rtl';
	} = $props();
</script>

<p class="plain" dir="auto">
	{plain(event) || t(noSummaryKey)}
</p>
{#if summary(event)}<p {dir}>{summary(event)}</p>{/if}
