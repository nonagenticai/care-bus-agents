<script lang="ts">
	import { t, type ChatLanguage } from '../messages';

	/** Screen-reader live status: the agent typing notice, or empty once the turn ends. */
	let {
		typing,
		agentName,
		lang,
		cls,
	}: { typing: boolean; agentName: string; lang: ChatLanguage; cls?: string } = $props();
	const status = $derived(typing ? t(lang, 'shell_typing', { agent: agentName }) : '');
</script>

<div class={cls} role="status">
	{#if status}{status}{/if}
</div>
