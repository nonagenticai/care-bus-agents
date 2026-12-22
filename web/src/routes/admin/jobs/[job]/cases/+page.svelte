<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { setQuery } from '$lib/query';
	import { jobPath } from '$lib/scope';
	import Pagination from '$lib/ui/Pagination.svelte';
	import { api } from '$lib/app.svelte';
	import { Resource } from '$lib/load.svelte';
	import { fmt } from '$lib/format';
	import { areaLabel, areasOf, caseProcedure, spaceLabels } from './lanes';
	import type { CaseRow, ContextSpace, Outcome, Paged } from '$lib/api/types';
	import { CASE_FILTERS } from '$lib/api/types';
	import type { StringKey } from '$lib/i18n/messages';
	import { t, tp } from '$lib/i18n/locale.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Card from '$lib/ui/Card.svelte';
	import FilterInput from '$lib/ui/FilterInput.svelte';
	import Seg from '$lib/ui/Seg.svelte';
	import SortTh from '$lib/ui/SortTh.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Loading from '$lib/ui/Loading.svelte';
	import { debounce } from '$lib/debounce';
	import { nextSort, type SortState } from '$lib/sort';
	const PAGE = 50;
	const outcome = $derived(page.url.searchParams.get('outcome') ?? 'all');
	const area = $derived(page.url.searchParams.get('area') ?? '');
	const requestType = $derived(page.url.searchParams.get('request_type') ?? '');
	const before = $derived(page.url.searchParams.get('before') ?? '');
	const caseParam = $derived(page.url.searchParams.get('case') ?? '');
	// Search and order belong to the server: `filter` is what the box shows, `search` its debounced value sent.
	let filter = $state('');
	let search = $state('');
	let sort = $state<SortState | null>(null);
	const filtered = $derived(
		outcome !== 'all' || area !== '' || requestType !== '' || search !== '' || before !== '',
	);
	// `open` is filtered server-side (outcome IS NULL), so every page of results holds only what it shows.
	const list = new Resource<Paged<CaseRow>>(
		() =>
			api().cases({
				outcome: CASE_FILTERS.find((f) => f === outcome),
				area: area || undefined,
				request_type: requestType || undefined,
				q: search || undefined,
				sort: sort?.key,
				dir: sort?.dir,
				before: before || undefined,
				limit: PAGE,
			}),
		(p) => p.items.length === 0,
	);
	function reload() {
		list.value = { state: 'loading' };
		void list.refresh();
	}
	// The list is the server's: any filter, order or cursor change is a new request.
	$effect(() => {
		void outcome;
		void area;
		void requestType;
		void search;
		void sort?.key;
		void sort?.dir;
		void before;
		reload();
	});
	// Areas are the job's configuration: the areas of its context spaces. The active filter stays selectable
	// even when no space names it (a removed area, or the list has not loaded).
	const spaces = new Resource<Paged<ContextSpace>>(() => api().contextSpaces());
	spaces.refresh();
	const spaceItems = $derived(spaces.value.state === 'ok' ? spaces.value.data.items : []);
	const areaOptions = $derived(areasOf(spaceItems, area));
	// Context-space labels are a nicety: without them the page shows the raw keys.
	const labels = $derived(spaceLabels(spaceItems));
	const rows = $derived(list.value.state === 'ok' ? list.value.data.items : []);
	// `?case=<id>` deep-links (the console links here, and so does every bookmark of the old drawer). The case is
	// a page of its own now — `/cases/<id>` — so the deep link forwards instead of opening a drawer.
	const job = $derived(page.params.job ?? '');
	$effect(() => {
		const id = caseParam;
		if (id) void goto(jobPath(job, `/cases/${encodeURIComponent(id)}`), { replace: true });
	});

	// One keystroke is not one request: the box's value becomes the API's `q` after 300 ms, and at once when cleared.
	let seq = 0;
	const applySearch = debounce((v: string, n: number) => {
		if (n !== seq) return;
		search = v;
		// A new term belongs to page one: a cursor from the old one would skip the newest matches.
		if (before) void setQuery({ before: '', previous: '' });
	}, 300);
	$effect(() => {
		const v = filter;
		seq += 1;
		if (v.trim() === '') {
			if (search !== '') {
				search = '';
				if (before) void setQuery({ before: '', previous: '' });
			}
		} else applySearch(v, seq);
	});
	const toggleSort = (key: string) => {
		sort = nextSort(sort, key);
		// The cursor belongs to the old order: a new sort starts again from the top.
		if (before) void setQuery({ before: '', previous: '' });
	};
	const clearFilters = () => {
		filter = '';
		search = '';
		void setQuery({ outcome: '', area: '', request_type: '', before: '', previous: '' });
	};
	const openCase = (id: string) => void goto(jobPath(job, `/cases/${encodeURIComponent(id)}`));
	// Every filter change starts a new result set: a cursor from the old one would skip or repeat rows.
	const get_outcome = () => outcome;
	const set_outcome = (v: string) => void setQuery({ outcome: v, before: '', previous: '' });
	const get_area = () => area;
	const set_area = (v: string) => void setQuery({ area: v, before: '', previous: '' });
	/** outcomeLabel builds its text in lanes.ts; map the raw outcome to its catalog key at render. */
	const OUTCOME_LABEL: Record<Outcome, StringKey> = {
		completed: 'jobs.cases.outcome.completed',
		not_eligible: 'jobs.cases.outcome.not_eligible',
		failed: 'jobs.cases.outcome.failed',
	};
	const outcomeText = (o: Outcome | null) => {
		if (o === null) return t('jobs.cases.outcome.open');
		const key = OUTCOME_LABEL[o];
		return key ? t(key) : o;
	};
</script>

<header class="page-head">
	<div>
		<h1>{t('jobs.cases.title')}</h1>
		<p>{t('jobs.cases.intro')}</p>
	</div>
	<div class="actions">
		<Freshness resource={list} />
		<!-- prettier-ignore -->
		<Seg
			items={[
				['all', t('jobs.cases.filter_all')],
				['completed', t('jobs.cases.outcome.completed')],
				['not_eligible', t('jobs.cases.outcome.not_eligible')],
				['failed', t('jobs.cases.outcome.failed')],
				['open', t('jobs.cases.outcome.open')],
			]}
			bind:active={get_outcome, set_outcome}
		/>
		<label class="field">
			<span class="label">{t('jobs.cases.area')}</span>
			<!-- prettier-ignore -->
			<select class="input" bind:value={get_area, set_area}>
				<option value="">{t('jobs.cases.all_areas')}</option>
				{#each areaOptions as [k, l]}<option value={k}>{l}</option>{/each}
			</select>
		</label>
	</div>
</header>

{#if list.value.state === 'loading'}
	<Loading />
{:else if list.value.state === 'unavailable'}
	<Unavailable reason={list.value.reason} retry={reload} />
{:else if list.value.state === 'empty'}
	<div class="empty">
		{#if filtered}
			{t('jobs.cases.empty_filtered')}
			<button class="btn" onclick={clearFilters}>{t('jobs.cases.clear_filters')}</button>
		{:else}
			{t('jobs.cases.empty')}
		{/if}
	</div>
{:else}
	<FilterInput
		bind:value={filter}
		label={t('jobs.cases.search')}
		placeholder={t('jobs.cases.search_placeholder')}
	/>
	{#if requestType}
		<button
			type="button"
			class="chip"
			onclick={() => setQuery({ request_type: '', before: '', previous: '' })}
		>
			{t('jobs.cases.request_chip', { type: labels.type(requestType) })}
		</button>
	{/if}
	<Card cls="flush">
		<div class="tbl-wrap">
			<table class="tbl clickable stack-phone">
				<thead>
					<tr>
						<SortTh key="case" label={t('jobs.cases.col.case')} {sort} onSort={toggleSort} />
						<SortTh key="area" label={t('jobs.cases.col.area')} {sort} onSort={toggleSort} />
						<SortTh key="request" label={t('jobs.cases.col.request')} {sort} onSort={toggleSort} />
						<SortTh key="outcome" label={t('jobs.cases.col.outcome')} {sort} onSort={toggleSort} />
						<SortTh key="work" label={t('jobs.cases.col.work_items')} cls="r" {sort} onSort={toggleSort} />
						<SortTh key="time" label={t('jobs.cases.col.time')} cls="r" {sort} onSort={toggleSort} />
					</tr>
				</thead>
				<tbody>
					{#each rows as c (c.case_id)}
						{const proc = $derived(caseProcedure(c, labels.procedure))}
						<tr onclick={() => openCase(c.case_id)}>
							<td data-label={t('jobs.cases.col.case')}>
								<button
									type="button"
									class="table-action mono"
									onclick={(e) => {
										e.stopPropagation();
										openCase(c.case_id);
									}}
								>
									{c.case_id}
								</button><span class="cell-sub mono">{c.customer_id}</span>
							</td>
							<td data-label={t('jobs.cases.col.area')}>{areaLabel(c.area)}</td>
							<td data-label={t('jobs.cases.col.request')} dir="auto">
								{labels.type(c.request_type)}{#if proc?.recorded}<span
										class="cell-sub"
										title={t('jobs.cases.procedure_title')}
									>
										{t('jobs.cases.procedure')} <span class="mono">{proc.text}</span>
									</span>{:else if proc}<span
										class="cell-sub"
										title={t('jobs.cases.procedure_derived_title')}
									>
										{t('jobs.cases.procedure')} <span class="mono">{proc.text}</span> ({t(
											'jobs.cases.from_context_space',
										)})
									</span>{/if}
							</td>
							<td data-label={t('jobs.cases.col.outcome')}>
								<Status word={c.outcome ?? 'open'} label={outcomeText(c.outcome)} />
							</td>
							<td class="r" data-label={t('jobs.cases.col.work_items')}>
								{c.work_items}{c.retries ? tp('jobs.cases.retry_suffix', c.retries) : ''}
							</td>
							<td class="r" data-label={t('jobs.cases.col.time')}>{fmt.ms(c.duration_ms)}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
{/if}

{#if list.value.state === 'ok' || (list.value.state === 'empty' && list.value.data.next)}<Pagination
		next={list.value.data.next}
		count={list.value.data.items.length}
		busy={list.refreshing}
	/>
{:else if before && list.value.state !== 'loading'}<Pagination
		escape
		next={null}
		count={0}
		busy={list.refreshing}
	/>{/if}
