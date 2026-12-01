<script lang="ts">
	import { api, guard } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { Latest, Resource } from '$lib/load.svelte';
	import { fmt } from '$lib/format';
	import { deadLetter, groupHealth, streamHealth } from '../cases/lanes';
	import {
		agentName,
		areaLabel,
		claimBlocked,
		entryLine,
		entryTime,
		groupChipText,
		publisherName,
		replayBlocked,
		streamLabel,
	} from './labels';
	import type { Entry, Paged, StreamInfo } from '$lib/api/types';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Card from '$lib/ui/Card.svelte';
	import Tabs from '$lib/ui/Tabs.svelte';
	import Chip from '$lib/ui/Chip.svelte';
	import Kpi from '$lib/ui/Kpi.svelte';
	import KeyValues from '$lib/ui/KeyValues.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import JsonView from '$lib/ui/JsonView.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import type { AdminKey } from '$lib/i18n/messages';
	import { t } from '$lib/i18n/locale.svelte';

	let tab = $state('streams');
	const streams = new Resource<Paged<StreamInfo>>(() => api().streams());
	const dead = new Resource<Paged<Entry>>(() => api().deadLetters());
	streams.refresh();
	dead.refresh();
	const both = {
		get refreshing() {
			return streams.refreshing || dead.refreshing;
		},
		get updatedAt() {
			const t = [streams.updatedAt, dead.updatedAt].filter((d): d is Date => !!d);
			return t.length ? new Date(Math.min(...t.map((d) => d.getTime()))) : null;
		},
		refresh: async () => {
			await Promise.all([streams.refresh(), dead.refresh()]);
		},
	};
	let open = $state(false);
	let sel = $state<StreamInfo | null>(null);
	let entries = $state<Entry[]>([]);
	let entriesError = $state('');
	let entriesLoading = $state(false);
	const admin = $derived(session.can('tenant_admin'));
	const busVariant = {
		customer: 'cust',
		worker: 'work',
		tool: 'tool',
		dead: 'dead',
		other: 'muted',
	} as const;
	const busName = (b: StreamInfo['bus']) =>
		b === 'dead'
			? t('jobs.buses.bus.dead')
			: b === 'other'
				? t('jobs.buses.bus.other')
				: t('jobs.buses.bus.named', { bus: b });
	/** streamHealth's labels are built in cases/lanes.ts; map each to its catalog key at render. */
	const STREAM_HEALTH: Record<string, AdminKey> = {
		'Has entries': 'jobs.buses.health.has_entries',
		Healthy: 'jobs.buses.health.ok',
		Behind: 'jobs.buses.health.behind',
		'Falling behind': 'jobs.buses.health.falling_behind',
	};
	const healthLabel = (label: string) => {
		const key = STREAM_HEALTH[label];
		return key ? t(key) : label;
	};

	const latestEntries = new Latest();
	async function openStream(s: StreamInfo) {
		const ticket = latestEntries.next();
		sel = s;
		open = true;
		entries = [];
		entriesError = '';
		entriesLoading = true;
		try {
			const items = (await api().streamEntries(s.key, 20)).items;
			if (latestEntries.stale(ticket)) return;
			entries = items;
		} catch (e) {
			if (latestEntries.stale(ticket)) return;
			entriesError = (e as Error).message;
		} finally {
			if (!latestEntries.stale(ticket)) entriesLoading = false;
		}
	}

	async function claim(key: string, group: string) {
		let n = 0;
		const ok = await guard(
			async () => {
				n = (await api().claim(key, group)).claimed;
			},
			() =>
				n === 0
					? t('jobs.buses.claim_none', { agent: agentName(group) })
					: n === 1
						? t('jobs.buses.claim_one', { count: n, agent: agentName(group) })
						: t('jobs.buses.claim_many', { count: n, agent: agentName(group) }),
		);
		if (!ok) return;
		await streams.refresh();
		if (streams.value.state === 'ok') sel = streams.value.data.items.find((s) => s.key === key) ?? sel;
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('jobs.buses.title')}</h1>
		<p>{t('jobs.buses.intro')}</p>
	</div>
	<div class="actions">
		<Freshness resource={both} />
	</div>
</header>
{#if !admin}
	<p class="note role-note">{t('jobs.buses.role_note')}</p>
{/if}
<Tabs
	items={[
		['streams', t('jobs.buses.tab.streams')],
		['dead', t('jobs.buses.tab.dead'), dead.value.state === 'ok' ? dead.value.data.items.length : undefined],
	]}
	bind:active={tab}
>
	{#if tab === 'streams'}
		{#if streams.value.state === 'loading'}
			<p class="muted">{t('common.loading')}</p>
		{:else if streams.value.state === 'unavailable'}
			<Unavailable reason={streams.value.reason} retry={() => streams.refresh()} />
		{:else if streams.value.state === 'empty'}
			<div class="empty">{t('jobs.buses.empty_streams')}</div>
		{:else}
			{@const items = streams.value.data.items}
			{@const groups = items.flatMap((s) => s.groups)}
			<div class="kpis">
				<Kpi label={t('jobs.buses.kpi.streams')} value={fmt.n(items.length)} />
				<Kpi label={t('jobs.buses.kpi.groups')} value={fmt.n(groups.length)} />
				<Kpi
					label={t('jobs.buses.kpi.pending')}
					value={fmt.n(groups.reduce((a, g) => a + g.pending, 0))}
					note={t('jobs.buses.kpi.pending_note')}
				/>
				<Kpi
					label={t('jobs.buses.kpi.behind')}
					value={fmt.n(groups.filter((g) => groupHealth(g) !== 'ok').length)}
					note={t('jobs.buses.kpi.behind_note')}
				/>
			</div>
			<Card cls="flush">
				<div class="tbl-wrap">
					<table class="tbl clickable stack-phone">
						<thead>
							<tr>
								<th>{t('jobs.buses.col.stream')}</th><th>{t('jobs.buses.col.bus')}</th><th class="r">
									{t('jobs.buses.col.length')}
								</th><th>{t('jobs.buses.col.groups')}</th><th>{t('jobs.buses.col.health')}</th>
							</tr>
						</thead>
						<tbody>
							{#each items as s}
								{@const h = streamHealth(s)}
								<tr onclick={() => openStream(s)}>
									<td data-label={t('jobs.buses.col.stream')}>
										<button
											type="button"
											class="table-action cell-title"
											onclick={(e) => {
												e.stopPropagation();
												openStream(s);
											}}
										>
											{streamLabel(s.key)}
										</button><span class="cell-sub mono">{s.key}</span>
									</td>
									<td data-label={t('jobs.buses.col.bus')}>
										<Chip text={busName(s.bus)} variant={busVariant[s.bus]} />
									</td>
									<td class="r" data-label={t('jobs.buses.col.length')}>{fmt.n(s.length)}</td>
									<td data-label={t('jobs.buses.col.groups')}>
										{#if s.groups.length === 0}
											<span class="muted">{t('jobs.buses.none')}</span>
										{:else}
											<div class="chips">
												{#each s.groups as g}
													<Chip
														text={groupChipText(g)}
														title={g.name}
														variant={groupHealth(g) === 'ok' ? 'muted' : groupHealth(g)}
													/>
												{/each}
											</div>
										{/if}
									</td>
									<td data-label={t('jobs.buses.col.health')}>
										<Status word={h.word} label={healthLabel(h.label)} />
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</Card>
		{/if}
	{:else if dead.value.state === 'loading'}
		<p class="muted">{t('common.loading')}</p>
	{:else if dead.value.state === 'unavailable'}
		<Unavailable reason={dead.value.reason} retry={() => dead.refresh()} />
	{:else if dead.value.state === 'empty'}
		<div class="empty">{t('jobs.buses.empty_dead')}</div>
	{:else}
		<Card cls="flush" title={t('jobs.buses.dead_title')} sub={t('jobs.buses.dead_sub')}>
			<div class="tbl-wrap">
				<table class="tbl stack-phone">
					<thead>
						<tr>
							<th>{t('jobs.buses.col.case')}</th><th>{t('jobs.buses.col.from')}</th><th>
								{t('jobs.buses.col.reason')}
							</th><th class="r">{t('jobs.buses.col.deliveries')}</th><th></th>
						</tr>
					</thead>
					<tbody>
						{#each dead.value.data.items as d}
							{@const p = deadLetter(d)}
							{@const replayWhy = replayBlocked(admin, !!p)}
							<tr>
								<td data-label={t('jobs.buses.col.case')}>
									<span class="cell-title mono">{d.envelope.correlation_id}</span><span class="cell-sub">
										{entryTime(d.entry_id)} · <span class="mono">{d.entry_id}</span>
									</span>
								</td>
								<td data-label={t('jobs.buses.col.from')}>
									<span class="cell-title">
										{p ? streamLabel(p.stream) : '—'} · {publisherName(d.envelope.from)}
									</span><span class="cell-sub mono">{p?.stream ?? '—'} · {d.envelope.from}</span>
								</td>
								<td data-label={t('jobs.buses.col.reason')} dir="auto">
									{p?.reason ?? t('jobs.buses.not_dead_letter')}
								</td>
								<td class="r" data-label={t('jobs.buses.col.deliveries')}>{p?.deliveries ?? '—'}</td>
								<td data-label="">
									<div class="actions">
										<button
											class="btn sm"
											type="button"
											disabled={!!replayWhy}
											title={replayWhy || t('jobs.buses.put_back', { stream: p?.stream ?? '' })}
											onclick={() =>
												guard(
													() => api().replayDeadLetter(d.entry_id),
													t('jobs.buses.replayed', {
														case: d.envelope.correlation_id,
														stream: p ? streamLabel(p.stream) : '',
													}),
												).then((ok) => {
													if (!ok) return;
													dead.refresh();
												})}
										>
											{t('jobs.buses.replay')}
										</button>
										<button
											class="btn sm danger"
											type="button"
											disabled={!admin}
											title={admin ? t('jobs.buses.delete_from_dead') : t('jobs.buses.role_hint')}
											onclick={() =>
												guard(
													() => api().discardDeadLetter(d.entry_id),
													t('jobs.buses.discarded', { case: d.envelope.correlation_id }),
												).then((ok) => {
													if (!ok) return;
													dead.refresh();
												})}
										>
											{t('jobs.buses.discard')}
										</button>
									</div>
									{#if admin && replayWhy}<span class="cell-sub">{replayWhy}</span>{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</Card>
	{/if}
</Tabs>
<Drawer bind:open title={sel ? streamLabel(sel.key) : ''} wide>
	{#if sel}
		{@const stream = sel}
		<KeyValues
			pairs={[
				[t('jobs.buses.key'), stream.key],
				[t('jobs.buses.col.bus'), busName(stream.bus)],
				[t('jobs.buses.area'), stream.area ? areaLabel(stream.area) : t('jobs.buses.all_areas')],
				[t('jobs.buses.col.length'), fmt.n(stream.length)],
				[
					t('jobs.buses.last_entry'),
					stream.last_entry_id ? `${entryTime(stream.last_entry_id)} (${stream.last_entry_id})` : '—',
				],
			]}
		/>
		<h3>{t('jobs.buses.groups_heading')}</h3>
		{#if stream.groups.length === 0}
			<p class="muted">{t('jobs.buses.no_group')}</p>
		{:else}
			<p class="muted">{t('jobs.buses.group_intro')}</p>
			<div class="tbl-wrap">
				<table class="tbl dense stack-phone">
					<thead>
						<tr>
							<th>{t('jobs.buses.col.group')}</th><th class="r">{t('jobs.buses.col.consumers')}</th><th
								class="r"
							>
								{t('jobs.buses.col.pending')}
							</th><th class="r">{t('jobs.buses.col.lag')}</th><th>
								{t('jobs.buses.col.last_delivered')}
							</th><th></th>
						</tr>
					</thead>
					<tbody>
						{#each stream.groups as g}
							{@const claimWhy = claimBlocked(admin, g.pending)}
							<tr>
								<td data-label={t('jobs.buses.col.group')}>
									<span class="cell-title">{agentName(g.name)}</span><span class="cell-sub mono">
										{g.name}
									</span>
								</td>
								<td class="r" data-label={t('jobs.buses.col.consumers')}>{g.consumers}</td>
								<td class="r" data-label={t('jobs.buses.col.pending')}>{g.pending}</td>
								<td class="r" data-label={t('jobs.buses.col.lag')}>{g.lag ?? '—'}</td>
								<td data-label={t('jobs.buses.col.last_delivered')}>
									{entryTime(g.last_delivered_id) || '—'}<span class="cell-sub mono">
										{g.last_delivered_id}
									</span>
								</td>
								<td data-label="">
									<button
										class="btn sm"
										type="button"
										disabled={!!claimWhy}
										title={claimWhy || t('jobs.buses.claim_title')}
										onclick={() => claim(stream.key, g.name)}
									>
										{t('jobs.buses.claim')}
									</button>
									{#if admin && claimWhy}<span class="cell-sub">{claimWhy}</span>{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
		<h3>{t('jobs.buses.recent_entries')}</h3>
		{#if entriesLoading}
			<p class="muted">{t('common.loading')}</p>
		{:else if entriesError}
			<Unavailable reason={entriesError} retry={() => openStream(stream)} />
		{:else if entries.length === 0}
			<div class="empty">{t('jobs.buses.empty_entries')}</div>
		{:else}
			<ul class="list-plain entries">
				{#each entries as e (e.entry_id)}
					{@const l = entryLine(e)}
					<li>
						<details>
							<summary>
								<span class="mono muted">{l.time}</span>
								<Chip text={l.event} variant={busVariant[stream.bus]} />
								<span>
									{l.from}{#if l.to}
										→ {l.to}{/if}
								</span>
								{#if l.detail}<span class="muted" dir="auto">· {l.detail}</span>{/if}
								<span class="cell-sub mono">{e.envelope.correlation_id} · {e.entry_id}</span>
							</summary>
							<JsonView value={e} />
						</details>
					</li>
				{/each}
			</ul>
		{/if}
	{/if}
</Drawer>

<style>
	.role-note {
		margin: 0 0 10px;
	}
	.entries li {
		display: block;
	}
	.entries summary {
		cursor: pointer;
		display: flex;
		flex-wrap: wrap;
		gap: 4px 8px;
		align-items: baseline;
		padding: 6px 0;
	}
	.entries summary .cell-sub {
		flex-basis: 100%;
	}
	.entries details[open] summary {
		padding-bottom: 8px;
	}
</style>
