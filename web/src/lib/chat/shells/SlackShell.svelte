<script lang="ts">
	import { ICON } from '../icons';
	import { formatTime, initials, type LineStatus } from '../looks';
	import { t, type ChatKey } from '../messages';
	import { fromAction } from 'svelte/attachments';
	import { enterSends, stick, type ShellProps } from './types';

	let {
		lines,
		typing,
		agentName,
		lang,
		customerName,
		text = $bindable(),
		locked,
		onsend,
		notice,
	}: ShellProps = $props();
	const unsent = (s: LineStatus) => s !== 'sent' && s !== 'read';
</script>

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
						<div class="sk-sys" data-testid="chat-message" data-role="system" dir="auto">{m.text}</div>
					{:else}
						{const you = $derived(m.role === 'customer')}
						<div
							class={['sk-line', { failed: m.status === 'failed' || m.status === 'unknown' }]}
							data-testid="chat-message"
							data-role={m.role}
							data-status={m.status}
						>
							<div class={['sk-ava', { you: you }]} aria-hidden="true">
								{initials(you ? customerName : agentName)}
							</div>
							<div class="sk-line-body">
								<div class="sk-line-head">
									<span class="sk-sender">{you ? customerName : agentName}</span>
									{#if m.at !== null}<time class="sk-ts">{formatTime(m.at, lang)}</time>{/if}
									{#if unsent(m.status)}<span class="sk-state">
											{t(lang, ('pending_' + m.status) as ChatKey)}
										</span>{/if}
								</div>
								<div class="sk-text" dir="auto">{m.text}</div>
							</div>
						</div>
					{/if}
				{/each}
				{#if typing}
					<div class="sk-line" data-testid="chat-typing">
						<div class="sk-ava" aria-hidden="true">{initials(agentName)}</div>
						<div class="sk-line-body">
							<div class="sk-line-head"><span class="sk-sender">{agentName}</span></div>
							<div class="sk-typing">
								<i></i><i></i><i></i>
								{t(lang, 'shell_typing_short')}
							</div>
						</div>
					</div>
				{/if}
			</div>
			<div class="sk-sr" role="status">{typing ? t(lang, 'shell_typing', { agent: agentName }) : ''}</div>
			{#if notice}<div class="sk-notice">{@render notice()}</div>{/if}
			<form
				class="sk-compose"
				onsubmit={(e) => {
					e.preventDefault();
					onsend();
				}}
			>
				<textarea
					bind:value={text}
					rows="1"
					dir="auto"
					placeholder={t(lang, 'shell_compose_slack')}
					aria-label={t(lang, 'shell_message_aria')}
					onkeydown={(e) => enterSends(e, onsend)}></textarea>
				<div class="sk-foot">
					<span class="sk-hint">{t(lang, 'shell_send_hint')}</span>
					<button
						class="sk-send"
						type="submit"
						disabled={locked || !text.trim()}
						aria-label={t(lang, 'shell_send_aria')}
					>
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d={ICON.send} /></svg>
					</button>
				</div>
			</form>
		</section>
	</div>
</div>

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

		container: sk / inline-size;
		height: 100%;
	}
	.sk {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: minmax(0, 1fr);
		height: 100%;
		background: var(--sk-bg);
		color: var(--sk-fg);
		font-family: Lato, 'Helvetica Neue', system-ui, sans-serif;
		font-size: 15px;
	}
	.sk-main {
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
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
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		padding: 16px 0 8px;
		display: flex;
		flex-direction: column;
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
	.sk-sys {
		padding: 4px 20px;
		font-size: 13px;
		color: var(--sk-muted);
		font-style: italic;
	}
	.sk-line {
		display: flex;
		gap: 9px;
		padding: 6px 20px;
	}
	.sk-line:hover {
		background: var(--sk-hover);
	}
	.sk-ava {
		width: 36px;
		height: 36px;
		border-radius: 8px;
		flex-shrink: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		color: #fff;
		font-weight: 700;
		font-size: 13px;
		background: var(--sk-brand);
	}
	.sk-ava.you {
		background: var(--sk-you);
	}
	.sk-line-body {
		min-width: 0;
	}
	.sk-line-head {
		display: flex;
		align-items: baseline;
		gap: 7px;
		flex-wrap: wrap;
	}
	.sk-sender {
		font-weight: 900;
	}
	.sk-ts,
	.sk-state {
		font-size: 12px;
		color: var(--sk-muted);
	}
	.sk-line.failed .sk-state {
		color: var(--sk-err);
		font-weight: 700;
	}
	.sk-text {
		line-height: 1.46;
		overflow-wrap: anywhere;
		white-space: pre-wrap;
	}
	.sk-line.failed .sk-text {
		color: var(--sk-muted);
	}
	.sk-typing {
		display: flex;
		align-items: center;
		gap: 4px;
		color: var(--sk-muted);
		font-size: 14px;
		font-style: italic;
	}
	.sk-typing i {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--sk-typing);
		animation: sk-pulse 1.3s infinite ease-in-out;
	}
	.sk-typing i:nth-child(2) {
		animation-delay: 0.18s;
	}
	.sk-typing i:nth-child(3) {
		animation-delay: 0.36s;
	}
	@keyframes sk-pulse {
		0%,
		60%,
		100% {
			opacity: 0.4;
		}
		30% {
			opacity: 1;
		}
	}
	.sk-notice {
		padding: 0 20px;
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
	.sk-compose textarea {
		width: 100%;
		border: 0;
		outline: none;
		padding: 11px 14px;
		display: block;
		resize: none;
		line-height: 1.4;
		max-height: 140px;
		background: transparent;
		color: var(--sk-fg);
		field-sizing: content;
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
	.sk-send {
		border: 0;
		cursor: pointer;
		width: 32px;
		height: 28px;
		border-radius: 6px;
		background: var(--sk-send);
		color: #fff;
		display: flex;
		align-items: center;
		justify-content: center;
		flex-shrink: 0;
	}
	.sk-send svg {
		width: 16px;
		height: 16px;
		fill: currentColor;
	}
	.sk-send:hover:not(:disabled) {
		background: var(--sk-send-hover);
	}
	.sk-send:disabled {
		background: var(--sk-send-off-bg);
		color: var(--sk-send-off-fg);
		cursor: default;
	}
	.sk-sr {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}
	@container sk (max-width: 720px) {
		.sk-head {
			padding: 10px 12px;
		}
		.sk-line,
		.sk-intro,
		.sk-sys,
		.sk-notice {
			padding-inline: 12px;
		}
		.sk-compose {
			margin: 4px 12px 12px;
		}
	}
</style>
