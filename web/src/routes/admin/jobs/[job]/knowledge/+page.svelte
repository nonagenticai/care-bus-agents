<script lang="ts">
	import Freshness from '$lib/ui/Freshness.svelte';
	import { page } from '$app/state';
	import Pagination from '$lib/ui/Pagination.svelte';
	import { api } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { Resource } from '$lib/load.svelte';
	import { fmt } from '$lib/format';
	import { SOURCE_TYPES, runLabel } from '$lib/sources';
	import { t } from '$lib/i18n/locale.svelte';
	import type { OntologyEntity, Paged, Source, StoreNode } from '$lib/api/types';
	import Card from '$lib/ui/Card.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import FilterInput from '$lib/ui/FilterInput.svelte';
	import SortTh from '$lib/ui/SortTh.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Loading from '$lib/ui/Loading.svelte';
	import TextButton from '$lib/ui/TextButton.svelte';
	import { nextSort, type SortState } from '$lib/sort';
	import { debounce } from '$lib/debounce';
	import { setQuery } from '$lib/query';
	import SourceEditor from './SourceEditor.svelte';
	import RunHistory from './RunHistory.svelte';

	const before = $derived(page.url.searchParams.get('before') ?? '');
	// The list searches and sorts on the server; a sorted page answers `o:<n>`, the default page a name cursor.
	let filter = $state('');
	let search = $state('');
	let sort = $state<SortState | null>(null);
	const pushSearch = debounce(() => {
		const next = filter.trim();
		if (next === search) return;
		search = next;
		// A new term belongs to page one: a cursor from the old one would skip the newest matches.
		if (before) void setQuery({ before: '', previous: '' });
	}, 300);
	$effect(() => {
		// Clearing the box applies at once; typing waits out the debounce.
		if (filter.trim() === '') {
			if (search !== '') {
				search = '';
				if (before) void setQuery({ before: '', previous: '' });
			}
		} else pushSearch();
	});
	const list = new Resource<Paged<Source>>(() =>
		api().sources({ q: search || undefined, sort: sort?.key, dir: sort?.dir, limit: 200, before }),
	);
	const stores = new Resource<Paged<StoreNode>>(() => api().stores());
	const entities = new Resource<Paged<OntologyEntity>>(() => api().entities());
	// Keep the old rows visible while the next page loads (Resource.refreshing), no reset to 'loading'.
	$effect(() => {
		void before;
		void search;
		void sort?.key;
		void sort?.dir;
		list.refresh();
	});
	stores.refresh();
	entities.refresh();
	const canWrite = $derived(session.can('tenant_admin'));
	let open = $state(false);
	let editorDirty = $state(false);
	let current = $state<Source | null>(null);
	const storeItems = $derived(stores.value.state === 'ok' ? stores.value.data.items : []);
	const entityItems = $derived(entities.value.state === 'ok' ? entities.value.data.items : []);
	const storeName = (id: string) => storeItems.find((s) => s.id === id)?.name ?? id.slice(0, 8);
	const typeLabel = (type: string) => {
		const key = SOURCE_TYPES.find(([k]) => k === type)?.[1];
		return key ? t(key) : type;
	};
	function toggleSort(key: string) {
		sort = nextSort(sort, key);
		// A cursor belongs to the old order: drop it so the sorted list starts at its first page.
		if (before) void setQuery({ before: '', previous: '' });
	}
	const rows = $derived(list.value.state === 'ok' ? list.value.data.items : []);
	function clearSearch() {
		filter = '';
		search = '';
	}
	function edit(s: Source | null) {
		current = s;
		open = true;
	}
	function saved(s: Source | null) {
		if (s) current = s;
		else open = false;
		list.refresh();
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('knowledge.sources.title')}</h1>
		<p>{t('knowledge.sources.intro')}</p>
	</div>
	<div class="actions">
		<a class="btn" href="/admin/knowledge/stores">{t('knowledge.stores.label')}</a>
		<a class="btn" href="/admin/knowledge/jobs">{t('knowledge.jobs.title')}</a>
		<button
			class="btn primary"
			type="button"
			disabled={!canWrite}
			title={canWrite ? '' : t('knowledge.needs_admin')}
			onclick={() => edit(null)}
		>
			{t('knowledge.sources.add')}
		</button>
	</div>
</header>
<Freshness resource={list} />

{#if stores.value.state === 'unavailable'}
	<Unavailable
		reason={t('knowledge.sources.unavailable', { reason: stores.value.reason })}
		retry={() => stores.refresh()}
	/>
{/if}
{#if list.value.state === 'loading'}
	<Loading />
{:else if list.value.state === 'unavailable'}
	<Unavailable reason={list.value.reason} retry={() => list.refresh()} />
{:else if list.value.state === 'empty'}
	{#if search}
		<div class="empty">
			{t('knowledge.sources.empty_filtered')}
			<TextButton label={t('knowledge.clear_search')} onclick={clearSearch} />
		</div>
	{:else}
		<div class="empty">{t('knowledge.sources.empty')}</div>
	{/if}
{:else}
	{#if list.value.data.next}
		<p class="muted" role="status">{t('knowledge.sources.more')}</p>
	{/if}
	<FilterInput
		bind:value={filter}
		label={t('knowledge.sources.search_label')}
		placeholder={t('knowledge.sources.search_placeholder')}
	/>
	<Card cls="flush">
		<div class="tbl-wrap">
			<table class="tbl clickable stack-phone">
				<thead>
					<tr>
						<SortTh key="name" label={t('common.name')} {sort} onSort={toggleSort} />
						<SortTh key="type" label={t('common.type')} {sort} onSort={toggleSort} />
						<th>{t('knowledge.target_store')}</th>
						<th>{t('knowledge.sources.col_last_run')}</th>
						<SortTh key="documents" label={t('knowledge.documents')} cls="r" {sort} onSort={toggleSort} />
						<SortTh key="enabled" label={t('common.enabled')} {sort} onSort={toggleSort} />
					</tr>
				</thead>
				<tbody>
					{#each rows as s}
						<tr>
							<td data-label={t('common.name')}>
								<button type="button" class="table-action" onclick={() => edit(s)} dir="auto">
									{s.name}
								</button>
							</td>
							<td data-label={t('common.type')}>{typeLabel(s.type)}</td>
							<td class="mono" data-label={t('knowledge.target_store')}>{storeName(s.target_store_id)}</td>
							<td data-label={t('knowledge.sources.col_last_run')}>
								{#if s.last_run}
									<Status word={s.last_run.status} label={runLabel(s.last_run.status)} />
									{#if s.last_run.error}<span class="cell-sub" dir="auto">{s.last_run.error}</span>{/if}
								{:else}
									<span class="muted">{t('knowledge.sources.not_synced')}</span>
								{/if}
							</td>
							<td class="r" data-label={t('knowledge.documents')}>
								{s.last_run ? fmt.n(s.last_run.document_count) : '—'}
							</td>
							<td data-label={t('common.enabled')}>{s.enabled ? t('common.yes') : t('common.no')}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
{/if}

{#if list.value.state === 'ok' || list.value.state === 'empty'}
	<Pagination next={list.value.data.next} count={list.value.data.items.length} busy={list.refreshing} />
{/if}
<Drawer bind:open title={current?.name ?? t('knowledge.sources.add')} wide dirty={editorDirty}>
	<SourceEditor
		bind:dirty={editorDirty}
		source={current}
		stores={storeItems}
		entities={entityItems}
		{canWrite}
		onsaved={saved}
	/>
	{#if current}
		<RunHistory source={current} {canWrite} onchange={() => list.refresh()} />
	{/if}
</Drawer>
