<script lang="ts">
	import { api } from '$lib/app.svelte';
	import { Resource } from '$lib/load.svelte';
	import { fmt } from '$lib/format';
	import type { Paged, ToolInfo } from '$lib/api/types';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Card from '$lib/ui/Card.svelte';
	import Chip from '$lib/ui/Chip.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import FilterInput from '$lib/ui/FilterInput.svelte';
	import JsonView from '$lib/ui/JsonView.svelte';
	import SortTh from '$lib/ui/SortTh.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Loading from '$lib/ui/Loading.svelte';
	import { nextSort, sortRows, type SortState } from '$lib/sort';
	import { debounce } from '$lib/debounce';
	import { t } from '$lib/i18n/locale.svelte';
	import { schemaFields } from './schema';

	let filter = $state('');
	let search = $state('');
	const pushSearch = debounce(() => (search = filter.trim()), 300);
	$effect(() => {
		// Clearing the box applies at once; typing waits out the debounce.
		if (filter.trim() === '') search = '';
		else pushSearch();
	});
	const tools = new Resource<Paged<ToolInfo>>(() => api().tools(search || undefined));
	$effect(() => {
		// The API filters the catalogue, so a new search reloads the list.
		void search;
		tools.refresh();
	});
	let open = $state(false);
	let sel = $state<ToolInfo | null>(null);
	let sort = $state<SortState | null>(null);
	const toggleSort = (key: string) => (sort = nextSort(sort, key));
	const group = (name: string) => name.split('_')[0] ?? name;
	const rows = $derived(tools.value.state === 'ok' ? tools.value.data.items : []);
	const shown = $derived(
		sortRows(rows, sort, (t, key) => {
			switch (key) {
				case 'tool':
					return t.name;
				case 'group':
					return group(t.name);
				case 'calls':
					return t.calls_24h;
				case 'errors':
					return t.error_rate;
				case 'p95':
					return t.p95_ms;
				default:
					return null;
			}
		}),
	);

	function select(t: ToolInfo) {
		sel = t;
		open = true;
	}

	function clearSearch() {
		filter = '';
		search = '';
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('jobs.tools.title')}</h1>
		<p>{t('jobs.tools.intro')}</p>
	</div>
	<div class="actions"><Freshness resource={tools} /></div>
</header>

{#if tools.value.state === 'loading'}
	<Loading />
{:else if tools.value.state === 'unavailable'}
	<Unavailable reason={tools.value.reason} retry={() => tools.refresh()} />
{:else if tools.value.state === 'empty' && !search}
	<div class="empty">{t('jobs.tools.empty')}</div>
{:else}
	<FilterInput
		bind:value={filter}
		label={t('jobs.tools.search')}
		placeholder={t('jobs.tools.search_placeholder')}
	/>
	{#if tools.value.state === 'empty'}
		<div class="empty">
			{t('jobs.tools.no_match', { search })}
			<button class="btn" onclick={clearSearch}>{t('jobs.tools.clear_search')}</button>
		</div>
	{:else}
		<Card cls="flush">
			<div class="tbl-wrap">
				<table class="tbl clickable stack-phone">
					<thead>
						<tr>
							<SortTh key="tool" label={t('jobs.tools.col.tool')} {sort} onSort={toggleSort} />
							<SortTh key="group" label={t('jobs.tools.col.group')} {sort} onSort={toggleSort} />
							<th>{t('jobs.tools.col.description')}</th>
							<SortTh key="calls" label={t('jobs.tools.col.calls')} cls="r" {sort} onSort={toggleSort} />
							<SortTh
								key="errors"
								label={t('jobs.tools.col.error_rate')}
								cls="r"
								{sort}
								onSort={toggleSort}
							/>
							<SortTh key="p95" label={t('jobs.tools.col.p95')} cls="r" {sort} onSort={toggleSort} />
						</tr>
					</thead>
					<tbody>
						{#each shown as tool}
							<tr>
								<td class="mono" data-label={t('jobs.tools.col.tool')}>
									<button type="button" class="table-action" onclick={() => select(tool)}>{tool.name}</button>
								</td>
								<td data-label={t('jobs.tools.col.group')}>
									<Chip text={group(tool.name)} variant="tool" />
								</td>
								<td data-label={t('jobs.tools.col.description')} dir="auto">
									{tool.description ?? t('jobs.tools.no_description')}
								</td>
								<td class="r" data-label={t('jobs.tools.col.calls')}>{fmt.n(tool.calls_24h)}</td>
								<td class="r" data-label={t('jobs.tools.col.error_rate')}>{fmt.pct(tool.error_rate)}</td>
								<td class="r" data-label={t('jobs.tools.col.p95')}>{fmt.ms(tool.p95_ms)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</Card>
	{/if}
{/if}

<Drawer bind:open title={sel?.name ?? ''} wide>
	{#if sel}
		<p dir="auto">{sel.description ?? t('jobs.tools.no_description')}</p>
		{const fields = $derived(schemaFields(sel.input_schema))}
		<h3>{t('jobs.tools.inputs')}</h3>
		{#if fields.length}
			<div class="tbl-wrap">
				<table class="tbl dense stack-phone">
					<thead>
						<tr>
							<th>{t('common.name')}</th><th>{t('jobs.tools.col.type')}</th><th>
								{t('common.required')}
							</th><th>{t('jobs.tools.col.description')}</th>
						</tr>
					</thead>
					<tbody>
						{#each fields as f (f.name)}
							<tr>
								<td class="mono" data-label={t('common.name')}>{f.name}</td>
								<td class="mono" data-label={t('jobs.tools.col.type')}>{f.type}</td>
								<td data-label={t('common.required')}>
									{f.required ? t('common.required') : t('common.optional')}
								</td>
								<td data-label={t('jobs.tools.col.description')} dir="auto">
									{f.description || '—'}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{:else}
			<p class="muted">{t('jobs.tools.no_inputs')}</p>
		{/if}
		<details>
			<summary>{t('jobs.tools.schema_json')}</summary>
			<JsonView value={sel.input_schema} />
		</details>
	{/if}
</Drawer>
