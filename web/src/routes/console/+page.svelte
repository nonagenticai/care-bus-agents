<script lang="ts">
	import './console.css';
	import { onDestroy, tick } from 'svelte';
	import { page } from '$app/state';
	import { setQuery } from '$lib/query';
	import Tabs from '$lib/ui/Tabs.svelte';
	import { api, app, guard } from '$lib/app.svelte';
	import { jobPath } from '$lib/scope';
	import { getToken } from '$lib/auth/keycloak';
	import { session } from '$lib/auth/session.svelte';
	import { t, tp } from '$lib/i18n/locale.svelte';
	import type { AgentView } from '$lib/api/types';
	import { MAX_PER_LANE, busKey, direction, type Lane } from '$lib/console/console.svelte';
	import { Latest } from '$lib/load.svelte';
	import {
		activity,
		agentCards,
		clock,
		contextOf,
		elapsed,
		eventOf,
		isBad,
		plain,
		summary,
	} from '$lib/console/bus';
	import { CONVERSATION_KEY, type PendingStatus } from '$lib/console/outbox';
	import { parseStarters } from '$lib/console/starters';
	import { ChatSession } from '$lib/chat/session.svelte';
	import type { FeedStatus } from '$lib/api/sse';
	import AgentStrip from './AgentStrip.svelte';
	import Inspector from './Inspector.svelte';

	let agentViews = $state<AgentView[] | null>(null);
	let selectedAgent = $state<string | null>('orchestrator');
	let hoverCid = $state<string | null>(null);
	let text = $state('');
	/** Narrow layouts (container < 700px) show one panel at a time; ignored by the CSS on wider layouts. */
	type View = 'chat' | 'activity' | 'details';
	let view = $state<View>('chat');
	const VIEWS = [
		{ id: 'chat', label: 'console.tab.chat' },
		{ id: 'activity', label: 'console.tab.activity' },
		{ id: 'details', label: 'console.tab.details' },
	] as const;
	const viewItems = $derived(VIEWS.map((v): [View, string] => [v.id, t(v.label)]));
	/** The speaker label for a chat bubble: agent messages and previews vs a person's handover. */
	function bubbleSpeaker(role: string): string | null {
		if (role === 'agent' || role === 'agent_delta') return t('console.chat.agent_name');
		if (role === 'human') return t('admin.audit.actor.human');
		return null;
	}
	/** Ticks the elapsed time in the activity summary. */
	let now = $state(Date.now());
	const nowTimer = setInterval(() => (now = Date.now()), 1000);
	/** Trace filter: one case's events only ('' = all). */
	let caseFilter = $state('');
	/** Per lane: follow the newest event; turned off when the reader scrolls up, on again at the bottom. */
	let follow = $state<Record<Lane, boolean>>({ customer: true, worker: true, tool: true, dead: true });
	/** Per lane: `store.added` when the reader last saw the bottom. */
	let seenAt = $state<Record<Lane, number>>({ customer: 0, worker: 0, tool: 0, dead: 0 });
	let listEls: Partial<Record<Lane, HTMLElement>> = {};
	let agentsTimer: ReturnType<typeof setTimeout> | null = null;
	/** Dropped agent loads after the page is gone. */
	const epoch = new Latest();

	/** The conversation named in the URL (`?conversation=`), which wins over the one stored for this tab. */
	function urlConversation(): string | null {
		try {
			return page.url.searchParams.get('conversation') || null;
		} catch {
			return null;
		}
	}
	/** Keeps `?conversation=` in step with the open conversation (replaceState: no history entry per start). */
	function writeUrl(id: string | null) {
		if (urlConversation() === id) return;
		try {
			void setQuery({ conversation: id ?? '' }, { resetPage: false }).catch(() => {});
		} catch {
			/* router not ready: sessionStorage still carries the id */
		}
	}

	const chat = new ChatSession({
		api,
		token: getToken,
		storageKey: CONVERSATION_KEY,
		readUrl: urlConversation,
		writeUrl,
		onActivity: agentsSoon,
		onStart: () => void loadAgents(),
	});
	const store = chat.store;
	/** The job's own starter prompts (its `starters` setting); none when the job configures none. */
	let starters = $state<string[]>([]);
	/** The job's demo customer id (`demo_customer` setting); null when the job has no demo record. */
	let demoCustomer = $state<string | null>(null);
	const LANES = [
		{
			id: 'customer',
			title: 'customer-bus',
			cls: '--cust',
			flow: 'bus:customer:{area} · only fully qualified requests',
			legend: ['request.qualified → orchestrator', 'request.resolved → interaction'],
			emptyKey: 'console.bus.customer.empty',
		},
		{
			id: 'worker',
			title: 'worker-bus',
			cls: '--work',
			flow: 'bus:worker:{area}:{tool} · bus:worker:{area}:results',
			legend: ['work.requested → worker-{tool}', 'work.succeeded / failed → orchestrator'],
			emptyKey: 'console.bus.worker.empty',
		},
		{
			id: 'tool',
			title: 'tool-bus',
			cls: '--tool',
			flow: 'bus:tool:{tool} · MCP bridge → nonagenticai_mcp_server /mcp',
			legend: ['tool.call → tool-executor', 'tool.response → worker-{tool}'],
			emptyKey: 'console.bus.tool.empty',
		},
		{
			id: 'dead',
			title: 'dead-letters',
			cls: '--err',
			flow: 'bus:dead · entries no consumer could process',
			legend: ['entry moved to bus:dead', 'inspect it in Admin · Buses'],
			emptyKey: 'console.bus.dead.empty',
		},
	] as const;

	const events = $derived(store.all);
	const holding = $derived(chat.holding);
	const cards = $derived(agentCards(events, agentViews, holding));
	const agentCard = $derived(store.selected ? null : (cards.find((c) => c.id === selectedAgent) ?? null));

	const unknown = $derived(chat.unknown);
	const FEED = {
		connecting: 'console.feed.connecting',
		open: 'console.feed.open',
		retrying: 'console.feed.retrying',
		stopped: 'console.feed.stopped',
	} as const satisfies Record<FeedStatus, string>;
	const OUTBOX_STATUS = {
		queued: 'console.outbox.queued',
		sending: 'console.outbox.sending',
		unknown: 'console.outbox.unknown',
		failed: 'console.outbox.failed',
	} as const satisfies Record<PendingStatus, string>;
	/** Observed from bus events only: the case in view, its latest step, outcome and elapsed time. */
	const act = $derived(activity(events, caseFilter));
	/** The dead-letter lane is shown only once a dead letter was observed. */
	const lanes = $derived(LANES.filter((l) => l.id !== 'dead' || store.dead.length > 0));
	const shown = (lane: Lane) =>
		caseFilter ? store[lane].filter((e) => e.envelope.correlation_id === caseFilter) : store[lane];
	const fresh = (lane: Lane) => Math.max(0, store.added[lane] - seenAt[lane]);

	function toEnd(lane: Lane) {
		const el = listEls[lane];
		if (el) el.scrollTop = el.scrollHeight;
	}
	function onScroll(lane: Lane) {
		const el = listEls[lane];
		if (!el) return;
		follow[lane] = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
		if (follow[lane]) seenAt[lane] = store.added[lane];
	}
	function jump(lane: Lane) {
		follow[lane] = true;
		seenAt[lane] = store.added[lane];
		toEnd(lane);
	}
	$effect(() => {
		for (const lane of ['customer', 'worker', 'tool', 'dead'] as const) {
			const n = store.added[lane];
			void caseFilter;
			if (follow[lane]) {
				seenAt[lane] = n;
				void tick().then(() => toEnd(lane));
			}
		}
	});

	function agentsSoon() {
		if (agentsTimer) return;
		agentsTimer = setTimeout(() => {
			agentsTimer = null;
			void loadAgents();
		}, 1500);
	}
	async function loadAgents() {
		const g = epoch.now();
		try {
			const r = await api().agents();
			if (!epoch.stale(g)) agentViews = r.items;
		} catch {
			/* the strip falls back to bus-derived status with runtime "unknown" */
		}
	}
	/**
	 * The job owns the console's demo content: its starter prompts and, when it has one, the demo record to
	 * act as. A job that configures neither shows no starters and opens a visitor conversation.
	 */
	async function loadConsoleSettings() {
		try {
			const v = await api().jobSettings();
			starters = parseStarters(v.effective.starters);
			demoCustomer = v.effective.demo_customer?.trim() || null;
		} catch {
			/* an older API or a failed read: offer nothing rather than another job's content */
			starters = [];
			demoCustomer = null;
		}
	}
	function send(msg: string) {
		if (chat.send(msg)) text = '';
	}

	function reset() {
		caseFilter = '';
		follow = { customer: true, worker: true, tool: true, dead: true };
		seenAt = { customer: 0, worker: 0, tool: 0, dead: 0 };
		chat.reset();
	}

	function selectAgent(id: string) {
		store.selected = null;
		selectedAgent = id;
		view = 'details';
	}

	onDestroy(() => {
		epoch.next();
		chat.destroy();
		if (agentsTimer) clearTimeout(agentsTimer);
		clearInterval(nowTimer);
	});
	// Read the job's demo content after the conversation start, so the extra request never races the
	// first turn (the outbox sends it as soon as the conversation exists).
	void (async () => {
		await chat.start();
		await loadConsoleSettings();
	})();
</script>

<div class="console-host">
	<div class="console app" data-view={view}>
		<div class="ctabs" data-pane="nav">
			<Tabs items={viewItems} bind:active={view} label={t('console.tabs.label')} />
		</div>
		<section class="panel chat" aria-label={t('console.chat.aria')} data-pane="chat">
			<header>
				<span class="label">{t('console.chat.kicker')}</span>
				<h1>{t('console.chat.title')}</h1>
				<p class="sub">
					{t(demoCustomer ? 'console.chat.sub_demo' : 'console.chat.sub_customer')}{' '}<span
						class="conn"
						data-s={chat.feedStatus}
						role="status"
					>
						{t(FEED[chat.feedStatus])}
					</span>
				</p>
				{#if chat.customer}
					<div class="cust" dir="auto">
						{#if chat.customer.name}<b>{chat.customer.name}</b>{/if}<span class="tag">
							{chat.customer.id}
						</span>{#if chat.customer.tier}<span class="tag">
								{chat.customer.tier}
							</span>{/if}{#if demoCustomer && chat.customer.id === demoCustomer}<span>
								{t('console.chat.demo_tag')}
							</span>{/if}
					</div>
				{/if}
			</header>
			<div class="log" aria-live="polite">
				{#each store.chat as m (`${m.conversation_id}|${m.role}|${m.at_ms}|${m.case_id ?? ''}|${m.text}`)}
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
				{#each chat.outbox.items as p (p.id)}
					<div class={['bub user pending', { failed: p.status === 'failed' }]}>
						<span class="txt" dir="auto">{p.text}</span>
						<span class="qtag">
							{t(OUTBOX_STATUS[p.status])}
						</span>
					</div>
				{/each}
				{#if holding}
					<div class="note hint">
						{t('console.chat.holding')}
					</div>
				{/if}
				{#if chat.inFlight}
					<div class="typing" role="status">
						<span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>{t('console.chat.typing')}
					</div>
				{/if}
				{#if unknown}
					<div class="note err" role="alert">
						{t('console.chat.unknown_outcome')}
						<div class="row">
							<button class="btn sm" type="button" onclick={() => chat.retry()}>
								{t('console.chat.reload_conversation')}
							</button>
							<button class="btn sm" type="button" onclick={() => chat.resendAnyway()}>
								{t('console.chat.resend_anyway')}
							</button>
							<button class="btn sm" type="button" onclick={() => chat.discard()}>
								{t('console.chat.discard')}
							</button>
						</div>
					</div>
				{:else if chat.failedSend}
					<div class="note err" dir="auto">
						{t('console.chat.not_sent', {
							error: chat.outbox.error ?? t('console.chat.rejected'),
						})}
						<div class="row">
							<button class="btn sm" type="button" onclick={() => chat.retrySend()}>
								{t('console.chat.retry_message')}
							</button>
							<button class="btn sm" type="button" onclick={() => chat.discard()}>
								{t('console.chat.discard')}
							</button>
						</div>
					</div>
				{/if}
			</div>
			{#if chat.error}
				<div class="note err" role="status" dir="auto">
					{t('console.chat.unavailable', { error: chat.error })}
					<div class="row">
						<button class="btn sm" type="button" onclick={() => chat.retry()}>
							{chat.conversationId || chat.unreachable
								? t('console.chat.reload_conversation')
								: t('console.chat.start_conversation')}
						</button>
					</div>
				</div>
			{/if}
			{#if starters.length}
				<div class="qchips">
					{#each starters as c (c)}
						<button type="button" class="qchip" disabled={unknown} onclick={() => send(c)}>{c}</button>
					{/each}
				</div>
			{/if}
			<form
				class="send"
				onsubmit={(e) => {
					e.preventDefault();
					send(text);
				}}
			>
				<input
					id="msgInput"
					bind:value={text}
					autocomplete="off"
					placeholder={t('console.chat.placeholder')}
					aria-label={t('console.chat.input_aria')}
				/>
				<button class="btn primary" type="submit" disabled={unknown}>
					{t('console.chat.send')}
				</button>
			</form>
			<div class="controls">
				<button class="btn" type="button" onclick={reset}>{t('console.chat.new_conversation')}</button>
			</div>
			<details class="demo">
				<summary>
					{t('console.demo.controls')}{' '}<span class="tag">{t('console.demo.only')}</span>
				</summary>
				<p>
					{t('console.demo.fault_intro')}
				</p>
				<button
					class="btn"
					type="button"
					disabled={!session.canWriteDemo}
					title={session.canWriteDemo ? '' : t('console.needs_super_admin')}
					onclick={() =>
						guard(
							() => api().setFault({ tool: 'delivery_track_shipment', mode: 'timeout', count: 1 }),
							t('console.demo.carrier_timeout_set'),
						)}
				>
					{t('console.demo.carrier_timeout')}
				</button>
			</details>
		</section>

		<div class="main">
			<div class="tracebar" data-pane="activity">
				<label>
					{t('console.trace.case')}
					<select bind:value={caseFilter} aria-label={t('console.trace.filter_aria')}>
						<option value="">{t('console.trace.all_cases', { count: store.caseIds.length })}</option>
						{#each store.caseIds as c (c)}<option value={c}>{c}</option>{/each}
					</select>
				</label>
				<span>
					{t('console.trace.note')}
				</span>
				{#if store.trimmed > 0}
					<span role="status">
						{tp('console.trace.trimmed_shown', MAX_PER_LANE)}; {tp(
							'console.trace.trimmed_hidden',
							store.trimmed,
						)}{#if act}<a href={jobPath(app.job, `/cases/${encodeURIComponent(act.caseId)}`)}>
								{t('console.trace.open_case')}
							</a>{:else}{t('console.trace.open_case')}{/if}{t('console.trace.trimmed_tail')}
					</span>
				{/if}
			</div>
			<section class="panel activity" aria-label={t('console.activity.aria')} data-pane="activity">
				<span class="label">{t('console.activity.kicker')}</span>
				{#if act}
					<dl>
						<div>
							<dt>{t('console.activity.case')}</dt>
							<dd class="mono">
								<a href={jobPath(app.job, `/cases/${encodeURIComponent(act.caseId)}`)}>
									{act.caseId}
								</a>{#if !caseFilter}{' '}{t('console.activity.latest')}{/if}
							</dd>
						</div>
						<div>
							<dt>{t('console.activity.last_step')}</dt>
							<dd dir="auto">
								{act.step || t('console.activity.no_step')}{#if act.stepAt !== null}
									<span class="time">{clock(act.stepAt)}</span>{/if}
							</dd>
						</div>
						<div>
							<dt>{t('console.activity.outcome')}</dt>
							<dd class={{ bad: act.bad }} dir="auto">
								{act.outcome ?? t('console.activity.no_resolution')}
							</dd>
						</div>
						<div>
							<dt>{act.endedAt !== null ? t('console.activity.took') : t('console.activity.elapsed')}</dt>
							<dd class="mono">
								{act.startedAt === null
									? '—'
									: act.endedAt !== null
										? t('console.activity.first_to_resolution', {
												duration: elapsed(act.endedAt - act.startedAt),
											})
										: t('console.activity.since_first', { duration: elapsed(now - act.startedAt) })}
							</dd>
						</div>
					</dl>
				{:else}
					<p>{t('console.activity.empty')}</p>
				{/if}
			</section>
			<div class="strip" data-pane="activity">
				<AgentStrip {cards} selected={store.selected ? null : selectedAgent} onselect={selectAgent} />
			</div>
			<div class="buses">
				{#each lanes as lane (lane.id)}
					<section
						class={['panel bus', { dead: lane.id === 'dead' }]}
						style="--c:var({lane.cls})"
						aria-label={lane.title}
						data-pane="activity"
					>
						<header>
							<h2>
								{lane.title}
								<span class="count">
									{caseFilter ? `${shown(lane.id).length}/` : ''}{store[lane.id].length}
								</span>
							</h2>
							<span class="flow">{lane.flow}</span>
							<span class="legend">
								<span><b>↓</b> {lane.legend[0]}</span><span><b>↑</b> {lane.legend[1]}</span><span>
									<span class="ack">{t('console.bus.pending')}</span> →
									<span class="ack done">{t('console.bus.acked')}</span>
								</span>
							</span>
						</header>
						<div class="list" bind:this={listEls[lane.id]} onscroll={() => onScroll(lane.id)}>
							{#if store[lane.id].length === 0}<div class="empty">{t(lane.emptyKey)}</div>
							{:else if caseFilter && shown(lane.id).length === 0}<div class="empty">
									{t('console.bus.no_events', { caseId: caseFilter })}
								</div>{/if}
							{#each shown(lane.id) as e (busKey(e))}
								{const dir = $derived(direction(e.envelope.topic))}
								{const ack = $derived(store.ackOf(e))}
								{const ev = $derived(eventOf(e.envelope.topic))}
								<button
									type="button"
									class={[
										'msg fresh ',
										dir,
										{
											bad: isBad(e),
											rel: hoverCid !== null && hoverCid === e.envelope.correlation_id,
											sel: store.selected !== null && busKey(store.selected) === busKey(e),
										},
									]}
									onclick={() => {
										store.selected = e;
										view = 'details';
									}}
									onmouseenter={() => (hoverCid = e.envelope.correlation_id)}
									onmouseleave={() => (hoverCid = null)}
								>
									<span class="r1">
										<span class="topic">
											<b
												class="dir"
												title={t(
													dir === 'down' ? 'console.direction.forward' : 'console.direction.return_path',
												)}
											>
												{dir === 'down' ? '↓' : '↑'}
											</b>{#if ev}<span class="ctx">{contextOf(e.envelope.topic)}</span>{ev}{:else}{e.envelope
													.topic}{/if}
										</span><span class="time">{clock(e.envelope.published_at_ms)}</span>
									</span>
									{#if plain(e)}<span class="plain">{plain(e)}</span>{/if}
									<span class="route">
										{e.envelope.from} → {e.consumer_group ?? '—'} · {e.envelope.correlation_id}
									</span>
									{#if summary(e)}<span class="sum">{summary(e)}</span>{/if}
									<span class="meta">
										<span class="skey">{e.stream}</span><span>{e.entry_id}</span>{#if ack}<span
												class={['ack', { done: ack === 'acked' }]}
												title={ack === 'acked'
													? t('console.bus.ack_acked_title', { group: e.consumer_group ?? '' })
													: t('console.bus.ack_pending_title', {
															group: e.consumer_group ?? '',
														})}
											>
												{t(ack === 'acked' ? 'console.bus.acked' : 'console.bus.pending')}
											</span>{/if}
									</span>
								</button>
							{/each}
							{#if fresh(lane.id) > 0 && !follow[lane.id]}
								<button type="button" class="newev" onclick={() => jump(lane.id)}>
									{tp('console.bus.new_event', fresh(lane.id))}
								</button>
							{/if}
						</div>
					</section>
				{/each}
				<div class="ipane" data-pane="details">
					<Inspector
						event={store.selected}
						agent={agentCard}
						ack={store.selected ? store.ackOf(store.selected) : null}
					/>
				</div>
			</div>
		</div>
	</div>
</div>
