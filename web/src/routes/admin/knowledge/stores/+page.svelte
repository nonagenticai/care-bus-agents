<script lang="ts">
	import { jobPath } from '$lib/scope';
	import { api, app, guard } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { Latest, Resource } from '$lib/load.svelte';
	import { toast } from '$lib/ui/toaster.svelte';
	import { citation, fmt } from '$lib/format';
	import { storeTree } from '$lib/sources';
	import { t, tp } from '$lib/i18n/locale.svelte';
	import type { Paged, QueryResult, StoreDocument, StoreInput, StoreNode } from '$lib/api/types';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Card from '$lib/ui/Card.svelte';
	import KeyValues from '$lib/ui/KeyValues.svelte';
	import Meter from '$lib/ui/Meter.svelte';
	import Seg from '$lib/ui/Seg.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';

	const stores = new Resource<Paged<StoreNode>>(() => api().stores());
	stores.refresh();
	const canWrite = $derived(session.can('tenant_admin'));
	const why = $derived(canWrite ? '' : t('knowledge.needs_admin'));
	let sel = $state<StoreNode | null>(null);
	let recursive = $state(false);
	let docs = $state<{
		s: 'idle' | 'loading' | 'ok' | 'err';
		items: StoreDocument[];
		next: string | null;
		err: string;
	}>({ s: 'idle', items: [], next: null, err: '' });
	let loadingMore = $state(false);
	let confirmStore = $state(false);
	let confirmDoc = $state<StoreDocument | null>(null);
	let form = $state<StoreInput>({ parent_id: null, kind: 'leaf', name: '', description: '' });
	let q = $state(t('knowledge.stores.example_query'));
	let mode = $state('hybrid');
	let topK = $state(8);
	// strata_rag query defaults: how many router branches to follow, and the lowest relevance score to keep.
	let beam = $state(3);
	let minScore = $state(0.35);
	let usedMinScore = $state(0.35);
	let result = $state<QueryResult | null>(null);
	let queryErr = $state('');
	let running = $state(false);
	const routers = $derived(
		stores.value.state === 'ok' ? stores.value.data.items.filter((s) => s.kind === 'router') : [],
	);
	const score = (v: number | null) => (v == null ? '—' : v.toFixed(2));
	const byId = $derived(
		new Map(stores.value.state === 'ok' ? stores.value.data.items.map((s) => [s.id, s] as const) : []),
	);
	const storeName = (id: string) => byId.get(id)?.name ?? id.slice(0, 8);
	const storePath = (n: StoreNode) => {
		const out = [n.name];
		let p = n.parent_id ? byId.get(n.parent_id) : undefined;
		while (p && out.length < 32) {
			out.unshift(p.name);
			p = p.parent_id ? byId.get(p.parent_id) : undefined;
		}
		return out.join(' / ');
	};
	const docName = (d: StoreDocument) => d.title ?? d.source ?? t('knowledge.stores.untitled');
	const clamp = (v: unknown, lo: number, hi: number, dflt: number) => {
		const n = Number(v);
		return Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : dflt;
	};

	const latestDocs = new Latest();
	async function pick(n: StoreNode) {
		const ticket = latestDocs.next();
		sel = n;
		recursive = false;
		confirmStore = false;
		confirmDoc = null;
		docs = { s: 'loading', items: [], next: null, err: '' };
		try {
			const page = await api().storeDocuments(n.id);
			if (!latestDocs.stale(ticket)) docs = { s: 'ok', items: page.items, next: page.next, err: '' };
		} catch (e) {
			if (!latestDocs.stale(ticket)) docs = { s: 'err', items: [], next: null, err: (e as Error).message };
		}
	}
	async function more() {
		if (!sel || !docs.next || loadingMore) return;
		const ticket = latestDocs.next();
		const before = docs.next;
		const prev = docs.items;
		loadingMore = true;
		try {
			const page = await api().storeDocuments(sel.id, before);
			if (!latestDocs.stale(ticket))
				docs = { s: 'ok', items: [...prev, ...page.items], next: page.next, err: '' };
		} catch (e) {
			if (!latestDocs.stale(ticket))
				toast(t('knowledge.stores.load_more_error', { message: (e as Error).message }));
		}
		loadingMore = false;
	}
	async function create() {
		const ok = await guard(
			() => api().createStore({ ...form, name: form.name.trim() }),
			t('knowledge.stores.created', { name: form.name }),
		);
		if (ok) {
			form = { parent_id: form.parent_id, kind: 'leaf', name: '', description: '' };
			stores.refresh();
		}
	}
	async function removeStore() {
		if (!sel) return;
		confirmStore = false;
		const ok = await guard(
			() => api().deleteStore(sel!.id, recursive),
			t('knowledge.stores.deleted', { name: sel.name }),
			t('knowledge.not_deleted'),
		);
		if (ok) {
			sel = null;
			docs = { s: 'idle', items: [], next: null, err: '' };
			stores.refresh();
		}
	}
	async function removeDoc(d: StoreDocument) {
		confirmDoc = null;
		const ok = await guard(
			() => api().deleteDocument(d.id),
			t('knowledge.stores.doc_deleted'),
			t('knowledge.not_deleted'),
		);
		if (ok && sel) pick(sel);
	}
	async function run() {
		running = true;
		queryErr = '';
		result = null;
		usedMinScore = clamp(minScore, 0, 1, 0.35);
		try {
			result = await api().query({
				query: q,
				route_mode: mode as 'embed' | 'laya' | 'hybrid',
				top_k: Math.round(clamp(topK, 1, 50, 8)),
				beam: Math.round(clamp(beam, 1, 8, 3)),
				min_score: usedMinScore,
			});
		} catch (e) {
			queryErr = (e as Error).message;
		}
		running = false;
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('knowledge.stores.title')}</h1>
		<p>{t('knowledge.stores.intro')}</p>
	</div>
	<div class="actions">
		<Freshness resource={stores} />
		<a class="btn" href={jobPath(app.job, '/knowledge')}>{t('knowledge.sources.title')}</a>
	</div>
</header>

<div class="grid g2">
	<Card title={t('knowledge.stores.label')}>
		{#if stores.value.state === 'unavailable'}
			<Unavailable reason={stores.value.reason} retry={() => stores.refresh()} />
		{:else if stores.value.state === 'ok'}
			{#each storeTree(stores.value.data.items) as { node, depth }}
				<button
					type="button"
					class="kn-node"
					class:on={sel?.id === node.id}
					style="--d:{depth}"
					onclick={() => pick(node)}
				>
					<span class="chip">{node.kind}</span>
					<span dir="auto">{node.name}</span>
					<span class="muted mono">
						{tp('knowledge.stores.size_chunks', node.chunk_count, {
							chunks: fmt.k(node.chunk_count),
						})} · {tp('knowledge.stores.size_tokens', node.token_count, {
							tokens: fmt.k(node.token_count),
						})}
					</span>
				</button>
			{/each}
		{:else if stores.value.state === 'empty'}
			<div class="empty">{t('knowledge.stores.tree_empty')}</div>
		{:else}
			<p class="muted">{t('common.loading')}</p>
		{/if}
		<form
			class="form-grid new-store"
			onsubmit={(e) => {
				e.preventDefault();
				create();
			}}
		>
			<label class="field">
				<span class="label">{t('knowledge.stores.new_name')}</span><input
					class="input"
					bind:value={form.name}
				/>
			</label>
			<label class="field">
				<span class="label">{t('knowledge.stores.kind')}</span>
				<select class="input" bind:value={form.kind}>
					<option value="leaf">{t('knowledge.stores.kind_leaf')}</option>
					<option value="router">{t('knowledge.stores.kind_router')}</option>
				</select>
			</label>
			<label class="field">
				<span class="label">{t('knowledge.stores.parent')}</span>
				<select class="input" bind:value={form.parent_id}>
					<option value={null}>{t('knowledge.stores.parent_none')}</option>
					{#each routers as r}<option value={r.id}>{r.name}</option>{/each}
				</select>
			</label>
			<label class="field">
				<span class="label">{t('knowledge.description')}</span><input
					class="input"
					bind:value={form.description}
				/>
			</label>
			<button class="btn" type="submit" disabled={!canWrite || !form.name.trim()} title={why}>
				{t('knowledge.stores.create')}
			</button>
		</form>
	</Card>
	<Card title={sel ? t('knowledge.stores.documents_in', { store: sel.name }) : t('knowledge.documents')}>
		{#if sel}
			<p class="muted" dir="auto">
				{sel.kind === 'router' ? t('knowledge.stores.router_store') : t('knowledge.stores.leaf_store')} · {storePath(
					sel,
				)}{sel.description ? ` · ${sel.description}` : ''}
			</p>
			<KeyValues
				pairs={[
					[t('knowledge.stores.tokens'), fmt.n(sel.token_count)],
					[t('knowledge.stores.chunks'), fmt.n(sel.chunk_count)],
				]}
			/>
			<div class="row">
				{#if sel.kind === 'router'}
					<label class="check">
						<input type="checkbox" bind:checked={recursive} />
						{t('knowledge.stores.with_below')}
					</label>
				{/if}
				<button
					class="btn sm"
					type="button"
					disabled={!canWrite}
					title={why}
					onclick={() => (confirmStore = true)}
				>
					{t('knowledge.stores.delete')}
				</button>
			</div>
			{#if confirmStore}
				<div class="callout err" role="alertdialog" aria-label={t('knowledge.stores.delete_aria')}>
					<strong dir="auto">{t('knowledge.stores.delete_confirm', { name: sel.name })}</strong>
					<span>
						{sel.kind === 'router' && recursive
							? t('knowledge.stores.delete_recursive')
							: t('knowledge.stores.delete_plain')}
					</span>
					<span>
						<button class="btn sm" type="button" onclick={removeStore}>{t('knowledge.stores.delete')}</button>
						<button class="btn sm" type="button" onclick={() => (confirmStore = false)}>
							{t('common.keep_it')}
						</button>
					</span>
				</div>
			{/if}
		{/if}
		{#if confirmDoc}
			<div class="callout err" role="alertdialog" aria-label={t('knowledge.stores.delete_doc_aria')}>
				<strong dir="auto">{t('knowledge.stores.delete_doc_confirm', { name: docName(confirmDoc) })}</strong>
				<span>{t('knowledge.stores.delete_doc_body')}</span>
				<span>
					<button class="btn sm" type="button" onclick={() => removeDoc(confirmDoc!)}>
						{t('knowledge.stores.delete_doc_button')}
					</button>
					<button class="btn sm" type="button" onclick={() => (confirmDoc = null)}>
						{t('common.keep_it')}
					</button>
				</span>
			</div>
		{/if}
		{#if docs.s === 'idle'}
			<div class="empty">{t('knowledge.stores.pick')}</div>
		{:else if docs.s === 'loading'}
			<p class="muted">{t('common.loading')}</p>
		{:else if docs.s === 'err'}
			<Unavailable reason={docs.err} retry={() => sel && pick(sel)} />
		{:else if docs.items.length === 0}
			<div class="empty">
				{sel?.kind === 'router' ? t('knowledge.stores.router_empty') : t('knowledge.stores.empty')}
			</div>
		{:else}
			<ul class="list-plain">
				{#each docs.items as d}
					<li>
						<span dir="auto">
							{docName(d)}{#if d.title && d.source}<span class="cell-sub mono">{d.source}</span>{/if}
						</span>
						<span class="muted mono">
							{tp('knowledge.stores.size_tokens', d.token_count, {
								tokens: fmt.n(d.token_count),
							})} · {tp('knowledge.stores.size_chunks', d.chunk_count, {
								chunks: fmt.n(d.chunk_count),
							})}
						</span>
						<button
							class="btn sm"
							type="button"
							disabled={!canWrite}
							title={why}
							onclick={() => (confirmDoc = d)}
						>
							{t('common.delete')}
						</button>
					</li>
				{/each}
			</ul>
			{#if docs.next}
				<button class="btn sm" type="button" disabled={loadingMore} onclick={more}>
					{loadingMore ? t('common.loading') : t('knowledge.load_more')}
				</button>
			{/if}
		{/if}
	</Card>
</div>

<Card title={t('knowledge.stores.search_title')} sub={t('knowledge.stores.search_sub')}>
	<form
		class="row"
		onsubmit={(e) => {
			e.preventDefault();
			run();
		}}
	>
		<input class="input" style="flex:1" bind:value={q} aria-label={t('knowledge.stores.query_aria')} />
		<Seg
			items={[
				['embed', t('knowledge.stores.mode_embed')],
				['laya', t('knowledge.stores.mode_laya')],
				['hybrid', t('knowledge.stores.mode_hybrid')],
			]}
			bind:active={mode}
		/>
		<label class="field">
			<span class="label">{t('knowledge.stores.top_k')}</span>
			<input class="input" type="number" min="1" max="50" bind:value={topK} />
		</label>
		<label class="field" title={t('knowledge.stores.beam_title')}>
			<span class="label">{t('knowledge.beam')}</span>
			<input class="input" type="number" min="1" max="8" bind:value={beam} />
		</label>
		<label class="field" title={t('knowledge.stores.min_score_title')}>
			<span class="label">{t('knowledge.min_score')}</span>
			<input class="input" type="number" min="0" max="1" step="0.05" bind:value={minScore} />
		</label>
		<button class="btn primary" type="submit" disabled={running}>
			{running ? t('knowledge.stores.searching') : t('common.search')}
		</button>
	</form>
	{#if queryErr}
		<Unavailable reason={queryErr} />
	{/if}
	{#if result}
		<p class="muted">
			{t('knowledge.stores.result_summary', {
				mode: result.routing.mode_used,
				leaves: result.routing.leaves.map(storeName).join(', ') || t('knowledge.stores.no_stores'),
				laya: result.routing.laya_consulted
					? t('knowledge.stores.laya_consulted')
					: t('knowledge.stores.laya_not_consulted'),
				fallback: result.routing.laya_fallback
					? t('knowledge.stores.laya_fallback', { name: result.routing.laya_fallback })
					: '',
				total: fmt.ms(result.timings_ms.total),
				embed: fmt.ms(result.timings_ms.embed),
				route: fmt.ms(result.timings_ms.route),
				search: fmt.ms(result.timings_ms.search),
				rerank: fmt.ms(result.timings_ms.rerank),
			})}
		</p>
		{#if result.results.length === 0}
			<div class="empty">
				{t('knowledge.stores.no_match', { score: usedMinScore })}
			</div>
		{/if}
		<ol class="list-plain">
			{#each result.results as r}
				<li>
					<span>
						<span class="mono">{r.store_path.join(' / ')}</span>
						<span class="cite" data-testid="hit-citation">{citation(r)}</span>
						<span class="cell-sub" dir="auto">{r.text}</span>
					</span>
					<span class="kn-scores mono muted">
						<span>
							{t('knowledge.stores.score_dense')}
							{score(r.scores.dense)}
							<Meter value={r.scores.dense ?? 0} />
						</span>
						<span>
							{t('knowledge.stores.score_lexical')}
							{score(r.scores.lexical)}
							<Meter value={r.scores.lexical ?? 0} cls="s-work" />
						</span>
						<span>
							{t('knowledge.stores.score_rerank')}
							{score(r.scores.rerank)}
							<Meter value={r.scores.rerank ?? 0} cls="s-ok" />
						</span>
					</span>
				</li>
			{/each}
		</ol>
	{/if}
</Card>

<style>
	.cite {
		display: block;
		font-weight: 500;
	}
	.kn-node {
		all: unset;
		box-sizing: border-box;
		cursor: pointer;
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		gap: 8px;
		align-items: center;
		width: 100%;
		padding: 6px 8px 6px calc(8px + var(--d) * 18px);
		border-radius: 6px;
	}
	.kn-node:hover,
	.kn-node.on {
		background: var(--sunk);
	}
	.kn-node:focus-visible {
		outline: 2px solid var(--accent);
	}
	.new-store {
		margin-top: 12px;
	}
	.kn-scores {
		display: grid;
		gap: 2px;
		min-width: 150px;
	}
	.check {
		display: flex;
		gap: 6px;
		align-items: center;
	}
</style>
