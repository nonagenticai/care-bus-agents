<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';
	import type { ChatEvent } from '$lib/api/types';

	let { messages }: { messages: ChatEvent[] } = $props();

	/** The speaker label for a chat bubble: agent messages and previews vs a person's handover. */
	function bubbleSpeaker(role: string): string | null {
		if (role === 'agent' || role === 'agent_delta') return t('console.chat.agent_name');
		if (role === 'human') return t('admin.audit.actor.human');
		return null;
	}
</script>

{#each messages as m (`${m.conversation_id}|${m.role}|${m.at_ms}|${m.case_id ?? ''}|${m.text}`)}
	{const who = $derived(bubbleSpeaker(m.role))}
	{#if m.role === 'system'}
		<div class="note" dir="auto">{m.text}</div>
	{:else}
		<div class="bub {m.role === 'customer' ? 'user' : 'agent'}">
			{#if who}<b class={['bwho']}>{who}</b>{/if}
			<span class="txt" dir="auto">
				{m.text}
			</span>
		</div>
	{/if}
	{#if m.case_id}<div class="note cust">
			{t('console.chat.case_published', { case_id: m.case_id })}
		</div>{/if}
{/each}
