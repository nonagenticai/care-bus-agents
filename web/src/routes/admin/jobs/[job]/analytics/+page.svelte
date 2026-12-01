<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { api } from '$lib/app.svelte';
	import { Resource } from '$lib/load.svelte';
	import { fmt } from '$lib/format';
	import { jobPath } from '$lib/scope';
	import { analyticsKpis, kpiDelta, toolBudgetMs, toSeries, type KpiView } from './series';
	import type { Analytics } from '$lib/api/types';
	import type { AdminKey } from '$lib/i18n/messages';
	import { t } from '$lib/i18n/locale.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Card from '$lib/ui/Card.svelte';
	import Seg from '$lib/ui/Seg.svelte';
	import LineChart from '$lib/ui/LineChart.svelte';
	import BarsH from '$lib/ui/BarsH.svelte';
	import Meter from '$lib/ui/Meter.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Kpi from '$lib/ui/Kpi.svelte';

	const job = $derived(page.params.job ?? '');
	let range = $state('28');
	const data = new Resource<Analytics>(
		() => api().analytics(range === '7' ? 7 : 28),
		(a) => a.days.every((d) => d.completed + d.not_eligible + d.failed + d.open === 0),
	);
	const show = (k: KpiView) =>
		k.value == null ? null : k.unit === 'pct' ? fmt.pct(k.value) : fmt.n(k.value);
	/** A bar opens the case list filtered to that request type. */
	function openType(i: number) {
		const v = data.value;
		if (v.state !== 'ok') return;
		const row = v.data.by_type[i];
		if (row) void goto(jobPath(job, `/cases?request_type=${encodeURIComponent(row.request_type)}`));
	}
	/** The series labels are built in series.ts; map each to its catalog key at render. */
	const KPI_LABEL: Record<string, AdminKey> = {
		Cases: 'jobs.analytics.cases',
		'Resolved by agents': 'jobs.analytics.outcome.resolved',
		'Not eligible': 'jobs.analytics.outcome.not_eligible',
		'Handed to a person': 'jobs.analytics.outcome.handed',
		Retries: 'jobs.analytics.retries',
	};
	const kpiLabel = (label: string) => {
		const key = KPI_LABEL[label];
		return key ? t(key) : label;
	};
	const UNAVAILABLE: Record<string, AdminKey> = {
		'no cases in this period': 'jobs.analytics.unavailable.no_cases_period',
		'no cases yet': 'jobs.analytics.unavailable.no_cases_yet',
		'no resolved cases yet': 'jobs.analytics.unavailable.no_resolved',
	};
	const unavailableText = (reason: string) => {
		const key = UNAVAILABLE[reason];
		return key ? t(key) : reason;
	};
	const SERIES_LABEL: Record<string, AdminKey> = {
		completed: 'jobs.analytics.outcome.resolved',
		not_eligible: 'jobs.analytics.outcome.not_eligible',
		failed: 'jobs.analytics.outcome.handed',
	};
	const translatedSeries = (a: Analytics) =>
		toSeries(a).map((s) => {
			const key = SERIES_LABEL[s.key];
			return key ? { ...s, label: t(key) } : s;
		});
	const OUTCOMES = [
		{ cls: 's-ok', key: 'jobs.analytics.outcome.resolved' },
		{ cls: 's-warn', key: 'jobs.analytics.outcome.not_eligible' },
		{ cls: 's-err', key: 'jobs.analytics.outcome.handed' },
	] as const;
	$effect(() => {
		void range;
		data.refresh();
	});
</script>

<header class="page-head">
	<div>
		<h1>{t('jobs.analytics.title')}</h1>
		<p>{t('jobs.analytics.intro')}</p>
	</div>
	<div class="actions">
		<Freshness resource={data} />
		<Seg
			items={[
				['7', t('jobs.analytics.days_7')],
				['28', t('jobs.analytics.days_28')],
			]}
			bind:active={range}
		/>
	</div>
</header>

{#if data.value.state === 'loading'}
	<p class="muted">{t('common.loading')}</p>
{:else if data.value.state === 'unavailable'}
	<Unavailable reason={data.value.reason} retry={() => data.refresh()} />
{:else if data.value.state === 'empty'}
	<div class="empty">
		{t('jobs.analytics.empty_intro')} <a href="/console">{t('jobs.analytics.empty_console')}</a>
		{t('jobs.analytics.empty_outro')}
	</div>
{:else}
	{@const a = data.value.data}
	<div class="kpis">
		{#each analyticsKpis(a) as k}
			<Kpi
				label={kpiLabel(k.label)}
				value={show(k)}
				delta={kpiDelta(k)}
				good={k.good ?? 'up'}
				unavailable={unavailableText(k.unavailable)}
				note={k.label === 'Retries' ? t('jobs.analytics.retries_note') : ''}
			/>
		{/each}
	</div>
	<Card title={t('jobs.analytics.cases_chart')} sub={t('jobs.analytics.cases_chart_sub')}>
		<LineChart
			labels={a.days.map((d) => d.day.slice(5))}
			series={translatedSeries(a)}
			ariaLabel={t('jobs.analytics.cases_chart')}
		/>
	</Card>
	<Card title={t('jobs.analytics.types_chart')} sub={t('jobs.analytics.types_chart_sub')}>
		{#if a.by_type.length === 0}
			<div class="empty">{t('jobs.analytics.no_finished')}</div>
		{:else}
			<BarsH
				items={a.by_type.map((row) => ({
					label: row.request_type,
					parts: [
						{ v: row.completed, cls: 's-ok', label: t('jobs.analytics.outcome.resolved') },
						{ v: row.not_eligible, cls: 's-warn', label: t('jobs.analytics.outcome.not_eligible') },
						{ v: row.failed, cls: 's-err', label: t('jobs.analytics.outcome.handed') },
					],
				}))}
				onClick={openType}
				ariaLabel={t('jobs.analytics.types_chart')}
			/>
			<div class="legend">
				{#each OUTCOMES as o}<span><i class="sw {o.cls}"></i>{t(o.key)}</span>{/each}
			</div>
		{/if}
	</Card>
	{#if a.by_type.length}
		<Card title={t('jobs.analytics.per_type')} sub={t('jobs.analytics.per_type_sub')} cls="flush">
			<div class="tbl-wrap">
				<table class="tbl dense">
					<thead>
						<tr>
							<th>{t('jobs.analytics.request_type')}</th><th class="r">{t('jobs.analytics.cases')}</th><th
								class="r"
							>
								{t('jobs.analytics.auto_resolved')}
							</th><th class="r">
								{t('jobs.analytics.outcome.not_eligible')}
							</th><th class="r">{t('jobs.analytics.outcome.handed')}</th><th class="r">
								{t('jobs.analytics.retries')}
							</th><th class="r">{t('jobs.analytics.median_time')}</th>
						</tr>
					</thead>
					<tbody>
						{#each a.by_type as row}
							<tr>
								<td class="mono">{row.request_type}</td>
								<td class="r">{fmt.n(row.cases)}</td>
								<td class="r">{fmt.pct(row.cases ? row.completed / row.cases : null)}</td>
								<td class="r">{fmt.n(row.not_eligible)}</td>
								<td class="r">{fmt.n(row.failed)}</td>
								<td class="r">{fmt.n(row.retries)}</td>
								<td class="r">{fmt.ms(row.p50_ms)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</Card>
	{/if}
	<Card title={t('jobs.analytics.tool_latency')} sub={t('jobs.analytics.tool_latency_sub')} cls="flush">
		<div class="tbl-wrap">
			<table class="tbl dense">
				<thead>
					<tr>
						<th>{t('jobs.analytics.tool')}</th><th class="r">{t('jobs.analytics.p50')}</th><th class="r">
							{t('jobs.analytics.p95')}
						</th><th>{t('jobs.analytics.p95_timeout')}</th>
					</tr>
				</thead>
				<tbody>
					{#if a.latency.length === 0}
						<tr><td colspan="4" class="muted">{t('jobs.analytics.no_tool_calls')}</td></tr>
					{/if}
					{#each a.latency as l}
						{@const budget = toolBudgetMs(l.tool)}
						<tr>
							<td class="mono">{l.tool}</td>
							<td class="r">{fmt.ms(l.p50_ms)}</td>
							<td class="r">{fmt.ms(l.p95_ms)}</td>
							<td>
								{#if l.p95_ms != null}
									<span class="budget">
										<Meter
											value={l.p95_ms / budget}
											cls={l.p95_ms > budget ? 's-err' : l.p95_ms > budget * 0.8 ? 's-warn' : 's-ok'}
										/>
										<span class="mono muted">{fmt.ms(l.p95_ms)} / {fmt.ms(budget)}</span>
									</span>
								{:else}
									<span class="muted">{t('jobs.analytics.no_latency')}</span>
								{/if}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
{/if}

<style>
	.budget {
		display: inline-flex;
		gap: 8px;
		align-items: center;
	}
</style>
