<script lang="ts">
	import { t, type ChatLanguage } from './messages';
	import type { ChatSession } from './session.svelte';

	/** The console's resend affordances: an unknown outcome, a rejected send, a conversation that did not load. */
	let { chat, lang }: { chat: ChatSession; lang: ChatLanguage } = $props();
</script>

{#if chat.unknown}
	<div class="cn err" role="alert">
		{t(lang, 'notice_unknown')}
		<div class="cn-row">
			<button class="btn sm" type="button" onclick={() => chat.retry()}>{t(lang, 'notice_reload')}</button>
			<button class="btn sm" type="button" onclick={() => chat.resendAnyway()}>
				{t(lang, 'notice_resend')}
			</button>
			<button class="btn sm" type="button" onclick={() => chat.discard()}>{t(lang, 'notice_discard')}</button>
		</div>
	</div>
{:else if chat.failedSend}
	<div class="cn err">
		{t(lang, 'notice_not_sent', { error: chat.outbox.error ?? t(lang, 'notice_not_sent_fallback') })}
		<div class="cn-row">
			<button class="btn sm" type="button" onclick={() => chat.retrySend()}>{t(lang, 'notice_retry')}</button>
			<button class="btn sm" type="button" onclick={() => chat.discard()}>{t(lang, 'notice_discard')}</button>
		</div>
	</div>
{/if}
{#if chat.error}
	<div class="cn err" role="status">
		{t(lang, 'notice_unavailable', { error: chat.error })}
		<div class="cn-row">
			<button class="btn sm" type="button" onclick={() => chat.retry()}>
				{chat.conversationId || chat.unreachable ? t(lang, 'notice_reload') : t(lang, 'notice_start')}
			</button>
		</div>
	</div>
{/if}

<style>
	.cn {
		margin-bottom: 8px;
		padding: 8px 12px;
		border-radius: 8px;
		font: 13px/1.45 var(--sans);
		background: var(--panel);
		color: var(--fg);
		border: 1px solid var(--line);
	}
	.cn.err {
		border-color: color-mix(in srgb, var(--err) 45%, transparent);
		background: color-mix(in srgb, var(--err) 8%, var(--panel));
	}
	.cn-row {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin-top: 6px;
	}
</style>
