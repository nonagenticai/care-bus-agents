<script lang="ts">
	import type { Snippet } from 'svelte';

	let {
		title,
		sub,
		subDir,
		actions,
	}: {
		title: string;
		sub: string;
		subDir?: 'auto' | 'ltr' | 'rtl';
		actions?: Snippet;
	} = $props();
</script>

<header class="page-head">
	<div>
		<h1>{title}</h1>
		<p dir={subDir}>{sub}</p>
	</div>
	{#if actions}<div class="actions">{@render actions()}</div>{/if}
</header>
