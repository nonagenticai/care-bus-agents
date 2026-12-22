<script lang="ts">
	import type { EventLink } from '$lib/console/bus';
	import type { StringKey } from '$lib/i18n/messages';
	import { t } from '$lib/i18n/locale.svelte';

	let {
		found,
		emptyKey,
		cls,
		dir,
		emptyCls,
	}: {
		found: EventLink[];
		emptyKey: StringKey;
		cls: string;
		dir?: 'auto' | 'ltr' | 'rtl';
		emptyCls?: string;
	} = $props();
</script>

{#if found.length}
	<div class={cls}>
		{#each found as l (l.kind + l.label)}
			<a href={l.href} {dir}>{l.kind}: {l.label}</a>
		{/each}
	</div>
{:else}
	<p class={emptyCls}>{t(emptyKey)}</p>
{/if}
