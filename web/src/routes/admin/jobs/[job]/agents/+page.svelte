<script lang="ts">
	import Freshness from '$lib/ui/Freshness.svelte';
	import { api } from '$lib/app.svelte';
	import { Resource } from '$lib/load.svelte';
	import type { AgentKind, AgentView, Paged } from '$lib/api/types';
	import type { AdminKey } from '$lib/i18n/messages';
	import { t } from '$lib/i18n/locale.svelte';
	import Card from '$lib/ui/Card.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Chip from '$lib/ui/Chip.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import KeyValues from '$lib/ui/KeyValues.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import { streamLabel } from '../buses/labels';

	const agents = new Resource<Paged<AgentView>>(() => api().agents());
	agents.refresh();
	let sel = $state<AgentView | null>(null);
	let open = $state(false);
	const GROUPS: [AgentKind, AdminKey][] = [
		['front', 'jobs.agents.group.front'],
		['coordination', 'jobs.agents.group.coordination'],
		['worker', 'jobs.agents.group.worker'],
		['bridge', 'jobs.agents.group.bridge'],
	];
	const KIND: Record<AgentKind, AdminKey> = {
		front: 'jobs.agents.kind.front',
		coordination: 'jobs.agents.kind.coordination',
		worker: 'jobs.agents.kind.worker',
		bridge: 'jobs.agents.kind.bridge',
	};
	const busVariant = (s: string) =>
		s.startsWith('bus:customer')
			? 'cust'
			: s.startsWith('bus:worker')
				? 'work'
				: s.startsWith('bus:tool')
					? 'tool'
					: 'muted';
	// AgentView.status: idle = no consumer in its group yet; warn = lag > 20 or pending > 10 (plan 05 routes::agents)
	const LABEL: Record<AgentView['status'], AdminKey> = {
		idle: 'jobs.agents.status.idle',
		ok: 'jobs.agents.status.ok',
		warn: 'jobs.agents.status.warn',
	};
</script>

<header class="page-head">
	<div>
		<h1>{t('jobs.agents.title')}</h1>
		<p>{t('jobs.agents.intro')}</p>
	</div>
	<div class="actions">
		<Freshness resource={agents} />
	</div>
</header>

{#if agents.value.state === 'loading'}
	<p class="muted">{t('common.loading')}</p>
{:else if agents.value.state === 'unavailable'}
	<Unavailable reason={agents.value.reason} retry={() => agents.refresh()} />
{:else if agents.value.state === 'empty'}
	<div class="empty">{t('jobs.agents.empty')}</div>
{:else}
	{#each GROUPS as [kind, labelKey]}
		{@const list = agents.value.data.items.filter((a) => a.kind === kind)}
		{#if list.length}
			<Card title="{t(labelKey)} · {list.length}">
				<div class="grid g3">
					{#each list as a}
						<button
							type="button"
							class="card ag-card"
							onclick={() => {
								sel = a;
								open = true;
							}}
						>
							<div class="split">
								<b>{a.name}</b>
								<Status word={a.status} label={t(LABEL[a.status])} />
							</div>
							<div class="chips">
								{#each a.model_routes as r}<Chip text={r} variant="accent" />{/each}
								{#if a.model_routes.length === 0}<Chip text={t('jobs.agents.no_model')} />{/if}
							</div>
							{#if a.streams.length}
								<span class="ag-io">
									<span class="label">{t('jobs.agents.reads')}</span><span class="chips">
										{#each a.streams as st}<Chip
												text={streamLabel(st)}
												title={st}
												variant={busVariant(st)}
											/>{/each}
									</span>
								</span>
							{/if}
							<span class="muted">
								{a.consumers === 1
									? t('jobs.agents.consumers_one')
									: t('jobs.agents.consumers_many', { count: a.consumers })} ·
								<b class:warn-num={a.status === 'warn'}>{a.pending}</b>
								{t('jobs.agents.pending_word')} · {t('jobs.agents.lag_word')}
								<b class:warn-num={a.status === 'warn'}>{a.lag}</b>
							</span>
						</button>
					{/each}
				</div>
			</Card>
		{/if}
	{/each}
{/if}

<Drawer bind:open title={sel?.name ?? ''} wide>
	{#if sel}
		<KeyValues
			pairs={[
				[t('jobs.agents.id'), sel.id],
				[t('jobs.agents.kind_label'), t(KIND[sel.kind])],
				[t('jobs.agents.consumer_group'), sel.group],
				[t('jobs.agents.tool'), sel.tool ?? '—'],
				[t('jobs.agents.consumers_label'), String(sel.consumers)],
				[t('jobs.agents.pending_label'), t('jobs.agents.pending_value', { count: sel.pending })],
				[t('jobs.agents.lag_label'), t('jobs.agents.lag_value', { count: sel.lag })],
			]}
		/>
		<h3>{t('jobs.agents.streams_reads')}</h3>
		{#if sel.streams.length === 0}
			<div class="empty">{t('jobs.agents.no_streams')}</div>
		{:else}
			<div class="chips">
				{#each sel.streams as st}<Chip text={streamLabel(st)} title={st} variant={busVariant(st)} />{/each}
			</div>
		{/if}
		<h3>{t('jobs.agents.model_routes')}</h3>
		{#if sel.model_routes.length === 0}
			<p class="muted">{t('jobs.agents.no_model_routes')}</p>
		{:else}
			<div class="chips">
				{#each sel.model_routes as r}<Chip text={r} variant="accent" />{/each}
			</div>
			<a class="btn" href="/admin/providers">{t('jobs.agents.edit_providers')}</a>
		{/if}
	{/if}
</Drawer>

<style>
	.ag-card {
		all: unset;
		box-sizing: border-box;
		cursor: pointer;
		display: grid;
		gap: 8px;
		padding: 12px 14px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--bg);
	}
	.ag-card:hover {
		border-color: var(--muted);
	}
	.ag-io {
		display: grid;
		gap: 4px;
		min-width: 0;
	}
	.warn-num {
		color: var(--warn);
	}
	.ag-card:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
</style>
