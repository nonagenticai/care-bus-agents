<script lang="ts">
	import { initials, type Look } from '../looks';
	import { ICON } from '../icons';
	import { t, type ChatKey } from '../messages';
	import { fromAction } from 'svelte/attachments';
	import { stick, type ShellProps } from './types';
	import './shell.css';
	import Avatar from './Avatar.svelte';
	import ComposerInput from './ComposerInput.svelte';
	import MessageTime from './MessageTime.svelte';
	import PendingState from './PendingState.svelte';
	import SendButton from './SendButton.svelte';
	import SenderName from './SenderName.svelte';
	import ShellNotice from './ShellNotice.svelte';
	import ShellStatus from './ShellStatus.svelte';
	import SystemLine from './SystemLine.svelte';
	import TypingDots from './TypingDots.svelte';

	let {
		look,
		lines,
		typing,
		agentName,
		lang,
		customerName,
		text = $bindable(),
		locked,
		onsend,
		notice,
	}: ShellProps & { look: Look } = $props();
	/** Read ticks: one grey tick while sending, two grey once stored, two blue once the agent has answered. */
	const TICK = $derived({
		read: { icon: ICON.checks, label: t(lang, 'tick_read') },
		sent: { icon: ICON.checks, label: t(lang, 'tick_delivered') },
		sending: { icon: ICON.check, label: t(lang, 'tick_sending') },
		queued: { icon: ICON.clock, label: t(lang, 'tick_queued') },
		failed: { icon: ICON.alert, label: t(lang, 'tick_not_sent') },
		unknown: { icon: ICON.alert, label: t(lang, 'tick_unknown') },
	});
</script>

{#if look === 'slack'}
	<div class="sk-host" data-look="slack">
		<div class="sk">
			<section class="sk-main" aria-label={t(lang, 'shell_conversation_aria', { agent: agentName })}>
				<header class="sk-head">
					<div class="sk-title"><span class="sk-hash" aria-hidden="true">#</span> support</div>
					<div class="sk-topic">{t(lang, 'shell_slack_topic')}</div>
				</header>
				<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
				<div
					class="sk-log"
					role="log"
					aria-live="polite"
					aria-relevant="additions"
					tabindex="0"
					{@attach fromAction(stick, () => lines.length + (typing ? 0.5 : 0))}
				>
					<div class="sk-intro">
						<div class="sk-intro-hash" aria-hidden="true">#</div>
						<h3>{t(lang, 'shell_slack_intro_title')}</h3>
						<p>{t(lang, 'shell_slack_intro_body', { agent: agentName })}</p>
					</div>
					{#each lines as m (m.key)}
						{#if m.role === 'system'}
							<SystemLine cls="sk-sys" text={m.text} />
						{:else}
							{const you = $derived(m.role === 'customer')}
							<div
								class={['sk-line', { failed: m.status === 'failed' || m.status === 'unknown' }]}
								data-testid="chat-message"
								data-role={m.role}
								data-status={m.status}
							>
								<Avatar cls={you ? 'sk-ava you' : 'sk-ava'} name={you ? customerName : agentName} />
								<div class="sk-line-body">
									<div class="sk-line-head">
										<SenderName cls="sk-sender" {you} {customerName} {agentName} />
										<MessageTime cls="sk-ts" at={m.at} {lang} />
										<PendingState cls="sk-state" status={m.status} {lang} />
									</div>
									<div class="sk-text" dir="auto">{m.text}</div>
								</div>
							</div>
						{/if}
					{/each}
					{#if typing}
						<div class="sk-line" data-testid="chat-typing">
							<Avatar cls="sk-ava" name={agentName} />
							<div class="sk-line-body">
								<div class="sk-line-head">
									<SenderName cls="sk-sender" you={false} {customerName} {agentName} />
								</div>
								<div class="sk-typing">
									<i></i><i></i><i></i>
									{t(lang, 'shell_typing_short')}
								</div>
							</div>
						</div>
					{/if}
				</div>
				<ShellStatus cls="sk-sr" {typing} {agentName} {lang} />
				<ShellNotice cls="sk-notice" {notice} />
				<form
					class="sk-compose"
					onsubmit={(e) => {
						e.preventDefault();
						onsend();
					}}
				>
					<ComposerInput bind:text {lang} {onsend} placeholderKey="shell_compose_slack" />
					<div class="sk-foot">
						<span class="sk-hint">{t(lang, 'shell_send_hint')}</span>
						<SendButton cls="sk-send" {locked} {text} {lang} />
					</div>
				</form>
			</section>
		</div>
	</div>
{:else if look === 'teams'}
	<div class="tm-host" data-look="teams">
		<div class="tm">
			<section class="tm-conv" aria-label={t(lang, 'shell_conversation_aria', { agent: agentName })}>
				<header class="tm-head">
					<div class="tm-ava bot lg">{initials(agentName)}</div>
					<div class="tm-head-meta">
						<span class="tm-head-name">{agentName}</span>
						<span class="tm-head-sub">
							{typing ? t(lang, 'shell_typing_teams') : t(lang, 'shell_available_teams')}
						</span>
					</div>
				</header>
				<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
				<div
					class="tm-log"
					role="log"
					aria-live="polite"
					aria-relevant="additions"
					tabindex="0"
					{@attach fromAction(stick, () => lines.length + (typing ? 0.5 : 0))}
				>
					{#each lines as m (m.key)}
						{#if m.role === 'system'}
							<SystemLine cls="tm-sys" text={m.text} />
						{:else}
							{const you = $derived(m.role === 'customer')}
							<div
								class={['tm-msg', { you: you, failed: m.status === 'failed' || m.status === 'unknown' }]}
								data-testid="chat-message"
								data-role={m.role}
								data-status={m.status}
							>
								{#if !you}<Avatar cls="tm-ava bot sm" name={agentName} />{/if}
								<div class="tm-body">
									<div class="tm-meta">
										<SenderName cls="tm-name" {you} {customerName} {agentName} />
										<MessageTime cls="tm-time" at={m.at} {lang} />
										<PendingState cls="tm-state" status={m.status} {lang} />
									</div>
									<div class="tm-bubble"><span class="tm-txt" dir="auto">{m.text}</span></div>
								</div>
								{#if you}<Avatar cls="tm-ava you sm" name={customerName} />{/if}
							</div>
						{/if}
					{/each}
					{#if typing}
						<div class="tm-msg" data-testid="chat-typing">
							<Avatar cls="tm-ava bot sm" name={agentName} />
							<div class="tm-body">
								<TypingDots cls="tm-bubble tm-typing" />
							</div>
						</div>
					{/if}
				</div>
				<ShellStatus cls="tm-sr" {typing} {agentName} {lang} />
				<ShellNotice cls="tm-notice" {notice} />
				<form
					class="tm-compose"
					onsubmit={(e) => {
						e.preventDefault();
						onsend();
					}}
				>
					<div class="tm-compose-row">
						<ComposerInput bind:text {lang} {onsend} />
						<SendButton cls="tm-send" {locked} {text} {lang} />
					</div>
				</form>
			</section>
		</div>
	</div>
{:else}
	<div class="wa-host" data-look="whatsapp">
		<div class="wa">
			<section class="wa-conv" aria-label={t(lang, 'shell_conversation_aria', { agent: agentName })}>
				<header class="wa-head">
					<Avatar cls="wa-ava sm" name={agentName} />
					<div class="wa-head-meta">
						<span class="wa-head-name">{agentName}</span>
						<span class="wa-head-sub">
							{typing ? t(lang, 'shell_typing_wa') : t(lang, 'shell_online_wa')}
						</span>
					</div>
					<svg class="wa-ic" viewBox="0 0 24 24" aria-hidden="true"><path d={ICON.search} /></svg>
					<svg class="wa-ic" viewBox="0 0 24 24" aria-hidden="true"><path d={ICON.more} /></svg>
				</header>
				<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
				<div
					class="wa-log"
					role="log"
					aria-live="polite"
					aria-relevant="additions"
					tabindex="0"
					{@attach fromAction(stick, () => lines.length + (typing ? 0.5 : 0))}
				>
					<div class="wa-banner">
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d={ICON.lock} /></svg>
						{t(lang, 'shell_wa_banner')}
					</div>
					{#each lines as m (m.key)}
						{#if m.role === 'system'}
							<SystemLine cls="wa-sys" text={m.text} />
						{:else}
							{const you = $derived(m.role === 'customer')}
							<div
								class={['wa-line', { you: you, failed: m.status === 'failed' || m.status === 'unknown' }]}
								data-testid="chat-message"
								data-role={m.role}
								data-status={m.status}
							>
								<div class="wa-bubble">
									<span class="wa-sr">{you ? customerName : agentName}:</span>
									<span class="wa-txt" dir="auto">{m.text}</span>
									<span class="wa-stamp">
										<MessageTime at={m.at} {lang} />
										{#if m.at === null && (m.status === 'queued' || m.status === 'failed' || m.status === 'unknown')}<span>
												{t(lang, ('pending_' + m.status) as ChatKey)}
											</span>{/if}
										{#if you}
											<span
												class="wa-ticks"
												data-state={m.status}
												data-testid="chat-ticks"
												role="img"
												aria-label={TICK[m.status].label}
											>
												<svg viewBox="0 0 24 24" aria-hidden="true"><path d={TICK[m.status].icon} /></svg>
											</span>
										{/if}
									</span>
								</div>
							</div>
						{/if}
					{/each}
					{#if typing}
						<div class="wa-line" data-testid="chat-typing">
							<TypingDots cls="wa-bubble wa-typing" />
						</div>
					{/if}
				</div>
				<ShellStatus cls="wa-sr" {typing} {agentName} {lang} />
				<ShellNotice cls="wa-notice" {notice} />
				<form
					class="wa-compose"
					onsubmit={(e) => {
						e.preventDefault();
						onsend();
					}}
				>
					<ComposerInput bind:text {lang} {onsend} />
					<SendButton cls="wa-send" {locked} {text} {lang} />
				</form>
			</section>
		</div>
	</div>
{/if}

<style>
	.sk-host {
		/* Slack-style palette: light, dark (follows the app theme through color-scheme). */
		--sk-bg: light-dark(#ffffff, #1a1d21);
		--sk-fg: light-dark(#1d1c1d, #d1d2d3);
		--sk-brand: light-dark(#4a154b, #6a2a6b);
		--sk-you: light-dark(#2eb67d, #1f8a5c);
		--sk-line: light-dark(#e2e2e2, #35373b);
		--sk-muted: light-dark(#616061, #ababad);
		--sk-hover: light-dark(#f8f8f8, #222529);
		--sk-intro: light-dark(#efefef, #222529);
		--sk-compose-line: light-dark(#8d8d8d, #565856);
		--sk-compose-focus: light-dark(#1d1c1d, #d1d2d3);
		--sk-input: light-dark(#ffffff, #222529);
		--sk-send: light-dark(#007a5a, #007a5a);
		--sk-send-hover: light-dark(#148567, #148567);
		--sk-send-off-bg: light-dark(#e8e8e8, #2c2e33);
		--sk-send-off-fg: light-dark(#a0a0a0, #6a6c70);
		--sk-typing: light-dark(#9a9a9a, #7a7a7a);
		--sk-err: light-dark(#b8312f, #f0827f);
	}
	.sk-head {
		padding: 11px 20px;
		border-bottom: 1px solid var(--sk-line);
	}
	.sk-title {
		font-weight: 900;
		font-size: 18px;
	}
	.sk-hash {
		color: var(--sk-muted);
	}
	.sk-topic {
		font-size: 13px;
		color: var(--sk-muted);
		margin-top: 2px;
	}
	.sk-log {
		padding: 16px 0 8px;
	}
	.sk-intro {
		padding: 18px 20px 22px;
	}
	.sk-intro-hash {
		width: 44px;
		height: 44px;
		border-radius: 10px;
		background: var(--sk-intro);
		display: flex;
		align-items: center;
		justify-content: center;
		font-size: 26px;
		font-weight: 800;
		margin-bottom: 10px;
	}
	.sk-intro h3 {
		margin: 0 0 4px;
		font-size: 22px;
		font-weight: 800;
	}
	.sk-intro p {
		margin: 0;
		color: var(--sk-muted);
	}
	.sk-line {
		gap: 9px;
		padding: 6px 20px;
	}
	.sk-line:hover {
		background: var(--sk-hover);
	}
	.sk-line-head {
		display: flex;
		align-items: baseline;
		gap: 7px;
		flex-wrap: wrap;
	}
	.sk-line.failed .sk-text {
		color: var(--sk-muted);
	}
	.sk-compose {
		margin: 4px 20px 20px;
		border: 1px solid var(--sk-compose-line);
		border-radius: 8px;
		overflow: hidden;
		background: var(--sk-input);
	}
	.sk-compose:focus-within {
		border-color: var(--sk-compose-focus);
		box-shadow: 0 1px 3px rgba(0, 0, 0, 0.12);
	}
	.sk-foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
		padding: 6px 10px;
	}
	.sk-hint {
		font-size: 12px;
		color: var(--sk-muted);
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	@container shell (max-width: 720px) {
		.sk-head {
			padding: 10px 12px;
		}
		.sk-line,
		.sk-intro {
			padding-inline: 12px;
		}
		.sk-compose {
			margin: 4px 12px 12px;
		}
	}
	.tm-host {
		/* Teams-style palette: light, dark (follows the app theme through color-scheme). */
		--tm-bg: light-dark(#f5f5f5, #1f1f1f);
		--tm-fg: light-dark(#242424, #e0e0e0);
		--tm-brand: light-dark(#5b5fc7, #7f85f5);
		--tm-line: light-dark(#e6e6e6, #2b2b2b);
		--tm-item-on: light-dark(#f0f0fb, #2d2c2c);
		--tm-conv: light-dark(#ffffff, #1a1a1a);
		--tm-sub: light-dark(#616161, #c8c8c8);
		--tm-name: light-dark(#424242, #d0d0d0);
		--tm-time: light-dark(#6e6e6e, #a6a6a6);
		--tm-bot-bubble: light-dark(#f0f0f0, #2d2c2c);
		--tm-you-bubble: light-dark(#e8ebfa, #383a5c);
		--tm-ava-bot: linear-gradient(135deg, #6264a7, #464775);
		--tm-ava-you: linear-gradient(135deg, #ca5010, #a74109);
		--tm-compose-line: light-dark(#d6d6d6, #4a4a4a);
		--tm-typing: light-dark(#9a9a9a, #8a8a8a);
		--tm-send-off: light-dark(#c0c0c0, #5a5a5a);
		--tm-err: light-dark(#a4262c, #f1707b);
	}
	.tm-conv {
		background: var(--tm-conv);
	}
	.tm-head {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 12px 20px;
		border-bottom: 1px solid var(--tm-line);
	}
	.tm-head-meta {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.tm-head-name {
		font-weight: 600;
		font-size: 15px;
	}
	.tm-head-sub {
		font-size: 12px;
		color: var(--tm-sub);
	}
	.tm-log {
		padding: 18px 20px;
		gap: 14px;
	}
	.tm-msg {
		gap: 8px;
		align-items: flex-end;
		max-width: 78%;
		align-self: flex-start;
	}
	.tm-msg.you {
		align-self: flex-end;
	}
	.tm-meta {
		display: flex;
		gap: 8px;
		align-items: baseline;
		margin: 0 4px 3px;
		flex-wrap: wrap;
	}
	.tm-msg.you .tm-meta {
		justify-content: flex-end;
	}
	.tm-compose {
		padding: 12px 20px 16px;
	}
	.tm-compose-row {
		display: flex;
		align-items: flex-end;
		gap: 8px;
		border: 1px solid var(--tm-compose-line);
		border-radius: 8px;
		padding: 4px 6px 4px 14px;
		background: var(--tm-conv);
	}
	.tm-compose-row:focus-within {
		border-color: var(--tm-brand);
		box-shadow: 0 0 0 1px var(--tm-brand);
	}
	@container shell (max-width: 720px) {
		.tm-head,
		.tm-log,
		.tm-compose {
			padding-inline: 12px;
		}
		.tm-msg {
			max-width: 92%;
		}
	}
	.wa-host {
		/* WhatsApp-style palette: light, dark (follows the app theme through color-scheme). */
		--wa-bg: light-dark(#f0f2f5, #111b21);
		--wa-fg: light-dark(#111b21, #e9edef);
		--wa-panel: light-dark(#ffffff, #111b21);
		--wa-bar: light-dark(#f0f2f5, #202c33);
		--wa-line: light-dark(#e9edef, #222d34);
		--wa-icon: light-dark(#54656f, #aebac1);
		--wa-muted: light-dark(#667781, #8696a0);
		--wa-brand: light-dark(#00a884, #00a884);
		--wa-ava: linear-gradient(135deg, #00a884, #008069);
		--wa-wall: light-dark(#efeae2, #0b141a);
		--wa-wall-dot: light-dark(rgba(0, 0, 0, 0.02), rgba(255, 255, 255, 0.02));
		--wa-banner: light-dark(#ffeecd, #182229);
		--wa-banner-fg: light-dark(#54656f, #ffd279);
		--wa-in: light-dark(#ffffff, #202c33);
		--wa-out: light-dark(#d9fdd3, #005c4b);
		--wa-input: light-dark(#ffffff, #2a3942);
		--wa-tick: light-dark(#667781, #8696a0);
		--wa-tick-read: light-dark(#53bdeb, #53bdeb);
		--wa-typing: light-dark(#9aa6ac, #8696a0);
		--wa-err: light-dark(#b3261e, #f2b8b5);
	}
	.wa-ic {
		width: 20px;
		height: 20px;
		fill: var(--wa-icon);
		flex-shrink: 0;
	}
	.wa-head {
		display: flex;
		align-items: center;
		gap: 14px;
		background: var(--wa-bar);
		padding: 9px 18px;
	}
	.wa-head-meta {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.wa-head-name {
		font-size: 16px;
		font-weight: 500;
	}
	.wa-head-sub {
		font-size: 12.5px;
		color: var(--wa-muted);
	}
	.wa-log {
		padding: 18px 7% 12px;
		gap: 4px;
		background-color: var(--wa-wall);
		background-image:
			radial-gradient(circle at 20% 30%, var(--wa-wall-dot) 0 8px, transparent 9px),
			radial-gradient(circle at 70% 60%, var(--wa-wall-dot) 0 6px, transparent 7px),
			radial-gradient(circle at 45% 85%, var(--wa-wall-dot) 0 10px, transparent 11px),
			radial-gradient(circle at 90% 20%, var(--wa-wall-dot) 0 7px, transparent 8px);
		background-size: 280px 280px;
	}
	.wa-banner {
		align-self: center;
		display: flex;
		gap: 6px;
		align-items: flex-start;
		background: var(--wa-banner);
		color: var(--wa-banner-fg);
		font-size: 12.5px;
		text-align: center;
		padding: 6px 12px;
		border-radius: 8px;
		margin-bottom: 8px;
		max-width: 90%;
		box-shadow: 0 1px 0.5px rgba(0, 0, 0, 0.13);
	}
	.wa-banner svg {
		width: 12px;
		height: 12px;
		fill: currentColor;
		flex-shrink: 0;
		margin-top: 3px;
	}
	.wa-line.you {
		justify-content: flex-end;
	}
	.wa-stamp {
		float: right;
		margin: 6px 0 -3px 10px;
		font-size: 11px;
		color: var(--wa-muted);
		display: inline-flex;
		align-items: center;
		gap: 3px;
	}
	.wa-line.failed .wa-stamp {
		color: var(--wa-err);
	}
	.wa-ticks {
		display: inline-flex;
		color: var(--wa-tick);
	}
	.wa-ticks svg {
		width: 16px;
		height: 16px;
		fill: currentColor;
	}
	.wa-ticks[data-state='read'] {
		color: var(--wa-tick-read);
	}
	.wa-ticks[data-state='failed'],
	.wa-ticks[data-state='unknown'] {
		color: var(--wa-err);
	}
	.wa-compose {
		display: flex;
		align-items: flex-end;
		gap: 10px;
		background: var(--wa-bar);
		padding: 8px 16px;
	}
	@container shell (max-width: 720px) {
		.wa-head {
			padding: 9px 12px;
			gap: 10px;
		}
		.wa-log {
			padding-inline: 12px;
		}
		.wa-compose {
			padding-inline: 10px;
		}
	}
</style>
