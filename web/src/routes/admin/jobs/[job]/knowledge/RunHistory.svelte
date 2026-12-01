<script lang="ts">
	import { api, guard } from '$lib/app.svelte';
	import { Resource } from '$lib/load.svelte';
	import { fmt } from '$lib/format';
	import { childrenSummary, replaceSummary, resyncToast, runLabel } from '$lib/sources';
	import { t } from '$lib/i18n/locale.svelte';
	import type { Paged, Source, SourceRun } from '$lib/api/types';
	import Status from '$lib/ui/Status.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import FilterInput from '$lib/ui/FilterInput.svelte';
	import { debounce } from '$lib/debounce';

	let { source, canWrite, onchange }: { source: Source; canWrite: boolean; onchange: () => void } = $props();
	/** Older-runs cursor: `''` is the newest page. */
	let before = $state('');
	// The runs search is the server's: `q` goes to the API, not over the loaded page.
	let filter = $state('');
	let q = $state('');
	const pushQ = debounce(() => (q = filter.trim()), 300);
	$effect(() => {
		// Clearing the box applies at once; typing waits out the debounce.
		if (filter.trim() === '') q = '';
		else pushQ();
	});
	const runs = new Resource<Paged<SourceRun>>(() =>
		api().sourceRuns(source.id, { q: q || undefined, limit: 20, before: before || undefined }),
	);
	$effect(() => {
		void source.id;
		void q;
		// A new source or a new search starts at the newest runs: the cursor belongs to the old list.
		before = '';
		runs.refresh();
	});
	function older(next: string) {
		before = next;
		runs.refresh();
	}
	function newer() {
		before = '';
		runs.refresh();
	}
	const next = $derived(runs.value.state === 'ok' ? runs.value.data.next : null);
	let files = $state<File[]>([]);
	let busy = $state(false);
	const running = $derived(
		runs.value.state === 'ok' && runs.value.data.items.some((r) => r.status === 'running'),
	);
	const blocked = $derived(
		!canWrite
			? t('knowledge.needs_admin')
			: running
				? t('knowledge.source.runs.blocked_running')
				: !source.enabled
					? t('knowledge.source.runs.blocked_disabled')
					: source.type === 'file' && files.length === 0
						? t('knowledge.source.runs.blocked_files')
						: '',
	);
	const when = (t: string | null) => (t ? new Date(t).toLocaleString('en-GB') : '—');

	async function resync() {
		busy = true;
		const started: { run: SourceRun | null } = { run: null };
		const ok = await guard(
			async () => {
				started.run = await api().resync(source.id, source.type === 'file' ? files : undefined);
			},
			() => (started.run ? resyncToast(started.run) : t('knowledge.source.resync_started')),
		);
		busy = false;
		if (ok) {
			files = [];
			runs.refresh();
			onchange();
		}
	}
</script>

<section class="runs">
	<div class="row">
		<h3>{t('knowledge.source.runs.title')}</h3>
		{#if source.type === 'file'}
			<input
				type="file"
				multiple
				aria-label={t('knowledge.source.runs.files_aria')}
				disabled={!canWrite}
				onchange={(e) => (files = [...(e.currentTarget.files ?? [])])}
			/>
		{/if}
		<button
			class="btn primary"
			type="button"
			disabled={busy || blocked !== ''}
			title={blocked}
			onclick={resync}
		>
			{t('knowledge.source.runs.resync')}
		</button>
		<button class="btn" type="button" onclick={() => runs.refresh()}>{t('common.refresh')}</button>
	</div>
	<FilterInput
		bind:value={filter}
		label={t('knowledge.source.runs.search_label')}
		placeholder={t('knowledge.source.runs.search_placeholder')}
	/>
	{#if runs.value.state === 'unavailable'}
		<Unavailable reason={runs.value.reason} retry={() => runs.refresh()} />
	{:else if runs.value.state === 'empty'}
		<div class="empty">
			{q ? t('knowledge.source.runs.no_match') : t('knowledge.source.runs.not_synced')}
		</div>
	{:else if runs.value.state === 'ok'}
		<div class="tbl-wrap">
			<table class="tbl dense stack-phone">
				<thead>
					<tr>
						<th>{t('knowledge.started')}</th><th>{t('common.status')}</th><th class="r">
							{t('knowledge.source.runs.col_documents')}
						</th><th>{t('common.details')}</th>
					</tr>
				</thead>
				<tbody>
					{#each runs.value.data.items as r}
						<tr>
							<td data-label={t('knowledge.started')}>
								{when(r.started_at)}<span class="cell-sub" dir="auto">{r.started_by}</span>
							</td>
							<td data-label={t('common.status')}>
								<Status word={r.status} label={runLabel(r.status)} />
								{#if r.children}<span class="cell-sub">{childrenSummary(r.children)}</span>{/if}
								{#if r.stale}<span class="cell-sub">
										{t('knowledge.source.runs.stale')}
									</span>{/if}
							</td>
							<td class="r" data-label={t('knowledge.source.runs.col_documents')}>
								{r.status === 'running' ? '—' : fmt.n(r.document_ids.length)}
							</td>
							<td data-label={t('common.details')}>
								{#if r.error}<span class="cell-sub" dir="auto">{r.error}</span>{/if}
								{#if r.replace_report}<span class="cell-sub">{replaceSummary(r.replace_report)}</span>{/if}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
		<div class="row">
			<button class="btn" type="button" disabled={!before || runs.refreshing} onclick={newer}>
				{t('ui.pagination.newer')}
			</button>
			<span class="muted" role="status">
				{next
					? t('knowledge.source.runs.page_more', { count: runs.value.data.items.length })
					: t('knowledge.source.runs.page_end', { count: runs.value.data.items.length })}
			</span>
			<button
				class="btn"
				type="button"
				disabled={!next || runs.refreshing}
				onclick={() => next && older(next)}
			>
				{t('ui.pagination.older')}
			</button>
		</div>
	{:else}
		<p class="muted">{t('common.loading')}</p>
	{/if}
</section>

<style>
	.runs {
		margin-top: 16px;
	}
</style>
