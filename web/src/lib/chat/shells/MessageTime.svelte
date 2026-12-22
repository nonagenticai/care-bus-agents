<script lang="ts">
	import { formatTime } from '../looks';
	import type { ChatLanguage } from '../messages';

	/** The message's clock time, when it has been stored (null while still in the outbox). */
	let { at, lang, cls }: { at: number | null; lang: ChatLanguage; cls?: string } = $props();
</script>

{#if at !== null}<time class={cls}>{formatTime(at, lang)}</time>{/if}
