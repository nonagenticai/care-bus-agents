<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { setQuery } from '$lib/query';
	import Pagination from '$lib/ui/Pagination.svelte';
	import { api, app } from '$lib/app.svelte';
	import { Resource } from '$lib/load.svelte';
	import { debounce } from '$lib/debounce';
	import type { AuditRow, Paged } from '$lib/api/types';
	import { t } from '$lib/i18n/locale.svelte';
	import { ACTOR_TYPES, RESOURCE_TYPES, actorTypeKey, auditSummary, resourceTypeKey } from './labels';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Card from '$lib/ui/Card.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import KeyValues from '$lib/ui/KeyValues.svelte';
	import JsonView from '$lib/ui/JsonView.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';

	const PAGE = 100;
	const q = $derived(page.url.searchParams.get('q') ?? '');
	const actorType = $derived(page.url.searchParams.get('actor_type') ?? '');
	const status = $derived(page.url.searchParams.get('status') ?? '');
	const resourceType = $derived(page.url.searchParams.get('resource_type') ?? '');
	const job = $derived(page.url.searchParams.get('job') ?? '');
	const before = $derived(page.url.searchParams.get('before') ?? '');
	const filtered = $derived(
		q !== '' || actorType !== '' || status !== '' || resourceType !== '' || job !== '' || before !== '',
	);
	// The search box keeps its own text; the URL (and so the request) follows it after a pause.
	let text = $state(untrack(() => q));
	$effect(() => {
		text = q;
	});
	const pushText = debounce((v: string) => void setQuery({ q: v }), 250);
	const query = () => ({
		q: q || undefined,
		actor_type: actorType || undefined,
		status: status || undefined,
		resource_type: resourceType || undefined,
		job: job || undefined,
		before: before || undefined,
		limit: PAGE,
	});

	const res = new Resource<Paged<AuditRow>>(
		() => api().audit(query()),
		(p) => p.items.length === 0,
	);
	const view = $derived(res.value);
	// A filter change starts from the loading state; Freshness refresh keeps the rows on screen.
	function run() {
		res.value = { state: 'loading' };
		void res.refresh();
	}
	$effect(() => {
		void q;
		void actorType;
		void status;
		void resourceType;
		void job;
		void before;
		run();
	});

	let open = $state(false);
	let sel = $state<AuditRow | null>(null);
	const when = (iso: string) => iso.replace('T', ' ').slice(0, 19);
	/** The label of an actor/resource type: the catalog's, else the raw value (as it always was). */
	const actorText = (v: string) => {
		const key = actorTypeKey(v);
		return key ? t(key) : v.replaceAll('_', ' ');
	};
	const resourceText = (v: string) => {
		const key = resourceTypeKey(v);
		return key ? t(key) : v.replaceAll('_', ' ');
	};
	function select(r: AuditRow) {
		sel = r;
		open = true;
	}
	const get_text = () => text;
	const set_text = (v: string) => {
		text = v;
		pushText(v);
	};
	const get_actorType = () => actorType;
	const set_actorType = (v: string) => void setQuery({ actor_type: v });
	const get_status = () => status;
	const set_status = (v: string) => void setQuery({ status: v });
	const get_resourceType = () => resourceType;
	const set_resourceType = (v: string) => void setQuery({ resource_type: v });
	const get_job = () => job;
	const set_job = (v: string) => void setQuery({ job: v });
	function clear() {
		text = '';
		void setQuery({ q: '', actor_type: '', status: '', resource_type: '', job: '' });
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('admin.audit.title')}</h1>
		<p>{t('admin.audit.intro')}</p>
	</div>
	<div class="actions"><Freshness resource={res} /></div>
</header>

<Card cls="flush">
	<div class="row" style="padding:12px 16px">
		<!-- prettier-ignore -->
		<input
			class="input"
			style="flex:1;min-width:180px"
			bind:value={get_text, set_text}
			placeholder={t('admin.audit.search_placeholder')}
			aria-label={t('admin.audit.search_aria')}
		/>
		<!-- prettier-ignore -->
		<select
			class="input"
			style="width:auto"
			bind:value={get_actorType, set_actorType}
			aria-label={t('admin.audit.actor_aria')}
		>
			<option value="">{t('admin.audit.all_actors')}</option>
			{#each ACTOR_TYPES as [k, l]}<option value={k}>{t(l)}</option>{/each}
		</select>
		<!-- prettier-ignore -->
		<select
			class="input"
			style="width:auto"
			bind:value={get_status, set_status}
			aria-label={t('admin.audit.col.status')}
		>
			<option value="">{t('admin.audit.all_statuses')}</option>
			<option value="success">{t('admin.audit.status.success')}</option>
			<option value="failure">{t('admin.audit.status.failure')}</option>
		</select>
		<!-- prettier-ignore -->
		<select
			class="input"
			style="width:auto"
			bind:value={get_resourceType, set_resourceType}
			aria-label={t('admin.audit.resource_aria')}
		>
			<option value="">{t('admin.audit.all_resources')}</option>
			{#each RESOURCE_TYPES as [k, l]}<option value={k}>{t(l)}</option>{/each}
		</select>
		{#if app.jobs.length > 1}
			<!-- prettier-ignore -->
			<select
				class="input"
				style="width:auto"
				bind:value={get_job, set_job}
				aria-label={t('admin.audit.job_aria')}
			>
				<option value="">{t('admin.audit.all_jobs')}</option>
				{#each app.jobs as j (j.key)}<option value={j.key}>{j.label}</option>{/each}
			</select>
		{/if}
		{#if filtered}<button class="btn sm" type="button" onclick={clear}>{t('admin.audit.clear')}</button>{/if}
	</div>

	{#if view.state === 'loading'}
		<p class="muted" style="padding:0 16px 16px">{t('common.loading')}</p>
	{:else if view.state === 'unavailable'}
		<div style="padding:0 16px 16px">
			<Unavailable reason={view.reason} retry={res.retry} />
		</div>
	{:else if view.state === 'empty'}
		<div class="empty" style="padding:0 16px 16px">
			{filtered ? t('admin.audit.empty_filtered') : t('admin.audit.empty')}
		</div>
	{:else}
		<div class="tbl-wrap">
			<table class="tbl clickable dense stack-phone">
				<thead>
					<tr>
						<th>{t('admin.audit.col.when')}</th>
						<th>{t('admin.audit.col.actor')}</th>
						<th>{t('admin.audit.col.action')}</th>
						<th>{t('admin.audit.col.resource')}</th>
						<th>{t('admin.audit.col.status')}</th>
					</tr>
				</thead>
				<tbody>
					{#each view.state === 'ok' ? view.data.items : [] as r (r.id)}
						<tr onclick={() => select(r)}>
							<td data-label={t('admin.audit.col.when')}>
								<button
									type="button"
									class="table-action mono"
									onclick={(e) => {
										e.stopPropagation();
										select(r);
									}}
								>
									{when(r.timestamp)}
								</button>
							</td>
							<td data-label={t('admin.audit.col.actor')}>
								{actorText(r.actor_type)}<span class="cell-sub mono" dir="auto">{r.actor_id}</span>
							</td>
							<td class="mono" data-label={t('admin.audit.col.action')} dir="auto">{r.action_type}</td>
							<td data-label={t('admin.audit.col.resource')}>
								{resourceText(r.resource_type)}<span class="cell-sub mono" dir="auto">{r.resource_id}</span>
							</td>
							<td data-label={t('admin.audit.col.status')}>
								<Status
									word={r.status}
									label={r.status === 'success'
										? t('admin.audit.status.success')
										: t('admin.audit.status.failure')}
								/>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</Card>

{#if view.state === 'ok' || (view.state === 'empty' && view.data.next)}<Pagination
		next={view.data.next}
		count={view.data.items.length}
		busy={res.refreshing}
	/>
{:else if before && view.state !== 'loading'}<Pagination escape next={null} count={0} />{/if}
<Drawer bind:open title={sel ? `${sel.action_type} · ${resourceText(sel.resource_type)}` : ''}>
	{#if sel}
		<KeyValues pairs={auditSummary(sel, t)} />
		<h3>{t('common.details')}</h3>
		{#if Object.keys(sel.details ?? {}).length}<JsonView value={sel.details} />{:else}<p class="muted">
				{t('admin.audit.no_details')}
			</p>{/if}
	{/if}
</Drawer>
