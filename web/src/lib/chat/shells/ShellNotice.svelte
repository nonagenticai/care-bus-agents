<script lang="ts">
	import type { Snippet } from 'svelte';

	/** The optional notice slot above the composer (send failures, unknown outcomes, load errors). */
	let { notice, cls }: { notice?: Snippet; cls?: string } = $props();
</script>

{#if notice}<div class={cls}>{@render notice()}</div>{/if}
