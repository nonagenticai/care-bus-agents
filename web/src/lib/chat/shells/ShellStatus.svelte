<script lang="ts">
	import { t, type ChatLanguage } from '../messages';

	/** Screen-reader live status: the agent typing notice, or empty once the turn ends. */
	let props: { typing: boolean; agentName: string; lang: ChatLanguage; cls?: string } = $props();
</script>

<div class={props.cls} role="status">
	{props.typing ? t(props.lang, 'shell_typing', { agent: props.agentName }) : ''}
</div>
