<script lang="ts">
	import { page } from '$app/state';
	import { jobPath } from '$lib/scope';
	import { setQuery } from '$lib/query';
	import { onDestroy, untrack } from 'svelte';
	import { api, app, guard, guardOutcome } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { Resource } from '$lib/load.svelte';
	import { afterPollError } from '$lib/poll';
	import {
		childrenSummary,
		deleteContinues,
		deleteRefusal,
		euros,
		jobCost,
		jobSourceLabel,
		parentJobOf,
		refusalParent,
	} from '$lib/sources';
	import { toast } from '$lib/ui/toaster.svelte';
	import type { ChildrenSummary, IngestJob, Paged, StoreNode } from '$lib/api/types';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Card from '$lib/ui/Card.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import FilterInput from '$lib/ui/FilterInput.svelte';
	import Pagination from '$lib/ui/Pagination.svelte';
	import SortTh from '$lib/ui/SortTh.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import { nextSort, type SortState } from '$lib/sort';
	import { debounce } from '$lib/debounce';
	import { t } from '$lib/i18n/locale.svelte';

	const STATUSES = [
		'queued',
		'running',
		'cancelling',
		'deleting',
		'completed',
		'failed',
		'rejected',
		'cancelled',
	];
	const LIMIT = 100;
	/** While a listed job is still queued, running or cancelling, the list refreshes itself this often. */
	const POLL_MS = 5000;
	let status = $state('');
	let store = $state('');
	/** Older-results cursor from the URL (`?before=`), shared with the Pagination control. */
	const before = $derived(page.url.searchParams.get('before') ?? '');
	// Search and order run on the server (strata_ingest): every row is searched and a sorted page
	// pages by offset, so the list never filters or sorts just the loaded page.
	let filter = $state('');
	/** The debounced text actually sent; `filter` is what the field shows. */
	let search = $state('');
	const pushSearch = debounce((v: string) => (search = v.trim()), 300);
	let sort = $state<SortState | null>(null);
	const jobs = new Resource<Paged<IngestJob>>(() =>
		api().ingestJobs({
			status: status || undefined,
			store_id: store || undefined,
			q: search || undefined,
			sort: sort?.key,
			dir: sort?.dir,
			limit: LIMIT,
			before: before || undefined,
		}),
	);
	const stores = new Resource<Paged<StoreNode>>(() => api().stores());
	stores.refresh();
	$effect(() => {
		void status;
		void store;
		void before;
		void search;
		void sort;
		jobs.refresh();
	});
	/** A filter change always means page one: a cursor from the other filter would skip the newest jobs. */
	function refilter() {
		if (before) void setQuery({ before: '', previous: '' });
	}
	const canWrite = $derived(session.can('tenant_admin'));
	const why = $derived(canWrite ? '' : t('knowledge.needs_admin'));
	let open = $state(false);
	let confirmCancel = $state(false);
	let confirmDelete = $state(false);
	/** A 409 to the last delete, shown in the delete confirm (which stays open). */
	let refusal = $state<string | null>(null);
	/** The parent crawl a `child_of_parent_job` refusal named. */
	let refusedParent = $state<string | null>(null);
	/** The job whose delete strata_ingest is finishing in the background (202): polled until it is gone. */
	let bgDeleting = $state<string | null>(null);
	const DELETE_POLL_MS = 2000;
	let cur = $state<IngestJob | null>(null);
	const storeName = (id: string) =>
		(stores.value.state === 'ok' ? stores.value.data.items.find((s) => s.id === id)?.name : undefined) ??
		id.slice(0, 8);
	const toggleSort = (key: string) => {
		sort = nextSort(sort, key);
		refilter();
	};
	const rows = $derived(jobs.value.state === 'ok' ? jobs.value.data.items : []);
	// The field stays responsive while typing; the debounced text is what the server searches.
	$effect(() => pushSearch(filter));
	const active = (j: IngestJob) => ['queued', 'running', 'cancelling'].includes(j.status);
	const polling = $derived(jobs.value.state === 'ok' && jobs.value.data.items.some(active));
	// Each finished refresh schedules the next one while work is in flight; unmount or a quiet list stops it.
	$effect(() => {
		void jobs.value;
		if (!polling) return;
		const t = setTimeout(() => jobs.refresh(), POLL_MS);
		return () => clearTimeout(t);
	});
	// Keep the open drawer on the latest copy of its job after a refresh.
	$effect(() => {
		if (jobs.value.state !== 'ok') return;
		const items = jobs.value.data.items;
		untrack(() => {
			const fresh = cur && items.find((j) => j.id === cur!.id);
			if (fresh && fresh !== cur) cur = fresh;
		});
	});
	// A crawl or sitemap job's page-job summary: in the list when strata_ingest includes it, else read from the job.
	let detail = $state<IngestJob | null>(null);
	// derived, so a fresh copy of the same job (a list refresh, a delete poll) does not read it again
	const detailId = $derived(open ? cur?.id : undefined);
	const listedChildren = $derived(!!cur?.children);
	$effect(() => {
		const id = detailId;
		detail = null;
		if (!id || listedChildren) return;
		let gone = false;
		Promise.resolve()
			.then(() => api().ingestJob(id))
			.then((j) => {
				if (!gone) detail = j;
			})
			.catch(() => {});
		return () => {
			gone = true;
		};
	});
	const pages = $derived<ChildrenSummary | undefined>(cur?.children ?? detail?.children);
	const when = (t: string | null) => (t ? new Date(t).toLocaleString('en-GB') : '—');
	const ended = (j: IngestJob) => ['completed', 'failed', 'rejected', 'cancelled'].includes(j.status);
	/** A crawl or sitemap parent's page jobs that have not ended. */
	const livePages = (c: ChildrenSummary | undefined) =>
		(['queued', 'running', 'cancelling'] as const).reduce((n, st) => n + (c?.by_status[st] ?? 0), 0);
	// strata_ingest PR #11: queued/running cancel; an ended parent still cancels its live page jobs.
	const cancellable = $derived(
		!!cur &&
			(cur.status === 'queued' ||
				cur.status === 'running' ||
				(ended(cur) && cur.status !== 'cancelled' && livePages(pages) > 0)),
	);
	/** A crawl/sitemap page job: strata_ingest deletes it only with its parent (409 `child_of_parent_job`). */
	const parentId = $derived(cur ? parentJobOf(cur) : null);
	// a `deleting` job is one whose DELETE did not finish: DELETE again resumes it (unless it is finishing now)
	const deletable = $derived(
		!!cur &&
			!parentId &&
			bgDeleting !== cur.id &&
			(ended(cur) || cur.status === 'deleting') &&
			livePages(pages) === 0,
	);
	const cancelWhy = $derived(
		!cur
			? ''
			: cur.status === 'cancelling'
				? t('knowledge.jobs.cancel_why_cancelling')
				: cur.status === 'deleting'
					? t('knowledge.jobs.cancel_why_deleting')
					: cancellable
						? ''
						: t('knowledge.jobs.cancel_why_ended'),
	);
	const deleteWhy = $derived(
		!cur || deletable
			? ''
			: bgDeleting === cur.id
				? t('knowledge.jobs.delete_why_background')
				: ended(cur)
					? t('knowledge.jobs.delete_why_pages')
					: t('knowledge.jobs.delete_why_ended'),
	);
	// strata_ingest's error is `{class, code, message, provider}`: show `code: message`.
	const errText = (e: unknown) => {
		if (e == null) return '';
		if (typeof e !== 'object' || !('message' in e)) return JSON.stringify(e);
		const { code, message } = e as { code?: unknown; message: unknown };
		return typeof code === 'string' ? `${code}: ${String(message)}` : String(message);
	};

	const fresh = {
		get refreshing() {
			return jobs.refreshing;
		},
		get updatedAt() {
			return jobs.updatedAt;
		},
		refresh: async () => {
			if (stores.value.state !== 'ok') void stores.refresh();
			await jobs.refresh();
		},
	};

	async function act(kind: 'retry' | 'cancel') {
		if (!cur) return;
		confirmCancel = false;
		const id = cur.id;
		const box: { v: IngestJob | null } = { v: null };
		const ok = await guard(
			async () => {
				box.v = kind === 'retry' ? await api().retryJob(id) : await api().cancelJob(id);
			},
			() =>
				kind === 'retry'
					? t('knowledge.jobs.job_queued')
					: box.v?.status === 'cancelling'
						? t('knowledge.jobs.cancelling_toast')
						: t('knowledge.jobs.job_cancelled'),
		);
		if (ok && box.v) {
			cur = box.v;
			jobs.refresh();
		}
	}
	async function remove() {
		if (!cur) return;
		refusal = null;
		refusedParent = null;
		const id = cur.id;
		let kept = 0;
		let later = false;
		const out = await guardOutcome(
			async () => {
				const r = await api().deleteJob(id);
				if (deleteContinues(r)) later = true;
				else kept = r.document_ids.length;
			},
			() =>
				later
					? t('knowledge.jobs.deleting_toast')
					: kept === 1
						? t('knowledge.jobs.deleted_docs_one', { count: kept })
						: kept
							? t('knowledge.jobs.deleted_docs_many', { count: kept })
							: t('knowledge.jobs.job_deleted'),
			t('knowledge.jobs.delete_not_finished'),
		);
		refusal = out.kind === 'ok' ? null : deleteRefusal(out.error);
		refusedParent = out.kind === 'ok' ? null : refusalParent(out.error);
		// a 409 keeps the confirm open, saying why; anything else closes it (the toast says what happened)
		if (!refusal) confirmDelete = false;
		if (out.kind === 'ok' && later) {
			if (cur?.id === id) cur = { ...cur, status: 'deleting' };
			followDelete(id);
		} else if (out.kind === 'ok') {
			open = false;
			cur = null;
		}
		// a failed delete leaves the job `deleting`: the refreshed list shows it and offers Retry delete
		jobs.refresh();
	}

	// ---- a delete strata_ingest finishes in the background (202): read the job until it is gone (404) ----
	let alive = true;
	let delTimer: ReturnType<typeof setTimeout> | undefined;
	let delFailures = 0;
	onDestroy(() => {
		alive = false;
		clearTimeout(delTimer);
	});
	function followDelete(id: string) {
		clearTimeout(delTimer);
		bgDeleting = id;
		delFailures = 0;
		delTimer = setTimeout(() => pollDelete(id), DELETE_POLL_MS);
	}
	async function pollDelete(id: string) {
		if (!alive || bgDeleting !== id) return;
		try {
			const j = await api().ingestJob(id);
			if (!alive || bgDeleting !== id) return;
			delFailures = 0;
			if (cur?.id === id) cur = j;
			if (j.status === 'deleting') {
				delTimer = setTimeout(() => pollDelete(id), DELETE_POLL_MS);
				return;
			}
			bgDeleting = null;
			toast(t('knowledge.jobs.delete_stopped', { status: j.status }), 'err');
		} catch (e) {
			if (!alive || bgDeleting !== id) return;
			delFailures += 1;
			const step = afterPollError(e, delFailures, DELETE_POLL_MS);
			if (step.kind === 'retry') {
				delTimer = setTimeout(() => pollDelete(id), step.delay);
				return;
			}
			bgDeleting = null;
			if (step.kind === 'gone') {
				toast(t('knowledge.jobs.job_deleted'));
				if (cur?.id === id) {
					open = false;
					cur = null;
				}
			} else
				toast(
					step.kind === 'auth' ? step.message : t('knowledge.jobs.delete_lost', { message: step.message }),
					'err',
				);
		}
		jobs.refresh();
	}

	/** Opens a page job's parent crawl with its delete confirm (a page job is deleted only with it). */
	async function openParent(id: string) {
		try {
			const p = await api().ingestJob(id);
			cur = p;
			open = true;
			confirmCancel = false;
			refusal = null;
			refusedParent = null;
			confirmDelete = true;
		} catch (e) {
			toast(t('knowledge.jobs.open_parent_error', { message: (e as Error).message }), 'err');
		}
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('knowledge.jobs.title')}</h1>
		<p>{t('knowledge.jobs.intro')}</p>
	</div>
	<div class="actions">
		<Freshness resource={fresh} />
		<a class="btn" href={jobPath(app.job, '/knowledge')}>{t('knowledge.sources.title')}</a>
	</div>
</header>

{#if stores.value.state === 'unavailable'}
	<Unavailable
		reason={t('knowledge.sources.unavailable', { reason: stores.value.reason })}
		retry={() => stores.refresh()}
	/>
{/if}

<div class="row">
	<label class="field">
		<span class="label">{t('common.status')}</span>
		<select class="input" value={status} onchange={(e) => ((status = e.currentTarget.value), refilter())}>
			<option value="">{t('common.all')}</option>
			{#each STATUSES as s}<option value={s}>{s}</option>{/each}
		</select>
	</label>
	<label class="field">
		<span class="label">{t('common.store')}</span>
		<select class="input" value={store} onchange={(e) => ((store = e.currentTarget.value), refilter())}>
			<option value="">{t('common.all')}</option>
			{#if stores.value.state === 'ok'}
				{#each stores.value.data.items.filter((s) => s.kind === 'leaf') as s}<option value={s.id}>
						{s.name}
					</option>{/each}
			{/if}
		</select>
	</label>
</div>

{#if jobs.value.state === 'loading'}
	<p class="muted">{t('common.loading')}</p>
{:else if jobs.value.state === 'unavailable'}
	<Unavailable reason={jobs.value.reason} retry={() => jobs.refresh()} />
{:else if jobs.value.state === 'empty'}
	<div class="empty">{t('knowledge.jobs.empty')}</div>
	{#if before}<Pagination escape next={null} count={0} busy={jobs.refreshing} />{/if}
{:else}
	{#if jobs.value.data.next && !before}
		<p class="muted" role="status">{t('knowledge.jobs.newest', { count: LIMIT })}</p>
	{/if}
	{#if polling}
		<p class="muted" role="status">
			{t('knowledge.jobs.polling', { seconds: POLL_MS / 1000 })}
		</p>
	{/if}
	<FilterInput
		bind:value={filter}
		label={t('knowledge.jobs.search_label')}
		placeholder={t('knowledge.jobs.search_placeholder')}
	/>
	{#if (search || filter) && rows.length === 0}
		<div class="empty">
			{t('knowledge.jobs.no_match', { search: filter })}
			<button class="btn" onclick={() => (filter = '')}>{t('knowledge.clear_search')}</button>
		</div>
	{:else}
		<Card cls="flush">
			<div class="tbl-wrap">
				<table class="tbl clickable stack-phone">
					<thead>
						<tr>
							<SortTh key="created" label={t('knowledge.jobs.col_created')} {sort} onSort={toggleSort} />
							<!-- No store arrow: strata_ingest holds only the store id, so a server order
							     would contradict the store name this page shows. -->
							<th>{t('common.store')}</th>
							<SortTh key="source" label={t('knowledge.jobs.col_source')} {sort} onSort={toggleSort} />
							<SortTh key="status" label={t('common.status')} {sort} onSort={toggleSort} />
							<SortTh key="steps" label={t('knowledge.jobs.col_steps')} cls="r" {sort} onSort={toggleSort} />
							<SortTh key="cost" label={t('knowledge.jobs.col_cost')} cls="r" {sort} onSort={toggleSort} />
						</tr>
					</thead>
					<tbody>
						{#each rows as j}
							<tr>
								<td data-label={t('knowledge.jobs.col_created')}>
									<button
										type="button"
										class="table-action"
										onclick={() => (
											(cur = j),
											(confirmCancel = false),
											(confirmDelete = false),
											(refusal = null),
											(refusedParent = null),
											(open = true)
										)}
									>
										{when(j.created_at)}
									</button>
								</td>
								<td class="mono" data-label={t('common.store')}>{storeName(j.store_id)}</td>
								<td class="mono" data-label={t('knowledge.jobs.col_source')} dir="auto">
									{jobSourceLabel(j)}
								</td>
								<td data-label={t('common.status')}><Status word={j.status} /></td>
								<td class="r" data-label={t('knowledge.jobs.col_steps')}>{j.steps.length}</td>
								<td class="r" data-label={t('knowledge.jobs.col_cost')}>{euros(jobCost(j))}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</Card>
	{/if}
	<Pagination next={jobs.value.data.next} count={jobs.value.data.items.length} busy={jobs.refreshing} />
{/if}

<Drawer bind:open title={cur ? jobSourceLabel(cur) : ''} wide>
	{#if cur}
		<p class="muted">
			<Status word={cur.status} />{t('knowledge.jobs.drawer_summary', {
				count: cur.document_ids.length,
				cost: euros(jobCost(cur)),
			})}
		</p>
		{#if pages}<p class="cell-sub">
				{t('knowledge.jobs.page_jobs', { summary: childrenSummary(pages) })}
			</p>{/if}
		{#if cur.error}<p class="cell-sub" dir="auto">{errText(cur.error)}</p>{/if}
		{#if parentId}
			<p class="cell-sub" data-testid="page-job" dir="auto">
				{t('knowledge.jobs.page_job_lead')}<span class="mono">{parentId.slice(0, 8)}</span>{t(
					'knowledge.jobs.page_job_tail',
				)}
			</p>
		{/if}
		{#if cur.status === 'deleting' && bgDeleting === cur.id}
			<div class="callout gap" role="status">
				<strong>{t('knowledge.jobs.deleting_title')}</strong>
				<span>
					{t('knowledge.jobs.deleting_body')}
				</span>
			</div>
		{:else if cur.status === 'deleting'}
			<div class="callout gap" role="status">
				<strong>{t('knowledge.jobs.partly_title')}</strong>
				<span>
					{t('knowledge.jobs.partly_body')}
				</span>
			</div>
		{/if}
		<div class="tbl-wrap">
			<table class="tbl dense stack-phone">
				<thead>
					<tr>
						<th>{t('knowledge.jobs.col_step')}</th><th>{t('knowledge.jobs.col_provider')}</th><th>
							{t('common.model')}
						</th><th>{t('common.status')}</th><th class="r">{t('knowledge.jobs.col_attempt')}</th><th
							class="r"
						>
							{t('knowledge.jobs.col_cost')}
						</th>
					</tr>
				</thead>
				<tbody>
					{#each cur.steps as st}
						<tr>
							<td data-label={t('knowledge.jobs.col_step')}>
								{st.kind}<span class="cell-sub mono">{st.key}</span>
							</td>
							<td data-label={t('knowledge.jobs.col_provider')}>{st.provider ?? '—'}</td>
							<td class="mono" data-label={t('common.model')}>{st.model ?? '—'}</td>
							<td data-label={t('common.status')}>
								<Status word={st.status} />{#if st.error}<span class="cell-sub" dir="auto">
										{errText(st.error)}
									</span>{/if}
							</td>
							<td class="r" data-label={t('knowledge.jobs.col_attempt')}>{st.attempt}</td>
							<td class="r" data-label={t('knowledge.jobs.col_cost')}>{euros(st.cost_micros)}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
		{#if confirmCancel}
			<div class="callout err" role="alertdialog" aria-label={t('knowledge.jobs.cancel_aria')}>
				<strong>{t('knowledge.jobs.cancel_title')}</strong>
				<span>
					{t('knowledge.jobs.cancel_body')}
				</span>
				<span>
					<button class="btn sm" type="button" onclick={() => act('cancel')}>
						{t('knowledge.jobs.confirm_cancel')}
					</button>
					<button class="btn sm" type="button" onclick={() => (confirmCancel = false)}>
						{t('knowledge.jobs.keep_running')}
					</button>
				</span>
			</div>
		{/if}
		{#if confirmDelete}
			<div class="callout err" role="alertdialog" aria-label={t('knowledge.jobs.delete_aria')}>
				<strong>{t('knowledge.jobs.delete_title')}</strong>
				<span>
					{t('knowledge.jobs.delete_body_lead')}{cur.child_job_ids?.length
						? t('knowledge.jobs.delete_body_page_jobs', { count: cur.child_job_ids.length })
						: ''}{cur.document_ids.length === 1
						? t('knowledge.jobs.delete_body_docs_one', { count: cur.document_ids.length })
						: t('knowledge.jobs.delete_body_docs_many', { count: cur.document_ids.length })}
				</span>
				{#if refusal}<span role="alert" data-testid="delete-refusal" dir="auto">
						{t('knowledge.jobs.not_deleted', { reason: refusal })}
					</span>{/if}
				{#if refusedParent}<span>
						<button class="btn sm" type="button" onclick={() => refusedParent && openParent(refusedParent)}>
							{t('knowledge.jobs.open_parent')}
						</button>
					</span>{/if}
				<span>
					<button class="btn sm" type="button" onclick={remove}>{t('knowledge.jobs.delete_job')}</button>
					<button class="btn sm" type="button" onclick={() => (confirmDelete = false)}>
						{t('common.keep_it')}
					</button>
				</span>
			</div>
		{/if}
		<div class="actions">
			<button
				class="btn"
				type="button"
				disabled={!canWrite || cur.status !== 'failed'}
				title={why || (cur.status !== 'failed' ? t('knowledge.jobs.retry_only_failed') : '')}
				onclick={() => act('retry')}
			>
				{t('common.retry')}
			</button>
			<button
				class="btn"
				type="button"
				disabled={!canWrite || !cancellable}
				title={why || cancelWhy}
				onclick={() => ((confirmCancel = true), (confirmDelete = false))}
			>
				{t('knowledge.jobs.cancel_aria')}
			</button>
			{#if parentId}
				<button
					class="btn"
					type="button"
					disabled={!canWrite}
					title={why || t('knowledge.jobs.page_job_delete_title')}
					onclick={() => parentId && openParent(parentId)}
				>
					{t('knowledge.jobs.delete_parent')}
				</button>
			{:else}
				<button
					class="btn"
					type="button"
					disabled={!canWrite || !deletable}
					title={why || deleteWhy}
					onclick={() => (
						(confirmDelete = true),
						(confirmCancel = false),
						(refusal = null),
						(refusedParent = null)
					)}
				>
					{cur.status === 'deleting' && bgDeleting !== cur.id
						? t('knowledge.jobs.retry_delete')
						: t('knowledge.jobs.delete_job')}
				</button>
			{/if}
		</div>
	{/if}
</Drawer>
