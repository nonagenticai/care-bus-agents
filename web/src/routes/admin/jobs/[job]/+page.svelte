<script lang="ts">
	import { jobPath } from '$lib/scope';
	import Freshness from '$lib/ui/Freshness.svelte';
	import { api, app } from '$lib/app.svelte';
	import { Resource } from '$lib/load.svelte';
	import { fmt } from '$lib/format';
	import { kpiDelta, overviewKpis, type KpiView } from './analytics/series';
	import { t } from '$lib/i18n/locale.svelte';
	import type { StringKey } from '$lib/i18n/messages';
	import type { Overview } from '$lib/api/types';
	import Kpi from '$lib/ui/Kpi.svelte';
	import Card from '$lib/ui/Card.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Loading from '$lib/ui/Loading.svelte';

	const overview = new Resource<Overview>(
		() => api().overview(),
		() => false,
	);
	overview.refresh();
	const show = (k: KpiView) =>
		k.value == null
			? null
			: k.unit === 'pct'
				? fmt.pct(k.value)
				: k.unit === 'ms'
					? fmt.ms(k.value)
					: fmt.n(k.value);
	const HEALTH_LABEL: Record<'ok' | 'down' | 'unconfigured', StringKey> = {
		ok: 'jobs_content.dashboard.health.ok',
		down: 'jobs_content.dashboard.health.down',
		unconfigured: 'jobs_content.dashboard.health.unconfigured',
	};
	const SEVERITY_LABEL: Record<'err' | 'warn', StringKey> = {
		err: 'jobs_content.dashboard.severity.err',
		warn: 'jobs_content.dashboard.severity.warn',
	};
</script>

<header class="page-head">
	<div>
		<h1>{t('jobs_content.dashboard.title')}</h1>
		<p>
			{t('jobs_content.dashboard.sub', {
				job: app.jobs.find((j) => j.key === app.job)?.label ?? app.job,
			})}
		</p>
	</div>
	<div class="actions">
		<a class="btn" href="/console">{t('jobs_content.dashboard.open_console')}</a>
		<Freshness resource={overview} />
	</div>
</header>

{#if overview.value.state === 'loading'}
	<Loading />
{:else if overview.value.state === 'unavailable'}
	<Unavailable reason={overview.value.reason} retry={() => overview.refresh()} />
{:else if overview.value.state === 'ok'}
	{const o = $derived(overview.value.data)}
	<div class="kpis">
		{#each overviewKpis(o, t) as k}
			<Kpi
				label={k.label}
				value={show(k)}
				delta={kpiDelta(k)}
				good={k.good ?? 'up'}
				unavailable={k.unavailable}
			/>
		{/each}
	</div>
	<div class="grid g-main">
		<Card title={t('jobs_content.dashboard.attention')} sub={t('jobs_content.dashboard.attention_sub')}>
			{#if o.attention.length === 0}<div class="empty">
					{t('jobs_content.dashboard.attention_empty')}
				</div>{/if}
			<ul class="list-plain">
				{#each o.attention as a}
					<li>
						<a class="attn-link" href={jobPath(app.job, `/${a.page}`)}>
							<Status word={a.severity} label={t(SEVERITY_LABEL[a.severity])} /><span
								class="cell-title"
								dir="auto"
							>
								{a.title}
							</span>
						</a>
					</li>
				{/each}
			</ul>
		</Card>
		<Card title={t('jobs_content.dashboard.health_card')}>
			<ul class="list-plain">
				{#each o.health as h}
					<li>
						<span>
							<span class="cell-title" dir="auto">{h.name}</span>{#if h.detail}<span
									class="cell-sub mono"
									dir="auto"
								>
									{h.detail}
								</span>{/if}
						</span>
						<Status word={h.status} label={t(HEALTH_LABEL[h.status])} />
					</li>
				{/each}
			</ul>
		</Card>
	</div>
{/if}

<style>
	.attn-link {
		display: flex;
		gap: 10px;
		align-items: flex-start;
		text-decoration: none;
		color: inherit;
		width: 100%;
	}
	.attn-link :global(.st) {
		flex: none;
		min-width: 76px;
		white-space: nowrap;
	}
	.attn-link:hover .cell-title {
		color: var(--accent);
	}
</style>
