<script lang="ts">
	import { onDestroy } from 'svelte';
	import { api, guard } from '$lib/app.svelte';
	import { ApiError } from '$lib/api/client';
	import { session } from '$lib/auth/session.svelte';
	import { Latest, Resource } from '$lib/load.svelte';
	import { toast } from '$lib/ui/toaster.svelte';
	import { storeTree } from '$lib/sources';
	import { afterPollError } from '$lib/poll';
	import { t } from '$lib/i18n/locale.svelte';
	import {
		EVAL_MAX_QUESTIONS,
		EVAL_MODES,
		EVAL_POLL_MS,
		MODE_LABEL,
		compare,
		delta,
		emptyForm,
		expectations,
		formOf,
		formProblem,
		grid,
		inputOf,
		pct,
		progressLabel,
		rankLabel,
		runChip,
		withRun,
		type QuestionForm,
	} from '$lib/eval';
	import type {
		EvalMode,
		EvalProgress,
		EvalQuestion,
		EvalRun,
		EvalRunSummary,
		Paged,
		StoreNode,
	} from '$lib/api/types';
	import Card from '$lib/ui/Card.svelte';
	import Chip from '$lib/ui/Chip.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';

	const questions = new Resource<Paged<EvalQuestion>>(() => api().evalQuestions());
	const stores = new Resource<Paged<StoreNode>>(() => api().stores());
	questions.refresh();
	stores.refresh();
	const canWrite = $derived(session.can('tenant_admin'));
	const why = $derived(canWrite ? '' : t('knowledge.needs_admin'));
	const qItems = $derived(questions.value.state === 'ok' ? questions.value.data.items : []);

	// ---- questions: add / edit / delete / import ----
	let form = $state<QuestionForm>(emptyForm());
	let editing = $state<EvalQuestion | null>(null);
	let formOpen = $state(false);
	let saving = $state(false);
	let formErr = $state('');
	let confirmDel = $state<EvalQuestion | null>(null);
	const problem = $derived(formProblem(form));

	function openNew() {
		editing = null;
		form = emptyForm();
		formErr = '';
		formOpen = true;
	}
	function openEdit(q: EvalQuestion) {
		editing = q;
		form = formOf(q);
		formErr = '';
		formOpen = true;
	}
	async function save() {
		if (problem) return;
		saving = true;
		formErr = '';
		try {
			const input = inputOf(form);
			if (editing) await api().updateEvalQuestion(editing.id, input);
			else await api().createEvalQuestion(input);
			toast(editing ? t('knowledge.eval.question_saved') : t('knowledge.eval.question_added'));
			formOpen = false;
			editing = null;
			form = emptyForm();
			questions.refresh();
		} catch (e) {
			// question_exists / invalid_input / too_many_questions: strata_rag's message says which
			formErr = (e as Error).message;
		}
		saving = false;
	}
	async function remove(q: EvalQuestion) {
		confirmDel = null;
		const ok = await guard(
			() => api().deleteEvalQuestion(q.id),
			t('knowledge.eval.question_deleted'),
			t('knowledge.not_deleted'),
		);
		if (ok) questions.refresh();
	}

	let file = $state<File | null>(null);
	let importing = $state(false);
	let importErr = $state('');
	async function importCsv() {
		if (!file) return;
		importing = true;
		importErr = '';
		try {
			const r = await api().importEvalQuestions(file);
			toast(
				r.added === 1
					? t('knowledge.eval.imported_one', { added: r.added, total: r.total })
					: t('knowledge.eval.imported_many', { added: r.added, total: r.total }),
			);
			file = null;
			questions.refresh();
		} catch (e) {
			importErr = (e as Error).message;
		}
		importing = false;
	}

	// ---- run ----
	let rootId = $state('');
	let modes = $state<Record<EvalMode, boolean>>({ embed: true, laya: false, hybrid: true, flat: false });
	// bind:value on a number input gives a number, or null when cleared
	let beam = $state<number | null>(null);
	let minScore = $state<number | null>(null);
	let starting = $state(false);
	let runErr = $state<{ code: string; message: string } | null>(null);
	const picked = $derived(EVAL_MODES.filter((m) => modes[m]));
	const storeItems = $derived(stores.value.state === 'ok' ? storeTree(stores.value.data.items) : []);
	const storeName = (id: string | null) => {
		if (!id) return t('knowledge.eval.whole_tree');
		const s = stores.value.state === 'ok' ? stores.value.data.items.find((x) => x.id === id) : undefined;
		return s?.name ?? id.slice(0, 8);
	};
	async function run() {
		starting = true;
		runErr = null;
		const num = (v: number | null) => (v == null || !Number.isFinite(Number(v)) ? undefined : Number(v));
		try {
			const r = await api().runEval({
				...(rootId ? { root_id: rootId } : {}),
				modes: picked,
				beam: num(beam),
				min_score: num(minScore),
			});
			// 202: strata_rag scores it in the background; follow it here (and from the runs list after a reload)
			runPages = [r, ...runPages.filter((x) => x.id !== r.id)];
			watch(r.id, r.progress ?? null);
			open(r);
			runs.refresh();
		} catch (e) {
			runErr = {
				code: e instanceof ApiError ? e.code : 'error',
				message: (e as Error).message,
			};
		}
		starting = false;
	}

	// ---- following a running run: poll it until it is completed or failed ----
	let watching = $state<string | null>(null);
	let progress = $state<EvalProgress | null>(null);
	/** Why following a run stopped before it ended; `retry` names the run when following it again can help. */
	let pollErr = $state<{ message: string; retry: string | null } | null>(null);
	/** Failed reads in a row of the followed run. */
	let failures = 0;
	let timer: ReturnType<typeof setTimeout> | undefined;
	let alive = true;
	onDestroy(() => {
		alive = false;
		clearTimeout(timer);
	});
	const busy = $derived(starting || watching !== null);
	function watch(id: string, p: EvalProgress | null = null) {
		if (watching === id) return;
		clearTimeout(timer);
		watching = id;
		progress = p;
		pollErr = null;
		failures = 0;
		timer = setTimeout(() => poll(id), EVAL_POLL_MS);
	}
	async function poll(id: string) {
		if (!alive || watching !== id) return;
		let r: EvalRun;
		try {
			r = await api().evalRun(id);
		} catch (e) {
			if (!alive || watching !== id) return;
			failures += 1;
			const step = afterPollError(e, failures, EVAL_POLL_MS);
			// a missed poll (network, a restart) is not the run's outcome: try again, waiting longer each time
			if (step.kind === 'retry') {
				timer = setTimeout(() => poll(id), step.delay);
				return;
			}
			// gone (deleted, or another tenant is active now), signed out / no permission, or too many failures:
			// stop following it, so Run is usable again
			watching = null;
			progress = null;
			pollErr =
				step.kind === 'gone'
					? { message: t('knowledge.eval.poll_gone'), retry: null }
					: step.kind === 'auth'
						? { message: step.message, retry: null }
						: {
								message: t('knowledge.eval.poll_lost', { count: failures, message: step.message }),
								retry: id,
							};
			if (step.kind === 'gone') runs.refresh();
			return;
		}
		failures = 0;
		if (!alive || watching !== id) return;
		progress = r.progress ?? null;
		runPages = runPages.map((x) => (x.id === id ? withRun(x, r) : x));
		if (detail.head?.id === id) detail = { s: 'ok', head: r, full: r, err: '' };
		if (r.status === 'running') {
			timer = setTimeout(() => poll(id), EVAL_POLL_MS);
			return;
		}
		watching = null;
		if (r.status === 'failed')
			toast(t('knowledge.eval.failed_toast', { message: r.error ?? t('knowledge.eval.no_reason') }), 'err');
		else toast(t('knowledge.eval.finished_toast', { verdict: String(r.verdict) }));
		runs.refresh();
	}

	// ---- runs list, detail, compare ----
	let runPages = $state<EvalRunSummary[]>([]);
	let runsNext = $state<string | null>(null);
	let loadingMore = $state(false);
	const runs = new Resource<Paged<EvalRunSummary>>(async () => {
		const p = await api().evalRuns();
		runPages = p.items;
		runsNext = p.next;
		// a run started earlier (this page left and come back to) is followed again
		const live = p.items.find((r) => r.status === 'running');
		if (live) watch(live.id, live.progress ?? null);
		return p;
	});
	runs.refresh();
	async function moreRuns() {
		if (!runsNext || loadingMore) return;
		loadingMore = true;
		try {
			const p = await api().evalRuns({ before: runsNext });
			runPages = [...runPages, ...p.items];
			runsNext = p.next;
		} catch (e) {
			toast(t('knowledge.eval.load_more_error', { message: (e as Error).message }), 'err');
		}
		loadingMore = false;
	}

	/** `head` is what is known at once (a listed summary or a full run); `full` the run with questions and results. */
	let detail = $state<{
		s: 'idle' | 'loading' | 'ok' | 'err';
		head: EvalRunSummary | EvalRun | null;
		full: EvalRun | null;
		err: string;
	}>({ s: 'idle', head: null, full: null, err: '' });
	const latest = new Latest();
	const countOf = (r: EvalRunSummary | EvalRun) => ('questions' in r ? r.questions.length : r.question_count);
	async function open(r: EvalRunSummary | EvalRun) {
		const ticket = latest.next();
		if ('results' in r && r.status !== 'running') {
			detail = { s: 'ok', head: r, full: r, err: '' };
			return;
		}
		detail = { s: 'loading', head: r, full: null, err: '' };
		try {
			const full = await api().evalRun(r.id);
			if (!latest.stale(ticket)) detail = { s: 'ok', head: full, full, err: '' };
		} catch (e) {
			if (!latest.stale(ticket)) detail = { s: 'err', head: r, full: null, err: (e as Error).message };
		}
	}

	let chosen = $state<string[]>([]);
	function toggle(id: string) {
		chosen = chosen.includes(id) ? chosen.filter((x) => x !== id) : [...chosen, id].slice(-2);
	}
	let cmp = $state<{
		s: 'idle' | 'loading' | 'ok' | 'err';
		a: EvalRun | null;
		b: EvalRun | null;
		err: string;
	}>({ s: 'idle', a: null, b: null, err: '' });
	const cmpLatest = new Latest();
	async function compareChosen() {
		if (chosen.length !== 2) return;
		const ticket = cmpLatest.next();
		cmp = { s: 'loading', a: null, b: null, err: '' };
		try {
			const [x, y] = await Promise.all(chosen.map((id) => api().evalRun(id)));
			// A = the older run, B = the newer one
			const [a, b] = x!.started_at <= y!.started_at ? [x!, y!] : [y!, x!];
			if (!cmpLatest.stale(ticket)) cmp = { s: 'ok', a, b, err: '' };
		} catch (e) {
			if (!cmpLatest.stale(ticket)) cmp = { s: 'err', a: null, b: null, err: (e as Error).message };
		}
	}
	const comparison = $derived(cmp.s === 'ok' && cmp.a && cmp.b ? compare(cmp.a, cmp.b) : null);
	const when = (t: string) =>
		new Date(t).toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' });
</script>

<header class="page-head">
	<div>
		<h1>{t('knowledge.eval.title')}</h1>
		<p>{t('knowledge.eval.intro')}</p>
	</div>
	<div class="actions"><Freshness resource={questions} /></div>
</header>

<Card
	title={t('knowledge.eval.questions')}
	sub={questions.value.state === 'ok' || questions.value.state === 'empty'
		? t('knowledge.eval.questions_sub', { count: qItems.length, max: EVAL_MAX_QUESTIONS })
		: undefined}
>
	{#snippet actions()}
		<button class="btn sm primary" type="button" disabled={!canWrite} title={why} onclick={openNew}>
			{t('knowledge.eval.add_question')}
		</button>
	{/snippet}
	{#if formOpen}
		<form
			class="form-grid q-form"
			aria-label={editing ? t('knowledge.eval.edit_question') : t('knowledge.eval.new_question')}
			onsubmit={(e) => {
				e.preventDefault();
				save();
			}}
		>
			<label class="field wide">
				<span class="label">{t('common.question')}</span><input
					class="input"
					bind:value={form.query}
					placeholder={t('knowledge.eval.ph_question')}
				/>
			</label>
			<label class="field">
				<span class="label">{t('knowledge.eval.expected_document')}</span><input
					class="input"
					bind:value={form.expected_document}
					placeholder={t('knowledge.eval.ph_document')}
				/>
			</label>
			<label class="field">
				<span class="label">{t('knowledge.eval.expected_text')}</span><input
					class="input"
					bind:value={form.expected_text}
					placeholder={t('knowledge.eval.ph_text')}
				/>
			</label>
			<label class="field">
				<span class="label">{t('knowledge.eval.expected_leaf')}</span><input
					class="input"
					bind:value={form.expected_leaf}
					placeholder={t('knowledge.eval.ph_leaf')}
				/>
			</label>
			<label class="field">
				<span class="label">{t('knowledge.eval.document_ids')}</span><textarea
					class="input"
					rows="2"
					bind:value={form.expected_document_ids}></textarea>
			</label>
			<label class="field">
				<span class="label">{t('knowledge.eval.chunk_ids')}</span><textarea
					class="input"
					rows="2"
					bind:value={form.expected_chunk_ids}></textarea>
			</label>
			<p class="muted wide">{t('knowledge.eval.hit_help')}</p>
			{#if formErr}<div class="callout err wide" role="alert" dir="auto">{formErr}</div>{/if}
			<div class="row wide">
				<button class="btn primary" type="submit" disabled={!!problem || saving} title={problem ?? ''}>
					{saving
						? t('knowledge.eval.saving')
						: editing
							? t('knowledge.eval.save_question')
							: t('knowledge.eval.add_question')}
				</button>
				<button class="btn" type="button" onclick={() => (formOpen = false)}>{t('common.cancel')}</button>
				{#if problem}<span class="muted">{problem}</span>{/if}
			</div>
		</form>
	{/if}
	{#if confirmDel}
		<div class="callout err" role="alertdialog" aria-label={t('knowledge.eval.delete_aria')}>
			<strong dir="auto">{t('knowledge.eval.delete_confirm', { query: confirmDel.query })}</strong>
			<span>{t('knowledge.eval.delete_body')}</span>
			<span>
				<button class="btn sm" type="button" onclick={() => remove(confirmDel!)}>
					{t('knowledge.eval.delete_button')}
				</button>
				<button class="btn sm" type="button" onclick={() => (confirmDel = null)}>
					{t('common.keep_it')}
				</button>
			</span>
		</div>
	{/if}
	{#if questions.value.state === 'unavailable'}
		<Unavailable reason={questions.value.reason} retry={questions.retry} />
	{:else if questions.value.state === 'empty'}
		<div class="empty">{t('knowledge.eval.empty')}</div>
	{:else if questions.value.state === 'loading'}
		<p class="muted">{t('common.loading')}</p>
	{:else}
		<div class="tbl-wrap">
			<table class="tbl stack-phone" aria-label={t('knowledge.eval.questions_table')}>
				<thead>
					<tr>
						<th>{t('common.question')}</th><th>{t('knowledge.eval.col_hit')}</th><th>
							{t('knowledge.eval.col_leaf')}
						</th><th></th>
					</tr>
				</thead>
				<tbody>
					{#each qItems as q (q.id)}
						<tr>
							<td data-label={t('common.question')} dir="auto">{q.query}</td>
							<td class="muted" data-label={t('knowledge.eval.col_hit')} dir="auto">
								{expectations(q).join(t('knowledge.eval.join_or'))}
							</td>
							<td class="mono" data-label={t('knowledge.eval.col_leaf')}>{q.expected_leaf ?? '—'}</td>
							<td class="r nowrap" data-label="">
								<button
									class="btn sm"
									type="button"
									disabled={!canWrite}
									title={why}
									aria-label={t('knowledge.eval.edit_aria', { query: q.query })}
									onclick={() => openEdit(q)}
								>
									{t('common.edit')}
								</button>
								<button
									class="btn sm"
									type="button"
									disabled={!canWrite}
									title={why}
									aria-label={t('knowledge.eval.delete_aria_query', { query: q.query })}
									onclick={() => (confirmDel = q)}
								>
									{t('common.delete')}
								</button>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
	<form
		class="row import"
		onsubmit={(e) => {
			e.preventDefault();
			importCsv();
		}}
	>
		<label class="field">
			<span class="label">{t('knowledge.eval.import_label')}</span><input
				class="input"
				type="file"
				accept=".csv,text/csv,text/plain"
				disabled={!canWrite}
				onchange={(e) => (file = (e.currentTarget as HTMLInputElement).files?.[0] ?? null)}
			/>
		</label>
		<button class="btn" type="submit" disabled={!canWrite || !file || importing} title={why}>
			{importing ? t('knowledge.eval.importing') : t('common.import')}
		</button>
		<!-- prettier-ignore -->
		<span class="muted">{t('knowledge.eval.import_lead')}<code>query</code>{t('knowledge.eval.import_any_of')}<code>expected_document</code>, <code>expected_text</code>, <code>expected_document_ids</code>, <code>expected_chunk_ids</code>, <code>expected_leaf</code>{t('knowledge.eval.import_ids')}<code>;</code>{t('knowledge.eval.import_all_or_none')}</span>
	</form>
	{#if importErr}<div class="callout err" role="alert">
			<strong>{t('knowledge.eval.import_none')}</strong><span dir="auto">{importErr}</span>
		</div>{/if}
</Card>

<Card title={t('knowledge.eval.run_card')} sub={t('knowledge.eval.run_sub')}>
	<form
		class="row run"
		onsubmit={(e) => {
			e.preventDefault();
			run();
		}}
	>
		<label class="field">
			<span class="label">{t('common.store')}</span>
			<select class="input" bind:value={rootId} aria-label={t('common.store')}>
				<option value="">{t('knowledge.eval.whole_tree')}</option>
				{#each storeItems as { node, depth } (node.id)}
					<option value={node.id}>{'  '.repeat(depth)}{node.name} ({node.kind})</option>
				{/each}
			</select>
		</label>
		<fieldset class="modes">
			<legend class="label">{t('knowledge.eval.modes')}</legend>
			{#each EVAL_MODES as m (m)}
				<label class="check"><input type="checkbox" bind:checked={modes[m]} /> {MODE_LABEL[m]}</label>
			{/each}
		</fieldset>
		<label class="field" title={t('knowledge.eval.beam_title')}>
			<span class="label">{t('knowledge.beam')}</span><input
				class="input"
				type="number"
				min="1"
				max="8"
				placeholder={t('knowledge.eval.default')}
				bind:value={beam}
			/>
		</label>
		<label class="field" title={t('knowledge.eval.min_score_title')}>
			<span class="label">{t('knowledge.min_score')}</span><input
				class="input"
				type="number"
				min="0"
				max="1"
				step="0.05"
				placeholder={t('knowledge.eval.default')}
				bind:value={minScore}
			/>
		</label>
		<button
			class="btn primary"
			type="submit"
			disabled={!canWrite || busy || picked.length === 0 || qItems.length === 0}
			title={why ||
				(watching
					? t('knowledge.eval.why_running')
					: picked.length === 0
						? t('knowledge.eval.why_pick_mode')
						: qItems.length === 0
							? t('knowledge.eval.why_add_questions')
							: '')}
		>
			{starting
				? t('knowledge.eval.starting')
				: watching
					? t('knowledge.eval.running_button')
					: t('knowledge.eval.run_button')}
		</button>
	</form>
	{#if watching}
		<p class="muted" role="status" data-testid="run-progress">
			{t('knowledge.eval.running', {
				progress: progress ? `: ${progressLabel(progress)}` : '…',
			})}
		</p>
	{/if}
	{#if pollErr}
		<div class="callout err" role="alert" data-testid="poll-error">
			<span dir="auto">{pollErr.message}</span>
			{#if pollErr.retry}<span>
					<button class="btn sm" type="button" onclick={() => pollErr?.retry && watch(pollErr.retry)}>
						{t('common.retry')}
					</button>
				</span>{/if}
		</div>
	{/if}
	{#if runErr}
		<div class="callout err" role="alert">
			<strong>
				{runErr.code === 'eval_not_ready'
					? t('knowledge.eval.not_ready')
					: runErr.code === 'eval_running'
						? t('knowledge.eval.already_running')
						: t('knowledge.eval.failed_title')}
			</strong>
			<span class="pre" dir="auto">{runErr.message}</span>
		</div>
	{/if}
</Card>

<Card title={t('knowledge.eval.runs_card')} sub={t('knowledge.eval.runs_sub')}>
	{#snippet actions()}
		<button
			class="btn sm"
			type="button"
			disabled={chosen.length !== 2 || cmp.s === 'loading'}
			onclick={compareChosen}
		>
			{t('knowledge.eval.compare_selected')}
		</button>
	{/snippet}
	{#if runs.value.state === 'unavailable'}
		<Unavailable reason={runs.value.reason} retry={runs.retry} />
	{:else if runs.value.state === 'empty'}
		<div class="empty">{t('knowledge.eval.runs_empty')}</div>
	{:else if runs.value.state === 'loading'}
		<p class="muted">{t('common.loading')}</p>
	{:else}
		<div class="tbl-wrap">
			<table class="tbl dense stack-phone" aria-label={t('knowledge.eval.runs_table')}>
				<thead>
					<tr>
						<th></th><th>{t('knowledge.started')}</th><th>{t('common.store')}</th><th class="r">
							{t('knowledge.eval.questions')}
						</th><th>{t('knowledge.eval.col_verdict')}</th>
						<th>{t('knowledge.eval.col_recalls')}</th><th></th>
					</tr>
				</thead>
				<tbody>
					{#each runPages as r (r.id)}
						<tr class:on={detail.head?.id === r.id}>
							<td data-label="">
								<input
									type="checkbox"
									aria-label={t('knowledge.eval.compare_run_aria', { when: when(r.started_at) })}
									disabled={r.status !== 'completed'}
									checked={chosen.includes(r.id)}
									onchange={() => toggle(r.id)}
								/>
							</td>
							<td class="nowrap" data-label={t('knowledge.started')}>{when(r.started_at)}</td>
							<td data-label={t('common.store')}>{storeName(r.root_id)}</td>
							<td class="r" data-label={t('knowledge.eval.questions')}>{r.question_count}</td>
							<td data-label={t('knowledge.eval.col_verdict')}>
								<Chip text={runChip(r).text} variant={runChip(r).variant} title={r.error ?? undefined} />
							</td>
							<td data-label={t('knowledge.eval.col_recalls')}>
								{#each r.reports ?? [] as rep (rep.mode)}
									<span class="rec mono">
										<b>{rep.mode}</b>
										{pct(rep.recall_at_1)} / {pct(rep.recall_at_5)} / {pct(rep.recall_at_10)}
									</span>
								{/each}
							</td>
							<td data-label="">
								<button class="btn sm" type="button" onclick={() => open(r)}>
									{t('knowledge.eval.open')}
								</button>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
		{#if runsNext}
			<button class="btn sm" type="button" disabled={loadingMore} onclick={moreRuns}>
				{loadingMore ? t('common.loading') : t('knowledge.load_more')}
			</button>
		{/if}
	{/if}
</Card>

{#if detail.s !== 'idle' && detail.head}
	{@const r = detail.head}
	<Card
		title={t('knowledge.eval.run_title', { when: when(r.started_at) })}
		sub={t('knowledge.eval.run_detail_sub', {
			store: storeName(r.root_id),
			count: countOf(r),
			beam: r.beam,
			min_score: r.min_score ?? '',
		}) +
			(r.took_ms == null
				? ''
				: t('knowledge.eval.run_detail_took', { seconds: (r.took_ms / 1000).toFixed(1) }))}
	>
		<div data-testid="run-detail">
			<p><Chip text={runChip(r).text} variant={runChip(r).variant} /></p>
			{#if r.status === 'running'}
				<p class="muted" role="status">
					{r.progress
						? t('knowledge.eval.scoring_progress', { progress: progressLabel(r.progress) })
						: t('knowledge.eval.scoring')}
				</p>
			{:else if r.status === 'failed'}
				<div class="callout err" role="alert">
					<strong>{t('knowledge.eval.failed_body_title')}</strong><span class="pre" dir="auto">
						{r.error ?? t('knowledge.eval.no_reason_period')}
					</span>
				</div>
			{/if}
			{#if r.reports}
				<div class="tbl-wrap">
					<table class="tbl dense stack-phone" aria-label={t('knowledge.eval.recall_table')}>
						<thead>
							<tr>
								<th>{t('knowledge.eval.col_mode')}</th><th class="r">
									{t('knowledge.eval.col_recall_1')}
								</th><th class="r">{t('knowledge.eval.col_recall_5')}</th><th class="r">
									{t('knowledge.eval.col_recall_10')}
								</th>
								<th class="r">{t('knowledge.eval.col_leaf_accuracy')}</th><th class="r">
									{t('knowledge.eval.col_laya_consulted')}
								</th><th class="r">
									{t('knowledge.eval.col_laya_fallbacks')}
								</th>
							</tr>
						</thead>
						<tbody>
							{#each r.reports ?? [] as rep (rep.mode)}
								<tr>
									<td data-label={t('knowledge.eval.col_mode')}>{MODE_LABEL[rep.mode] ?? rep.mode}</td>
									<td class="r" data-label={t('knowledge.eval.col_recall_1')}>{pct(rep.recall_at_1)}</td>
									<td class="r" data-label={t('knowledge.eval.col_recall_5')}>{pct(rep.recall_at_5)}</td>
									<td class="r" data-label={t('knowledge.eval.col_recall_10')}>{pct(rep.recall_at_10)}</td>
									<td class="r" data-label={t('knowledge.eval.col_leaf_accuracy')}>
										{pct(rep.leaf_accuracy)}
									</td>
									<td class="r" data-label={t('knowledge.eval.col_laya_consulted')}>{rep.laya_consulted}</td>
									<td class="r" data-label={t('knowledge.eval.col_laya_fallbacks')}>{rep.laya_fallbacks}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
			{#if detail.s === 'loading'}
				<p class="muted">{t('knowledge.eval.loading_questions')}</p>
			{:else if detail.s === 'err'}
				<Unavailable reason={detail.err} retry={() => open(r)} />
			{:else if detail.full && detail.full.status === 'completed'}
				{@const full = detail.full}
				<div class="tbl-wrap">
					<table class="tbl dense stack-phone" aria-label={t('knowledge.eval.per_question_table')}>
						<thead>
							<tr>
								<th>{t('common.question')}</th>
								{#each r.modes as m (m)}<th class="r">{m}</th>{/each}
							</tr>
						</thead>
						<tbody>
							{#each grid(full) as row (row.index)}
								<tr>
									<td data-label={t('common.question')} dir="auto">
										{row.question.query}<span class="cell-sub">
											{expectations(row.question).join(t('knowledge.eval.join_or'))}
										</span>
									</td>
									{#each r.modes as m (m)}
										{@const c = row.cells[m]}
										<td class="r mono" class:miss={c?.rank == null} data-label={m}>
											{rankLabel(c?.rank)}{#if c?.leaf_hit != null}<span class="cell-sub">
													{c.leaf_hit ? t('knowledge.eval.leaf_hit') : t('knowledge.eval.leaf_miss')}
												</span>{/if}
										</td>
									{/each}
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		</div>
	</Card>
{/if}

{#if cmp.s !== 'idle'}
	<Card title={t('knowledge.eval.compare_card')}>
		{#if cmp.s === 'loading'}
			<p class="muted">{t('knowledge.eval.compare_loading')}</p>
		{:else if cmp.s === 'err'}
			<Unavailable reason={cmp.err} retry={compareChosen} />
		{:else if comparison && cmp.a && cmp.b}
			<div data-testid="run-compare">
				<p class="muted">
					{t('knowledge.eval.compare_summary', {
						a: when(cmp.a.started_at),
						a_store: storeName(cmp.a.root_id),
						b: when(cmp.b.started_at),
						b_store: storeName(cmp.b.root_id),
						better: comparison.better,
						worse: comparison.worse,
					})}
				</p>
				{#if comparison.modes.length === 0}
					<div class="empty">{t('knowledge.eval.compare_no_mode')}</div>
				{:else}
					<div class="tbl-wrap">
						<table class="tbl dense stack-phone" aria-label={t('knowledge.eval.recall_change_table')}>
							<thead>
								<tr>
									<th>{t('knowledge.eval.col_mode')}</th><th class="r">{t('knowledge.eval.col_1_ab')}</th><th
										class="r"
									>
										{t('knowledge.eval.col_5_ab')}
									</th><th class="r">
										{t('knowledge.eval.col_10_ab')}
									</th>
								</tr>
							</thead>
							<tbody>
								{#each comparison.recall as d (d.mode)}
									<tr>
										<td data-label={t('knowledge.eval.col_mode')}>{MODE_LABEL[d.mode]}</td>
										<td class="r" data-label={t('knowledge.eval.col_1_ab')}>
											{pct(d.a.recall_at_1)} → {pct(d.b.recall_at_1)} <b>{delta(d.d1)}</b>
										</td>
										<td class="r" data-label={t('knowledge.eval.col_5_ab')}>
											{pct(d.a.recall_at_5)} → {pct(d.b.recall_at_5)} <b>{delta(d.d5)}</b>
										</td>
										<td class="r" data-label={t('knowledge.eval.col_10_ab')}>
											{pct(d.a.recall_at_10)} → {pct(d.b.recall_at_10)} <b>{delta(d.d10)}</b>
										</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
					<div class="tbl-wrap">
						<table class="tbl dense stack-phone" aria-label={t('knowledge.eval.question_change_table')}>
							<thead>
								<tr>
									<th>{t('common.question')}</th>
									{#each comparison.modes as m (m)}<th class="r">
											{t('knowledge.eval.mode_arrow', { mode: m })}
										</th>{/each}
								</tr>
							</thead>
							<tbody>
								{#each comparison.rows as row, i (i)}
									<tr>
										<td data-label={t('common.question')} dir="auto">{row.query}</td>
										{#if row.only}
											<td class="muted" colspan={comparison.modes.length} data-label="">
												{t('knowledge.eval.only_in_run', { run: row.only.toUpperCase() })}
											</td>
										{:else}
											{#each comparison.modes as m (m)}
												{@const c = row.cells[m]}
												<td
													class="r mono {c?.change ?? ''}"
													data-label={t('knowledge.eval.mode_arrow', { mode: m })}
												>
													{rankLabel(c?.a)} → {rankLabel(c?.b)}
												</td>
											{/each}
										{/if}
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{/if}
			</div>
		{/if}
	</Card>
{/if}

<style>
	.q-form {
		margin-bottom: 12px;
	}
	.wide {
		grid-column: 1 / -1;
	}
	.import {
		margin-top: 12px;
		align-items: end;
	}
	.run {
		align-items: end;
		flex-wrap: wrap;
	}
	.modes {
		border: 0;
		padding: 0;
		margin: 0;
		display: flex;
		gap: 10px;
		flex-wrap: wrap;
	}
	.check {
		display: flex;
		gap: 6px;
		align-items: center;
	}
	.nowrap {
		white-space: nowrap;
	}
	.rec {
		display: block;
	}
	.pre {
		white-space: pre-wrap;
	}
	.miss {
		color: var(--muted);
	}
	.better {
		color: var(--ok);
	}
	.worse {
		color: var(--err);
	}
	tr.on td {
		background: var(--sunk);
	}
</style>
