<script lang="ts">
	import type { BusEvent } from '$lib/api/types';
	import { t } from '$lib/i18n/locale.svelte';
	import { laneOf } from '$lib/console/console.svelte';
	import {
		agentName,
		clock,
		eventOf,
		links,
		plain,
		summary,
		type AgentCard,
		type WorkItem,
	} from '$lib/console/bus';
	import { direction } from '$lib/console/console.svelte';
	import JsonPre from './JsonPre.svelte';

	let {
		event,
		agent,
		ack,
	}: { event: BusEvent | null; agent: AgentCard | null; ack: 'acked' | 'pending' | null } = $props();

	// consumer_group and ack come from the server (carebus Streams::consumer_group, the recipient's XACK).
	const entry = $derived.by(() => {
		if (!event) return null;
		return {
			stream: event.stream,
			entry_id: event.entry_id,
			consumer_group: event.consumer_group,
			ack,
			direction: direction(event.envelope.topic) === 'down' ? 'forward' : 'return path',
		};
	});
	type View = 'summary' | 'payload' | 'raw';
	const VIEWS = [
		{ id: 'summary', label: 'console.inspector.tab.summary' },
		{ id: 'payload', label: 'console.inspector.tab.payload' },
		{ id: 'raw', label: 'console.inspector.tab.raw' },
	] as const;
	let view = $state<View>('summary');
	const found = $derived(event ? links(event) : []);
	const outstanding = $derived(agent ? agent.items.filter((w) => w.status === 'run') : []);
	const finished = $derived(agent ? agent.items.filter((w) => w.status !== 'run') : []);
	const SECTIONS = $derived([
		{ id: 'outstanding', list: outstanding },
		{ id: 'finished', list: finished },
	] as const);
	const SECTION_TITLE = {
		outstanding: 'console.inspector.outstanding_work',
		finished: 'console.inspector.finished_work',
	} as const;
	const STATUS = {
		run: 'console.inspector.work_outstanding',
		ok: 'console.inspector.work_succeeded',
		fail: 'console.inspector.work_failed',
	} as const;
	const AGENT_STATUS = {
		working: 'console.agent.working',
		waiting: 'console.agent.waiting',
		holding: 'console.agent.holding',
		ready: 'console.agent.ready',
		backlog: 'console.agent.backlog',
		offline: 'console.agent.offline',
		unknown: 'console.agent.unknown',
	} as const satisfies Record<AgentCard['status'], string>;
	const label = (w: WorkItem) =>
		`${eventOf(w.event.envelope.topic) ?? w.event.envelope.topic} · ${w.event.envelope.correlation_id}`;
</script>

<aside class="panel inspector" aria-label={t('console.inspector.aria')}>
	<header>
		{#if event}
			<span class="label">
				{t('console.inspector.stream_on', { lane: laneOf(event.stream) })}
			</span>
			<h3 dir="auto">{event.envelope.topic} · {event.entry_id}</h3>
		{:else if agent}
			<span class="label">{t('console.inspector.agent_kicker')}</span>
			<h3 dir="auto">{agentName(agent.id, agent.name)}</h3>
		{:else}
			<span class="label">{t('console.inspector.stream_entry')}</span>
			<h3>{t('console.inspector.pick')}</h3>
		{/if}
	</header>
	{#if event}
		<div class="vtabs" role="tablist" aria-label={t('console.inspector.view_aria')}>
			{#each VIEWS as v (v.id)}
				<button
					type="button"
					role="tab"
					id="itab-{v.id}"
					aria-selected={view === v.id}
					aria-controls="ipanel"
					onclick={() => (view = v.id)}
				>
					{t(v.label)}
				</button>
			{/each}
		</div>
	{/if}
	<div
		class="ibody"
		id="ipanel"
		role={event ? 'tabpanel' : undefined}
		aria-labelledby={event ? `itab-${view}` : undefined}
	>
		{#if event && entry}
			{#if view === 'summary'}
				<p class="plain" dir="auto">
					{plain(event) || t('console.inspector.no_summary')}
				</p>
				{#if summary(event)}<p>{summary(event)}</p>{/if}
				<p>
					{event.envelope.from} → {event.consumer_group ?? t('console.inspector.no_consumer')} · {entry.direction ===
					'forward'
						? t('console.direction.forward')
						: t('console.direction.return_path')} · {clock(event.envelope.published_at_ms)}{ack
						? ` · ${t(ack === 'acked' ? 'console.bus.acked' : 'console.bus.pending')}`
						: ''}
				</p>
				{#if found.length}
					<div class="ilinks">
						{#each found as l (l.kind + l.label)}
							<a href={l.href}>{l.kind}: {l.label}</a>
						{/each}
					</div>
				{:else}
					<p>{t('console.inspector.no_links')}</p>
				{/if}
			{:else if view === 'payload'}
				<div>
					<h4>{t('console.inspector.payload_heading')}</h4>
					<JsonPre value={event.envelope.payload} />
				</div>
			{:else}
				<div>
					<h4>{t('console.inspector.xadd', { stream: event.stream })}</h4>
					<JsonPre value={entry} />
				</div>
				<div>
					<h4>{t('console.inspector.envelope_heading')}</h4>
					<JsonPre value={event.envelope} />
				</div>
			{/if}
		{:else if agent}
			<p>
				{t('console.inspector.status')}{' '}<b>{t(AGENT_STATUS[agent.status])}</b> · {agent.line}
			</p>
			<p>
				{t('console.inspector.event_derived')}
			</p>
			{#if agent.view}
				<div>
					<h4>{t('console.inspector.runtime_heading')}</h4>
					<JsonPre
						value={{
							group: agent.view.group,
							consumers: agent.view.consumers,
							pending: agent.view.pending,
							lag: agent.view.lag,
							status: agent.view.status,
							streams: agent.view.streams,
							model_routes: agent.view.model_routes,
						}}
					/>
				</div>
			{:else}
				<p>{t('console.inspector.no_runtime')}</p>
			{/if}
			{#each SECTIONS as sec (sec.id)}
				<div>
					<h4>{t(SECTION_TITLE[sec.id])} ({sec.list.length})</h4>
					{#if sec.list.length}
						<ul class="wl">
							{#each [...sec.list].reverse() as w (w.key)}
								<li dir="auto">
									<span class="st {w.status}">{t(STATUS[w.status])}</span>{label(w)}<br />{summary(w.event)}
								</li>
							{/each}
						</ul>
					{:else}
						<p>{t('console.inspector.none')}</p>
					{/if}
				</div>
			{/each}
		{:else}
			<p>{t('console.inspector.empty_hint')}</p>
		{/if}
	</div>
</aside>
