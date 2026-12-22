<script lang="ts">
	import * as env from '$app/env/public';
	import { api, app, guard, guardOutcome } from '$lib/app.svelte';
	import { getToken } from '$lib/auth/keycloak';
	import { session } from '$lib/auth/session.svelte';
	import { readConfig } from '$lib/config';
	import { jobPath } from '$lib/scope';
	import { Resource } from '$lib/load.svelte';
	import { fmt } from '$lib/format';
	import { t } from '$lib/i18n/locale.svelte';
	import type { StringKey } from '$lib/i18n/messages';
	import { ApiError } from '$lib/api/client';
	import {
		ACTIONS,
		INPUT_LABEL,
		MAX_PRECHECK,
		OUTCOME_WORD,
		POINTS,
		TYPES,
		byPoint,
		choiceOptions,
		createGatesApi,
		criteriaFor,
		newQuestion,
		parseDetails,
		parseTools,
		playgroundState,
		ruleSummary,
		scoreLevels,
		toInput,
		validateQuestion,
		setThreshold,
		skippedKeys,
		type FireWhen,
		type GateInput,
		type GateEvaluation,
		type GateOutcome,
		type GatePoint,
		type GateQuestion,
		type GateType,
		type GateVerdict,
		type GatesView,
	} from '$lib/api/gates';
	import type { Paged, ToolInfo } from '$lib/api/types';
	import Card from '$lib/ui/Card.svelte';
	import Chip from '$lib/ui/Chip.svelte';
	import Callout from '$lib/ui/Callout.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Seg from '$lib/ui/Seg.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Loading from '$lib/ui/Loading.svelte';
	import AnswerView from './AnswerView.svelte';
	import CriteriaEditor from './CriteriaEditor.svelte';

	const gatesApi = createGatesApi({
		baseUrl: readConfig(env).apiUrl,
		token: getToken,
		job: () => app.job,
		activeTenant: () => app.activeTenant,
	});

	const gates = new Resource<GatesView>(
		() => gatesApi.list(),
		() => false,
	);
	gates.refresh();
	const verdicts = new Resource<GateVerdict[]>(() => gatesApi.verdicts(50));
	verdicts.refresh();
	// Tool names to pick from (the tool point's question list); a free list still works when this fails.
	const toolList = new Resource<Paged<ToolInfo>>(() => api().tools());
	toolList.refresh();
	const knownTools = $derived(
		toolList.value.state === 'ok' ? toolList.value.data.items.map((t) => t.name) : [],
	);

	const view = $derived(
		gates.value.state === 'ok' || gates.value.state === 'empty' ? gates.value.data : null,
	);
	const questions = $derived(view?.questions ?? []);
	const grouped = $derived(byPoint(questions));
	const canWrite = $derived(session.can('tenant_admin'));
	const denied = $derived(t('gates.needs_admin'));

	const POINT_KEYS: Record<GatePoint, StringKey> = {
		request: 'gates.point.request',
		tool: 'gates.point.tool',
		response: 'gates.point.response',
	};
	const ADD_KEYS: Record<GatePoint, StringKey> = {
		request: 'gates.question.add.request',
		tool: 'gates.question.add.tool',
		response: 'gates.question.add.response',
	};
	const TYPE_KEYS: Record<GateType, StringKey> = {
		noul: 'gates.type.noul',
		choice: 'gates.type.choice',
		score: 'gates.type.score',
	};
	const INPUT_KEYS: Record<GateInput, StringKey> = {
		message: 'gates.input.message',
		request: 'gates.input.request',
	};
	const OUTCOME_KEYS: Record<GateOutcome, StringKey> = {
		pass: 'gates.outcome.pass',
		fired: 'gates.outcome.fired',
		failed_open: 'gates.outcome.failed_open',
		failed_closed: 'gates.outcome.failed_closed',
		skipped: 'gates.outcome.skipped',
	};
	/** A verdict outcome's label; an outcome this build does not name falls back to its raw API value. */
	const outcomeLabel = (o: string) => {
		const key = OUTCOME_KEYS[o as GateOutcome];
		return key ? t(key) : o;
	};

	const FLOW: { before: StringKey; point: GatePoint; after: StringKey; hint: StringKey }[] = [
		{
			before: 'gates.flow.customer_message',
			point: 'request',
			after: 'gates.flow.bus_workers',
			hint: 'gates.flow.request_hint',
		},
		{
			before: 'gates.flow.worker_step',
			point: 'tool',
			after: 'gates.flow.tools',
			hint: 'gates.flow.tool_hint',
		},
		{
			before: 'gates.flow.reply',
			point: 'response',
			after: 'gates.flow.customer',
			hint: 'gates.flow.response_hint',
		},
	];

	// ---------- editor ----------
	let open = $state(false);
	let creating = $state(false);
	let draft = $state<GateQuestion | null>(null);
	let initial = '';
	/** Bumped per opened question: remounts the criteria editor, which reads its rows once. */
	let editSeq = $state(0);
	let toolsText = $state('');
	let critInvalid = $state('');
	let tried = $state(false);
	let saving = $state(false);
	let confirmDelete = $state(false);
	let serverError = $state('');
	const errors = $derived(
		draft
			? validateQuestion(
					draft,
					creating,
					questions.map((q) => q.key),
					t,
				)
			: {},
	);
	const blocked = $derived(critInvalid !== '' || Object.keys(errors).length > 0);
	const dirty = $derived(draft ? JSON.stringify(draft) !== initial : false);
	const levels = $derived(draft?.type === 'score' ? scoreLevels(draft.criteria) : []);
	const options = $derived(draft?.type === 'choice' ? choiceOptions(draft.criteria).map(([k]) => k) : []);

	function edit(q: GateQuestion, isNew = false) {
		creating = isNew;
		editSeq++;
		draft = structuredClone($state.snapshot(q)) as GateQuestion;
		initial = JSON.stringify(draft);
		toolsText = (q.tools ?? []).join(', ');
		critInvalid = '';
		tried = false;
		saving = false;
		confirmDelete = false;
		serverError = '';
		open = true;
	}
	function add(point: GatePoint) {
		const max = Math.max(-1, ...grouped[point].map((q) => q.ordinal));
		edit(newQuestion(point, max + 1), true);
	}
	function setType(t: GateType) {
		if (!draft) return;
		draft.criteria = criteriaFor(t, $state.snapshot(draft.criteria) as GateQuestion['criteria']);
		draft.type = t;
		critInvalid = '';
		if (t !== 'choice' && draft.fire_when === 'in') draft.fire_when = 'gte';
		if (t !== 'choice') draft.fire_values = null;
		if (t === 'score') {
			const n = scoreLevels(draft.criteria).length;
			if (draft.threshold == null || !Number.isInteger(draft.threshold) || draft.threshold >= n)
				draft.threshold = n - 1;
		} else if (draft.threshold == null || draft.threshold > 1) draft.threshold = 0.7;
	}
	/** Switching to `in` starts with no minimum confidence; leaving it needs a threshold again. */
	function setFireWhen(f: FireWhen) {
		if (!draft || f === draft.fire_when) return;
		if (f === 'in') draft.threshold = null;
		else if (draft.fire_when === 'in') {
			const t = setThreshold(draft.threshold);
			draft.threshold = t != null && t <= 1 ? t : 0.7;
		}
		draft.fire_when = f;
	}
	function setPoint(p: GatePoint) {
		if (!draft) return;
		draft.point = p;
		draft.tools = p === 'tool' ? parseTools(toolsText) : null;
		if (p !== 'request') draft.input = 'request';
	}
	function toggleFireValue(v: string, on: boolean) {
		if (!draft) return;
		const cur = new Set(draft.fire_values ?? []);
		if (on) cur.add(v);
		else cur.delete(v);
		draft.fire_values = [...cur];
	}
	function addTool(name: string) {
		const t = parseTools(toolsText);
		if (!t.includes(name)) t.push(name);
		toolsText = t.join(', ');
		if (draft) draft.tools = t;
	}
	async function save() {
		tried = true;
		if (!draft || blocked || saving || !canWrite) return;
		saving = true;
		serverError = '';
		const key = draft.key;
		const r = await guardOutcome(
			() => gatesApi.save(key, toInput($state.snapshot(draft) as GateQuestion)),
			creating ? t('gates.toast.added', { key }) : t('gates.toast.saved', { key }),
		);
		saving = false;
		if (r.kind === 'ok') {
			open = false;
			await gates.refresh();
		} else if (r.kind === 'rejected') {
			if (r.error instanceof ApiError && r.error.status !== 403)
				serverError = `${r.error.message} (${r.error.code})`;
		} else {
			// No answer came back: re-read so the list shows what was stored; the edits stay in the drawer.
			await gates.refresh();
		}
	}
	async function remove() {
		if (!draft || saving || !canWrite) return;
		saving = true;
		const key = draft.key;
		const ok = await guard(
			() => gatesApi.remove(key),
			t('gates.toast.deleted', { key }),
			t('gates.not_deleted'),
		);
		saving = false;
		if (ok) {
			open = false;
			await gates.refresh();
		}
	}
	async function toggle(q: GateQuestion) {
		if (!canWrite) return;
		const next = { ...$state.snapshot(q), enabled: !q.enabled } as GateQuestion;
		await guard(
			() => gatesApi.save(q.key, toInput(next)),
			next.enabled ? t('gates.toast.enabled', { key: q.key }) : t('gates.toast.disabled', { key: q.key }),
		);
		await gates.refresh();
	}

	// ---------- playground ----------
	let pgPoint = $state<string>('request');
	let pgText = $state('');
	let pgTool = $state('');
	let pgType = $state('');
	let pgDetails = $state('');
	let pgBusy = $state(false);
	let pgResult = $state<{ point: GatePoint; r: GateEvaluation } | null>(null);
	let pgError = $state('');
	const pgQuestions = $derived(
		pgResult
			? grouped[pgResult.point].filter(
					(q) =>
						q.enabled ||
						(pgResult!.r.answers && q.key in pgResult!.r.answers) ||
						pgResult!.r.fired_keys.includes(q.key),
				)
			: [],
	);
	async function evaluate() {
		const point = pgPoint as GatePoint;
		if (!canWrite || !pgText.trim() || pgBusy) return;
		const details = parseDetails(pgDetails, t);
		if (point === 'request' && pgType.trim() && typeof details === 'string') {
			pgError = details;
			return;
		}
		pgBusy = true;
		pgError = '';
		try {
			const request = pgType.trim() && typeof details !== 'string' ? { type: pgType, details } : undefined;
			const r = await gatesApi.evaluate(playgroundState(point, pgText, pgTool, request));
			pgResult = { point, r: { ...r, fired_keys: r.fired_keys ?? [] } };
			void verdicts.refresh();
		} catch (e) {
			pgResult = null;
			pgError = e instanceof ApiError ? `${e.message} (${e.code})` : (e as Error).message;
		} finally {
			pgBusy = false;
		}
	}
	const time = (s: string) => {
		const d = new Date(s);
		return Number.isNaN(d.getTime()) ? s : d.toLocaleString('en-GB');
	};
</script>

<header class="page-head">
	<div>
		<h1>{t('gates.title')}</h1>
		<p>{t('gates.intro')}</p>
	</div>
	<div class="actions"><Freshness resource={gates} /></div>
</header>

{#if gates.value.state === 'loading'}
	<Loading />
{:else if gates.value.state === 'unavailable'}
	<Unavailable reason={gates.value.reason} retry={gates.retry} />
{:else if view}
	{#if view.provider.bound}
		<p class="provider" data-testid="gates-provider">
			<Status word="ok" label={t('gates.provider.bound')} />
			<span class="muted">{t('gates.provider.model')}</span>
			<span class="mono" dir="auto">{view.provider.model ?? t('gates.provider.default')}</span>
			<a href="/admin/services">{t('nav.services')}</a>
		</p>
	{:else}
		<Callout kind="gap" title={t('gates.off_title')}>
			{t('gates.off_before')}<span class="mono">decision_model</span>{t('gates.off_middle')}<a
				href="/admin/services"
			>
				{t('nav.services')}
			</a>{t('gates.off_after')}
		</Callout>
	{/if}

	<section class="flow" aria-label={t('gates.flow.points_aria')}>
		{#each FLOW as step (step.point)}
			<div class="node">{t(step.before)}</div>
			<div class="arrow" aria-hidden="true">↓</div>
			<Card cls="flush">
				<section class="point" aria-labelledby="pt-{step.point}" data-testid="point-{step.point}">
					<div class="point-head">
						<div>
							<h2 id="pt-{step.point}">{t('gates.point.title', { point: t(POINT_KEYS[step.point]) })}</h2>
							<p class="muted hint">{t(step.hint)}</p>
						</div>
						<button
							class="btn sm"
							type="button"
							disabled={!canWrite}
							title={canWrite ? '' : denied}
							onclick={() => add(step.point)}
						>
							{t(ADD_KEYS[step.point])}
						</button>
					</div>
					{#if grouped[step.point].length === 0}
						<p class="empty-row muted">{t('gates.point.empty')}</p>
					{:else}
						<div class="tbl-wrap">
							<table class="tbl stack-phone">
								<thead>
									<tr>
										<th>{t('common.key')}</th><th>{t('common.type')}</th><th>
											{t('gates.col.instructions')}
										</th><th>{t('gates.col.rule')}</th><th>{t('common.enabled')}</th>
									</tr>
								</thead>
								<tbody>
									{#each grouped[step.point] as q (q.key)}
										<tr class={{ off: !q.enabled }}>
											<td class="mono" data-label={t('common.key')}>
												<button type="button" class="table-action" onclick={() => edit(q)}>{q.key}</button>
											</td>
											<td data-label={t('common.type')}><Chip text={q.type} variant="accent" /></td>
											<td class="instr" data-label={t('gates.col.instructions')} dir="auto">
												{q.instructions}
											</td>
											<td class="rule" data-label={t('gates.col.rule')}>
												{ruleSummary(q, t)}{#if q.point === 'tool' && q.tools?.length}<div class="muted mono">
														{t('gates.rule.tools')}
														{q.tools.join(', ')}
													</div>{/if}
											</td>
											<td data-label={t('common.enabled')}>
												<label class="toggle">
													<input
														type="checkbox"
														checked={q.enabled}
														disabled={!canWrite}
														title={canWrite ? '' : denied}
														aria-label={t('gates.question.enabled_aria', { key: q.key })}
														onchange={() => toggle(q)}
													/>{q.enabled ? t('gates.on') : t('gates.off')}
												</label>
											</td>
										</tr>
									{/each}
								</tbody>
							</table>
						</div>
					{/if}
				</section>
			</Card>
			<div class="arrow" aria-hidden="true">↓</div>
			<div class="node">{t(step.after)}</div>
			{#if step.point !== 'response'}<div class="arrow" aria-hidden="true">⋮</div>{/if}
		{/each}
	</section>
{/if}

<Card title={t('gates.playground.title')} sub={t('gates.playground.sub')}>
	{#if !canWrite}
		<Callout kind="info" title={t('gates.admins_only')}>
			{t('gates.playground.admins_only_body')}
		</Callout>
	{/if}
	<div class="pg">
		<Seg
			items={POINTS.map((p) => [p, t(POINT_KEYS[p])] as [string, string])}
			bind:active={pgPoint}
			label={t('gates.field.point')}
		/>
		<label class="field">
			<span class="label">
				{pgPoint === 'response'
					? t('gates.pg.reply_text')
					: pgPoint === 'tool'
						? t('gates.pg.customer_request')
						: t('gates.pg.customer_message')}
			</span><textarea class="input" rows="3" bind:value={pgText}></textarea>
		</label>
		{#if pgPoint === 'request'}
			<div class="form-grid">
				<label class="field">
					<span class="label">{t('gates.pg.request_type')}</span><input
						class="input mono"
						bind:value={pgType}
						placeholder="delivery"
					/><span class="muted hint">{t('gates.pg.request_type_hint')}</span>
				</label>
				<label class="field">
					<span class="label">{t('gates.pg.details')}</span><input
						class="input mono"
						bind:value={pgDetails}
						disabled={!pgType.trim()}
						placeholder={'{"order_id": "ORD-1042"}'}
					/>
				</label>
			</div>
		{/if}
		{#if pgPoint === 'tool'}
			<div class="form-grid">
				<label class="field">
					<span class="label">{t('gates.field.tool')}</span><input
						class="input mono"
						bind:value={pgTool}
						list="gate-tools"
						placeholder="order_issue_refund"
					/>
				</label>
			</div>
		{/if}
		<div class="actions">
			<button
				class="btn primary"
				type="button"
				disabled={!canWrite || pgBusy || !pgText.trim()}
				title={canWrite ? '' : denied}
				onclick={evaluate}
			>
				{pgBusy ? t('gates.evaluating') : t('gates.evaluate')}
			</button>
		</div>
		{#if pgError}<Callout kind="err" title={t('gates.not_evaluated')}>
				<span dir="auto">{pgError}</span>
			</Callout>{/if}
		{#if pgResult}
			{const r = $derived(pgResult.r)}
			<div class="result" data-testid="pg-result">
				<p class="summary">
					<Status word={OUTCOME_WORD[r.outcome] ?? 'idle'} label={outcomeLabel(r.outcome)} />
					{#if r.action}<Chip text={r.action} variant="err" />{/if}
					<span class="muted">{t('gates.latency', { ms: fmt.ms(r.latency_ms) })}</span>
				</p>
				{#if r.message}<p>{t('gates.result.message')} <q dir="auto">{r.message}</q></p>{/if}
				{#if r.error}<p class="err" dir="auto">{r.error}</p>{/if}
				{#if r.outcome === 'skipped'}
					<p class="muted">{t('gates.playground.gates_off')}</p>
				{/if}
				{#each pgQuestions as q (q.key)}
					<AnswerView
						{q}
						a={r.answers?.[q.key] ?? null}
						fired={r.fired_keys.includes(q.key)}
						text={r.texts?.[q.key] ?? null}
					/>
				{/each}
			</div>
		{/if}
	</div>
</Card>

<Card cls="flush" title={t('gates.verdicts.title')} sub={t('gates.verdicts.sub')}>
	{#snippet actions()}<Freshness resource={verdicts} />{/snippet}
	{#if verdicts.value.state === 'loading'}
		<p class="muted pad">{t('common.loading')}</p>
	{:else if verdicts.value.state === 'unavailable'}
		<Unavailable reason={verdicts.value.reason} retry={verdicts.retry} />
	{:else if verdicts.value.state === 'empty'}
		<div class="empty">{t('gates.verdicts.none')}</div>
	{:else}
		<div class="tbl-wrap">
			<table class="tbl dense stack-phone" data-testid="verdicts">
				<thead>
					<tr>
						<th>{t('gates.col.time')}</th><th>{t('gates.field.point')}</th><th>
							{t('gates.col.outcome')}
						</th><th>{t('gates.col.fired')}</th><th>{t('gates.col.action')}</th>
						<th class="r">{t('gates.col.latency')}</th><th>{t('gates.col.conversation_case')}</th>
						<th>{t('common.error')}</th>
					</tr>
				</thead>
				<tbody>
					{#each verdicts.value.data as v (v.id)}
						<tr>
							<td class="nowrap" data-label={t('gates.col.time')}>{time(v.created_at)}</td>
							<td data-label={t('gates.field.point')}>{v.point}</td>
							<td data-label={t('gates.col.outcome')}>
								<Status word={OUTCOME_WORD[v.outcome] ?? 'idle'} label={outcomeLabel(v.outcome)} />
							</td>
							<td class="mono" data-label={t('gates.col.fired')}>
								{v.fired_keys?.length ? v.fired_keys.join(', ') : '—'}{#if skippedKeys(v.answers).length}<div
										class="muted"
										data-testid="verdict-skipped"
									>
										{t('gates.verdicts.skipped', { keys: skippedKeys(v.answers).join(', ') })}
									</div>{/if}
							</td>
							<td data-label={t('gates.col.action')}>{v.action ?? '—'}</td>
							<td class="r" data-label={t('gates.col.latency')}>{fmt.ms(v.latency_ms)}</td>
							<td class="mono" data-label={t('gates.col.conversation_case')}>
								{#if v.conversation_id || v.case_id}
									{#if v.conversation_id}<a
											href={`/console?conversation=${encodeURIComponent(v.conversation_id)}`}
										>
											{v.conversation_id}
										</a>{:else}—{/if}{#if v.case_id}
										/ <a href={jobPath(app.job, `/cases/${encodeURIComponent(v.case_id)}`)}>
											{v.case_id}
										</a>{/if}
								{:else}<span class="muted">{t('gates.verdicts.playground')}</span>{/if}
							</td>
							<td class="err-cell" data-label={t('common.error')} dir="auto">{v.error ?? ''}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</Card>

<datalist id="gate-tools">
	{#each knownTools as tool}<option value={tool}></option>{/each}
</datalist>

<Drawer bind:open title={draft ? (creating ? t('gates.question.new') : draft.key) : ''} wide {dirty}>
	{#if draft}
		{#if !canWrite}
			<Callout kind="info" title={t('gates.read_only')}>
				{t('gates.read_only_body')}
			</Callout>
		{/if}
		<fieldset class="gate-fields" disabled={!canWrite || saving}>
			<div class="form-grid">
				<label class="field">
					<span class="label">{t('common.key')}</span><input
						class="input mono"
						bind:value={draft.key}
						readonly={!creating}
						placeholder="emergency"
						aria-invalid={tried && errors.key ? 'true' : undefined}
					/>{#if tried && errors.key}<span class="field-err">{errors.key}</span>{/if}
				</label>
				<label class="field">
					<span class="label">{t('gates.field.point')}</span>
					<select
						class="input"
						value={draft.point}
						onchange={(e) => setPoint((e.currentTarget as HTMLSelectElement).value as GatePoint)}
					>
						{#each POINTS as p}<option value={p}>{t(POINT_KEYS[p])}</option>{/each}
					</select>
				</label>
				<label class="field">
					<span class="label">{t('common.type')}</span>
					<select
						class="input"
						value={draft.type}
						onchange={(e) => setType((e.currentTarget as HTMLSelectElement).value as GateType)}
					>
						{#each TYPES as ty}<option value={ty}>{t(TYPE_KEYS[ty])}</option>{/each}
					</select>
				</label>
				<label class="field">
					<span class="label">{t('gates.field.order')}</span><input
						class="input"
						type="number"
						bind:value={draft.ordinal}
					/>
				</label>
			</div>
			<label class="field">
				<span class="label">{t('gates.field.instructions')}</span><textarea
					class="input"
					rows="3"
					bind:value={draft.instructions}
					aria-invalid={tried && errors.instructions ? 'true' : undefined}
				></textarea>{#if tried && errors.instructions}<span class="field-err">
						{errors.instructions}
					</span>{/if}
			</label>
			{#key `${editSeq}|${draft.type}`}
				<CriteriaEditor
					type={draft.type}
					bind:criteria={draft.criteria}
					bind:invalid={critInvalid}
					disabled={!canWrite || saving}
					error={tried ? (errors.criteria ?? '') : ''}
				/>
			{/key}
			<div class="form-grid">
				<label class="field">
					<span class="label">{t('gates.field.fires_when')}</span>
					<select
						class="input"
						aria-label={t('gates.field.fires_when')}
						value={draft.fire_when}
						onchange={(e) => setFireWhen((e.currentTarget as HTMLSelectElement).value as FireWhen)}
					>
						<option value="gte">
							{t('gates.fire.gte', {
								subject: draft.type === 'choice' ? t('gates.fire.confidence') : draft.type,
							})}
						</option>
						<option value="lt">
							{t('gates.fire.lt', {
								subject: draft.type === 'choice' ? t('gates.fire.confidence') : draft.type,
							})}
						</option>
						{#if draft.type === 'choice'}<option value="in">{t('gates.fire.in')}</option>{/if}
					</select>
				</label>
				{#if draft.fire_when === 'in'}
					<label class="field">
						<span class="label">{t('gates.field.min_confidence')}</span>
						<input
							class="input"
							aria-label={t('gates.field.min_confidence')}
							type="number"
							min="0"
							max="1"
							step="0.05"
							placeholder={t('gates.field.any')}
							bind:value={draft.threshold}
						/>
						{#if tried && errors.threshold}<span class="field-err">{errors.threshold}</span>{:else}<span
								class="muted hint"
							>
								{t('gates.min_confidence.hint')}
							</span>{/if}
					</label>
				{:else}
					<label class="field">
						<span class="label">{t('gates.field.threshold')}</span>
						{#if draft.type === 'score'}
							<select class="input" aria-label={t('gates.field.threshold')} bind:value={draft.threshold}>
								{#each levels as l, i}<option value={i}>
										{i} · {l || t('gates.threshold.unnamed')}
									</option>{/each}
							</select>
						{:else}
							<input
								class="input"
								aria-label={t('gates.field.threshold')}
								type="number"
								min="0"
								max="1"
								step="0.05"
								bind:value={draft.threshold}
							/>
						{/if}
						{#if tried && errors.threshold}<span class="field-err">{errors.threshold}</span>{/if}
					</label>
				{/if}
				<label class="field">
					<span class="label">{t('gates.field.action')}</span>
					<select class="input" bind:value={draft.action}>
						{#each ACTIONS as a}<option value={a}>{a}</option>{/each}
					</select>
				</label>
				<label class="field">
					<span class="label">{t('gates.field.fail')}</span>
					<select class="input" bind:value={draft.fail}>
						<option value="closed">{t('gates.fail.closed')}</option><option value="open">
							{t('gates.fail.open')}
						</option>
					</select>
				</label>
			</div>
			{#if draft.fire_when === 'in'}
				<fieldset class="opts">
					<legend class="label">{t('gates.field.fires_on')}</legend>
					{#each options as o}
						<label class="toggle">
							<input
								type="checkbox"
								checked={draft.fire_values?.includes(o) ?? false}
								onchange={(e) => toggleFireValue(o, (e.currentTarget as HTMLInputElement).checked)}
							/><span class="mono">{o}</span>
						</label>
					{/each}
					{#if tried && errors.fire_values}<span class="field-err">{errors.fire_values}</span>{/if}
				</fieldset>
			{/if}
			<div class="form-grid">
				<label class="field">
					<span class="label">{t('gates.field.input')}</span>
					<select
						class="input"
						aria-label={t('gates.field.input')}
						value={draft.input ?? 'request'}
						disabled={draft.point !== 'request'}
						onchange={(e) => (draft!.input = (e.currentTarget as HTMLSelectElement).value as GateInput)}
					>
						{#each Object.entries(INPUT_LABEL) as [v, l]}<option value={v}>
								{INPUT_KEYS[v as GateInput] ? t(INPUT_KEYS[v as GateInput]) : l}
							</option>{/each}
					</select>
					{#if tried && errors.input}<span class="field-err">
							{errors.input}
						</span>{:else if draft.point !== 'request'}<span class="muted hint">
							{t('gates.input.hint')}
						</span>{/if}
				</label>
				<label class="field">
					<span class="label">{t('gates.field.precheck')}</span><input
						class="input mono"
						aria-label={t('gates.field.precheck')}
						maxlength={MAX_PRECHECK}
						placeholder={'(?i)\\d{4,}|\\bpassword'}
						value={draft.precheck ?? ''}
						oninput={(e) => (draft!.precheck = (e.currentTarget as HTMLInputElement).value)}
						aria-invalid={tried && errors.precheck ? 'true' : undefined}
					/>{#if tried && errors.precheck}<span class="field-err">{errors.precheck}</span>{:else}<span
							class="muted hint"
						>
							{t('gates.precheck.hint_before')}<span class="mono">(?i)</span>{t('gates.precheck.hint_after')}
						</span>{/if}
				</label>
			</div>
			<label class="field">
				<span class="label">{t('gates.field.message')}</span><textarea
					class="input"
					rows="2"
					placeholder={t('gates.message.placeholder')}
					value={draft.message ?? ''}
					oninput={(e) => (draft!.message = (e.currentTarget as HTMLTextAreaElement).value)}></textarea>
			</label>
			{#if draft.point === 'tool'}
				<label class="field">
					<span class="label">{t('gates.field.tools')}</span><input
						class="input mono"
						bind:value={toolsText}
						oninput={() => (draft!.tools = parseTools(toolsText))}
						placeholder="order_issue_refund, order_create_rma"
						list="gate-tools"
					/>{#if tried && errors.tools}<span class="field-err">{errors.tools}</span>{/if}
				</label>
				{#if knownTools.length}
					<div class="chips">
						{#each knownTools.filter((tool) => !(draft?.tools ?? []).includes(tool)) as tool}
							<button class="btn sm" type="button" onclick={() => addTool(tool)}>+ {tool}</button>
						{/each}
					</div>
				{/if}
			{/if}
			<label class="toggle">
				<input type="checkbox" bind:checked={draft.enabled} />
				{t('common.enabled')}
			</label>
			<p class="muted">{ruleSummary(draft, t)}</p>
		</fieldset>
		{#if serverError}<Callout kind="err" title={t('common.not_saved')}>
				<span dir="auto">{serverError}</span>
			</Callout>{/if}
		{#if tried && blocked}<p class="field-err">{t('gates.fix_fields')}</p>{/if}
		{#if confirmDelete}
			<div class="actions">
				<span dir="auto">{t('gates.question.delete_confirm', { key: draft.key })}</span>
				<button class="btn" type="button" onclick={() => (confirmDelete = false)}>{t('gates.keep')}</button>
				<button class="btn danger" type="button" disabled={saving} onclick={remove}>
					{t('common.delete')}
				</button>
			</div>
		{/if}
		<div class="actions">
			{#if !creating}
				<button
					class="btn danger"
					type="button"
					disabled={!canWrite || saving}
					title={canWrite ? '' : denied}
					onclick={() => (confirmDelete = true)}
				>
					{t('gates.delete_ellipsis')}
				</button>
			{/if}
			<button
				class="btn primary"
				type="button"
				disabled={!canWrite || saving}
				title={canWrite ? '' : denied}
				onclick={save}
			>
				{saving ? t('gates.saving') : t('common.save')}
			</button>
		</div>
	{/if}
</Drawer>

<style>
	.provider {
		display: flex;
		gap: 8px;
		align-items: center;
		flex-wrap: wrap;
		margin: 0 0 12px;
	}
	.flow {
		display: grid;
		gap: 6px;
		margin: 12px 0 20px;
	}
	.node {
		justify-self: center;
		font: 500 12.5px/1 var(--mono);
		padding: 6px 12px;
		border-radius: 999px;
		background: var(--sunk);
		border: 1px solid var(--line);
	}
	.arrow {
		justify-self: center;
		color: var(--faint);
		line-height: 1;
	}
	.point-head {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		align-items: flex-start;
		padding: 12px 14px 6px;
		flex-wrap: wrap;
	}
	.point-head h2 {
		margin: 0;
		font-size: 15px;
	}
	.hint {
		margin: 2px 0 0;
		font-size: 12.5px;
	}
	.empty-row {
		padding: 4px 14px 12px;
		margin: 0;
	}
	.instr {
		max-width: 36ch;
	}
	.rule {
		font-size: 12.5px;
	}
	tr.off td {
		opacity: 0.6;
	}
	.toggle {
		display: inline-flex;
		gap: 6px;
		align-items: center;
	}
	.pg {
		display: grid;
		gap: 10px;
	}
	.result {
		display: grid;
		gap: 8px;
	}
	.summary {
		display: flex;
		gap: 8px;
		align-items: center;
		flex-wrap: wrap;
		margin: 0;
	}
	.err,
	.err-cell {
		color: var(--err);
	}
	.nowrap {
		white-space: nowrap;
	}
	.pad {
		padding: 12px 14px;
	}
	.gate-fields {
		border: 0;
		padding: 0;
		margin: 0;
		min-width: 0;
		display: grid;
		gap: 12px;
	}
	.opts {
		border: 1px solid var(--line-2);
		border-radius: var(--r);
		padding: 8px 12px;
		display: flex;
		gap: 12px;
		flex-wrap: wrap;
	}
	.field-err {
		color: var(--err);
		font-size: 12px;
	}
</style>
