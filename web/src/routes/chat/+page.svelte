<script lang="ts">
	import { onDestroy } from 'svelte';
	import { page } from '$app/state';
	import { setQuery } from '$lib/query';
	import { api } from '$lib/app.svelte';
	import { getToken } from '$lib/auth/keycloak';
	import { ChatSession } from '$lib/chat/session.svelte';
	import { chatLines, loadLook, type Look } from '$lib/chat/looks';
	import { t, type ChatKey } from '$lib/chat/messages';
	import LookSwitcher from '$lib/chat/LookSwitcher.svelte';
	import SendNotices from '$lib/chat/SendNotices.svelte';
	import TeamsShell from '$lib/chat/shells/TeamsShell.svelte';
	import SlackShell from '$lib/chat/shells/SlackShell.svelte';
	import WhatsAppShell from '$lib/chat/shells/WhatsAppShell.svelte';

	const SHELLS = { teams: TeamsShell, slack: SlackShell, whatsapp: WhatsAppShell };

	let look = $state<Look>(loadLook());
	let text = $state('');

	function urlConversation(): string | null {
		try {
			return page.url.searchParams.get('conversation') || null;
		} catch {
			return null;
		}
	}
	/** Keeps `?conversation=` in step with the open conversation, so the link resumes it. */
	function writeUrl(id: string | null) {
		if (urlConversation() === id) return;
		try {
			void setQuery({ conversation: id ?? '' }, { resetPage: false }).catch(() => {});
		} catch {
			/* router not ready: sessionStorage still carries the id */
		}
	}

	// The same conversation API as the console (job-scoped through client.ts), without the bus traces.
	const chat = new ChatSession({
		api,
		token: getToken,
		storageKey: 'carebus.chat.conversation',
		readUrl: urlConversation,
		writeUrl,
		trace: false,
	});
	const lines = $derived(chatLines(chat.store.chat, chat.outbox.items));
	const Shell = $derived(SHELLS[look]);
	const lang = $derived(chat.language);
	const lookName = $derived(t(lang, ('look_' + look) as ChatKey));
	const feedLabel = $derived(t(lang, ('feed_' + chat.feedStatus) as ChatKey));

	function send() {
		if (chat.send(text)) text = '';
	}

	onDestroy(() => chat.destroy());
	void chat.start();
</script>

<div class="chat-page">
	<div class="chat-bar">
		<div class="chat-title">
			<h1>{t(lang, 'title')}</h1>
			<p class="muted">
				{t(lang, 'subtitle', {
					name: chat.customer?.name ? t(lang, 'name_suffix', { name: chat.customer.name }) : '',
					look: lookName,
					status: '',
				})}<span class="conn" data-s={chat.feedStatus} role="status">{feedLabel}</span>
			</p>
		</div>
		<div class="chat-actions">
			<LookSwitcher bind:look {lang} />
			<button class="btn sm" type="button" onclick={() => chat.reset()}>
				{t(lang, 'new_conversation')}
			</button>
		</div>
	</div>
	<div class="chat-stage">
		<Shell
			{lines}
			typing={chat.inFlight}
			agentName={t(lang, 'agent')}
			{lang}
			customerName={chat.customer?.name ?? t(lang, 'you')}
			bind:text
			locked={chat.unknown}
			onsend={send}
		>
			{#snippet notice()}
				<SendNotices {chat} {lang} />
			{/snippet}
		</Shell>
	</div>
</div>

<style>
	.chat-page {
		display: grid;
		gap: 14px;
		min-width: 0;
	}
	.chat-bar {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		justify-content: space-between;
		gap: 10px 16px;
	}
	.chat-title h1 {
		margin: 0;
		font-size: 20px;
	}
	.chat-title p {
		margin: 2px 0 0;
		font-size: 13px;
	}
	.chat-actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}
	.chat-stage {
		height: max(460px, calc(100dvh - 230px));
		border: 1px solid var(--line);
		border-radius: 10px;
		overflow: hidden;
		min-width: 0;
	}
	.conn[data-s='open'] {
		color: var(--ok);
	}
	.conn[data-s='retrying'] {
		color: var(--warn);
	}
</style>
