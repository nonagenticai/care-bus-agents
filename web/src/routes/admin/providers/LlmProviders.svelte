<script lang="ts">
	// LLM providers (spec 2026-10-18 §2): the tenant's OpenAI-compatible and Laya endpoints, and which one serves
	// each use (USE_RULES: qualify, gates, research, research_write). Tokens are write-only: a stored token is never shown, only whether one is set.
	import { api } from '$lib/app.svelte';
	import { ApiError } from '$lib/api/client';
	import { session } from '$lib/auth/session.svelte';
	import { Resource } from '$lib/load.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import type { StringKey } from '$lib/i18n/messages';
	import { toast } from '$lib/ui/toaster.svelte';
	import { classifyWriteError } from '$lib/write-outcome';
	import { RESEARCH_ENABLED, SHOWN_LLM_USES } from '$lib/features';
	import {
		KIND_LABELS,
		LAYA_MODEL_SUGGESTIONS,
		LLM_KINDS,
		LLM_USES,
		USE_RULES,
		baseUrlProblem,
		bindingOf,
		draftTestProblem,
		formModelChoices,
		llmDraftFor,
		modelChoices,
		providersFor,
		testLine,
		toLlmInput,
		toTestInput,
		unboundNotice,
		useForInitial,
		usesForKind,
		useForPlan,
		draftModels,
		platformUrlProblem,
		useSummary,
		usesOf,
		validateLlmDraft,
		type LlmDraft,
		type LlmField,
		type UseForChoice,
		type LlmProvider,
		type LlmProviderTest,
		type LlmProviders,
		type LlmUse,
		type PlatformDefaultInput,
	} from '$lib/api/providers';
	import Card from '$lib/ui/Card.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import Callout from '$lib/ui/Callout.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';

	const ROLE_HINT: StringKey = 'admin.providers.needs_admin';
	/** The label of a provider kind; an unknown kind shows its raw value. */
	const kindLabel = (kind: string) =>
		Object.hasOwn(KIND_LABELS, kind) ? t(KIND_LABELS[kind as keyof typeof KIND_LABELS]) : kind;

	const llm = new Resource<LlmProviders>(
		() => api().llmProviders(),
		() => false,
	);
	llm.refresh();
	const data = $derived(llm.value.state === 'ok' ? llm.value.data : null);
	const canWrite = $derived(session.can('tenant_admin'));

	/** The last Test of each provider, by id: feeds the model pickers below. */
	let tests = $state<Record<string, LlmProviderTest | { error: string }>>({});
	let testing = $state<string | null>(null);
	const lastTest = (id: string | null): LlmProviderTest | undefined => {
		const res = id ? tests[id] : undefined;
		return res && 'ok' in res ? res : undefined;
	};

	/** Turns any write error into a line for the user; a lost answer is said to be unknown, never "failed". */
	function errText(e: unknown): string {
		if (classifyWriteError(e) === 'uncertain') return t('admin.providers.err.no_answer');
		if (e instanceof ApiError && e.status === 403) return `${t(ROLE_HINT)}.`;
		if (e instanceof ApiError) return `${e.message} (${e.code})`;
		return (e as Error)?.message ?? String(e);
	}

	async function test(p: LlmProvider) {
		if (!canWrite || testing) return;
		testing = p.id;
		try {
			tests[p.id] = await api().testLlmProvider(p.id);
		} catch (e) {
			tests[p.id] = { error: errText(e) };
		} finally {
			testing = null;
		}
	}

	// ---- add / edit drawer ------------------------------------------------------------------------------------

	let open = $state(false);
	let editing = $state<LlmProvider | null>(null);
	let draft = $state<LlmDraft>(llmDraftFor(null));
	let baseline = $state('');
	let touched = $state(false);
	let busy = $state(false);
	let failure = $state<string | null>(null);
	let confirmDelete = $state(false);
	/** "Use for" per use; only the uses matching the form's kind are shown and applied on Save. */
	let useFor = $state<Record<LlmUse, UseForChoice>>(useForInitial(null, null));
	const formUses = $derived(usesForKind(draft.kind).filter((u) => SHOWN_LLM_USES.includes(u)));
	const dirty = $derived(open && JSON.stringify({ draft, useFor }) !== baseline);
	const errors = $derived(validateLlmDraft(draft, t));
	const fieldMsg = (f: LlmField) => (touched ? (errors[f] ?? '') : '');
	const faultAttrs = (f: LlmField) =>
		fieldMsg(f) ? { 'aria-invalid': 'true' as const, 'aria-describedby': `llm-err-${f}` } : {};

	/** "2026-11-15 10:22" for a timestamp the server sends as RFC 3339. */
	const stamp = (iso: string) => iso.slice(0, 16).replace('T', ' ');

	/** The in-form Test: the form's values, unsaved. */
	let formTest = $state<LlmProviderTest | { error: string } | null>(null);
	let formTesting = $state(false);
	const formTested = $derived(formTest && 'ok' in formTest ? formTest : undefined);
	const formModels = (u: LlmUse) =>
		formModelChoices(draft.kind, formTested ?? lastTest(editing?.id ?? null), useFor[u].model || null);

	async function testForm() {
		if (!canWrite || formTesting) return;
		const urlProblem = baseUrlProblem(draft.base_url, t);
		if (urlProblem) {
			formTest = { error: urlProblem };
			return;
		}
		formTesting = true;
		try {
			formTest = await api().testLlmProviderDraft(toTestInput(draft, editing?.id ?? null));
			// A successful probe lists the provider's models: fill an empty catalogue with them.
			if (formTest && 'ok' in formTest && formTest.ok && draftModels(draft).length === 0)
				draft.models = formTest.models.join(', ');
		} catch (e) {
			const known = e instanceof ApiError ? draftTestProblem(e.code, t) : null;
			formTest = { error: known ?? errText(e) };
		} finally {
			formTesting = false;
		}
	}

	function edit(p: LlmProvider | null, opts: { kind?: LlmProvider['kind']; bindUse?: LlmUse } = {}) {
		editing = p;
		draft = llmDraftFor(p);
		if (!p && opts.kind) draft.kind = opts.kind;
		useFor = useForInitial(data, p?.id ?? null);
		baseline = JSON.stringify({ draft, useFor });
		if (opts.bindUse) useFor[opts.bindUse].on = true;
		formTest = null;
		touched = false;
		failure = null;
		confirmDelete = false;
		open = true;
	}

	async function write(action: () => Promise<unknown>, okMsg: string) {
		if (busy || !canWrite) return;
		busy = true;
		failure = null;
		try {
			await action();
			toast(okMsg);
			open = false;
		} catch (e) {
			failure =
				e instanceof ApiError && e.code === 'provider_in_use' ? t('admin.providers.err.in_use') : errText(e);
		} finally {
			busy = false;
			await llm.refresh();
		}
	}

	/** Saves the provider, then applies "Use for". A failed binding keeps the drawer open on the saved provider. */
	async function save() {
		touched = true;
		if (Object.keys(errors).length > 0 || busy || !canWrite) return;
		const input = toLlmInput(draft);
		const p = editing;
		const uses = [...formUses];
		const choices = $state.snapshot(useFor);
		const before = data;
		busy = true;
		failure = null;
		let saved: LlmProvider;
		try {
			saved = p ? await api().updateLlmProvider(p.id, input) : await api().createLlmProvider(input);
		} catch (e) {
			failure =
				e instanceof ApiError && e.code === 'provider_in_use'
					? t('admin.providers.err.in_use_kind')
					: errText(e);
			busy = false;
			await llm.refresh();
			return;
		}
		// Each use of the form's kind in turn; the first failure stops the rest and keeps the drawer open.
		const done: string[] = [];
		let current: LlmUse | null = null;
		let plan: ReturnType<typeof useForPlan> = null;
		try {
			for (const use of uses) {
				current = use;
				plan = useForPlan(before, p?.id ?? null, use, choices[use], saved.id);
				if (!plan) continue;
				await api().bindLlmUse(use, plan);
				done.push(
					plan.provider_id
						? ` ${t('admin.providers.use_bound', { use: t(USE_RULES[use].labelKey) })}`
						: ` ${t('admin.providers.use_unbound', { use: t(USE_RULES[use].labelKey) })}`,
				);
			}
			toast(
				(p
					? t('admin.providers.saved_provider', { name: input.name })
					: t('admin.providers.added_provider', { name: input.name })) + done.join(''),
			);
			open = false;
		} catch (e) {
			// The provider is stored: further saves update it instead of adding a second one.
			editing = saved;
			draft.token = '';
			draft.clearToken = false;
			const label = current ? t(USE_RULES[current].labelKey) : '';
			failure = t('admin.providers.bind_failed_saved', {
				name: input.name,
				use: label,
				outcome: plan?.provider_id ? t('admin.providers.bound') : t('admin.providers.unbound'),
				error: errText(e),
			});
		} finally {
			busy = false;
			await llm.refresh();
		}
	}

	function remove() {
		const p = editing;
		if (!p) return;
		void write(() => api().deleteLlmProvider(p.id), t('admin.providers.deleted', { name: p.name }));
	}

	// ---- platform default (migration 0033) ----------------------------------------------------------------------

	const canEditPlatform = $derived(session.superAdmin);
	let pdOpen = $state(false);
	let pdDraft = $state({ base_url: '', model: '', token: '', clear: false });
	let pdBusy = $state(false);
	let pdFailure = $state('');
	/** Set when the fresh read failed: the draft is the page's copy, which may be older than the row. */
	let pdStale = $state('');

	/** Opens the editor from the freshest server copy: this page's list may be older than the row. */
	async function editPlatform() {
		if (!data) return;
		pdFailure = '';
		pdStale = '';
		let current = data.platform_default;
		try {
			current = await api().platformDefault();
		} catch {
			pdStale = t('admin.providers.platform.stale');
		}
		pdDraft = {
			base_url: current.base_url ?? '',
			model: current.model ?? '',
			token: '',
			clear: false,
		};
		pdOpen = true;
	}

	async function savePlatform() {
		if (!canEditPlatform || pdBusy) return;
		const base_url = pdDraft.base_url.trim().replace(/\/+$/u, '');
		const problem = platformUrlProblem(base_url, t);
		if (problem) {
			pdFailure = problem;
			return;
		}
		const model = pdDraft.model.trim();
		if (!model) {
			pdFailure = t('admin.providers.platform.enter_model');
			return;
		}
		pdBusy = true;
		pdFailure = '';
		try {
			const input: PlatformDefaultInput = { base_url, model };
			if (pdDraft.clear) input.token = '';
			else if (pdDraft.token.trim()) input.token = pdDraft.token.trim();
			await api().setPlatformDefault(input);
			toast(t('admin.providers.platform.saved'));
			pdOpen = false;
			await llm.refresh();
		} catch (e) {
			pdFailure = errText(e);
		} finally {
			pdBusy = false;
		}
	}

	// ---- uses -------------------------------------------------------------------------------------------------

	/** The uses form: what is selected, per use, until saved. Reset from the server after every read. */
	const perUse = <V,>(v: () => V) => Object.fromEntries(LLM_USES.map((u) => [u, v()])) as Record<LlmUse, V>;
	let picks = $state<Record<LlmUse, { provider_id: string; model: string }>>(
		perUse(() => ({ provider_id: '', model: '' })),
	);
	let usesBusy = $state<LlmUse | null>(null);
	let useFailure = $state<Record<LlmUse, string>>(perUse(() => ''));
	$effect(() => {
		if (!data) return;
		for (const u of LLM_USES) {
			const b = bindingOf(data, u);
			picks[u] = { provider_id: b.provider_id ?? '', model: b.model ?? '' };
		}
	});
	const useDirty = (d: LlmProviders, u: LlmUse) => {
		const b = bindingOf(d, u);
		return (b.provider_id ?? '') !== picks[u].provider_id || (b.model ?? '') !== picks[u].model.trim();
	};

	/**
	 * The "Bind" shortcut on an unbound use: pick the first provider of its kind in the use's own form (the model is
	 * then chosen and saved there), or, with none yet, open Add provider with that kind and "Use for" checked.
	 */
	function bindShortcut(d: LlmProviders, u: LlmUse) {
		if (!canWrite) return;
		const first = providersFor(d, u)[0];
		if (!first) {
			edit(null, { kind: USE_RULES[u].kind, bindUse: u });
			return;
		}
		picks[u].provider_id = first.id;
		document.getElementById(`llm-use-${u}-provider`)?.focus();
	}

	// ---- external LLMs (research runs only) ----------------------------------------------------------------------

	let externalBusy = $state(false);
	let externalFailure = $state('');

	async function setExternal(on: boolean) {
		if (!canWrite || externalBusy) return;
		externalBusy = true;
		externalFailure = '';
		try {
			await api().setLlmSettings({ external_llm_allowed: on });
			toast(on ? t('admin.providers.external.allowed') : t('admin.providers.external.disallowed'));
		} catch (e) {
			externalFailure = errText(e);
		} finally {
			externalBusy = false;
			await llm.refresh();
		}
	}

	async function bind(u: LlmUse) {
		if (!canWrite || usesBusy) return;
		usesBusy = u;
		useFailure[u] = '';
		const pid = picks[u].provider_id || null;
		const model = pid ? picks[u].model.trim() || null : null;
		try {
			await api().bindLlmUse(u, { provider_id: pid, model });
			const label = t(USE_RULES[u].labelKey);
			toast(
				pid
					? t('admin.providers.use_now_uses', { use: label })
					: t('admin.providers.use_unbound', { use: label }),
			);
		} catch (e) {
			useFailure[u] = errText(e);
		} finally {
			usesBusy = null;
			await llm.refresh();
		}
	}
</script>

{#if llm.value.state === 'loading'}
	<p class="muted">{t('admin.providers.llm.loading')}</p>
{:else if llm.value.state === 'unavailable'}
	<Unavailable reason={llm.value.reason} retry={llm.retry} />
{:else if data}
	<Card title={t('admin.providers.llm.title')} sub={t('admin.providers.llm.sub')} cls="flush">
		{#snippet actions()}
			<Freshness resource={llm} />
			<button
				class="btn primary sm"
				type="button"
				disabled={!canWrite}
				title={canWrite ? '' : t(ROLE_HINT)}
				onclick={() => edit(null)}
			>
				{t('admin.providers.llm.add')}
			</button>
		{/snippet}
		{#if data.providers.length === 0}
			<div class="empty">{t('admin.providers.llm.empty')}</div>
		{:else}
			<div class="tbl-wrap">
				<table class="tbl stack-phone" aria-label={t('admin.providers.llm.table_aria')}>
					<thead>
						<tr>
							<th>{t('common.name')}</th>
							<th>{t('admin.providers.llm.col.kind')}</th>
							<th>{t('common.base_url')}</th>
							<th>{t('admin.providers.llm.col.token')}</th>
							<th>{t('admin.providers.col.updated')}</th>
							<th>{t('admin.providers.llm.col.test')}</th>
						</tr>
					</thead>
					<tbody>
						{#each data.providers as p (p.id)}
							{@const tested = tests[p.id]}
							<tr>
								<td data-label={t('common.name')}>
									<button class="table-action" onclick={() => edit(p)} dir="auto">{p.name}</button>
								</td>
								<td data-label={t('admin.providers.llm.col.kind')}>{kindLabel(p.kind)}</td>
								<td class="mono" data-label={t('common.base_url')} dir="auto">{p.base_url}</td>
								<td data-label={t('admin.providers.llm.col.token')}>
									{p.has_token ? t('admin.providers.llm.token.set') : t('admin.providers.llm.token.not_set')}
									{#if p.secret_fpr}
										<div class="muted mono" title={t('admin.providers.llm.token_fpr_title')}>
											{p.secret_fpr}
										</div>
									{/if}
									{#if p.secret_updated_at}
										<div class="muted" title={t('admin.providers.llm.token_rotated_title')}>
											{t('admin.providers.llm.rotated', { when: stamp(p.secret_updated_at) })}
										</div>
									{/if}
								</td>
								<td data-label={t('admin.providers.col.updated')}>
									{stamp(p.updated_at)}{#if p.updated_by}
										· <span dir="auto">{p.updated_by}</span>{/if}
								</td>
								<td data-label={t('admin.providers.llm.col.test')}>
									<button
										class="btn sm"
										type="button"
										aria-label={t('admin.providers.llm.test_aria', { name: p.name })}
										disabled={!canWrite || testing !== null}
										title={canWrite ? '' : t(ROLE_HINT)}
										onclick={() => test(p)}
									>
										{testing === p.id ? t('admin.providers.llm.testing') : t('admin.providers.llm.col.test')}
									</button>
									{#if tested}
										<div
											class="llm-test"
											role="status"
											aria-label={t('admin.providers.llm.test_aria_result', { name: p.name })}
										>
											{#if 'ok' in tested}
												<Status word={tested.ok ? 'ok' : 'err'} label={testLine(tested, t)} />
												{#if tested.models.length}<span class="muted mono">
														{tested.models.join(', ')}
													</span>{/if}
											{:else}
												<Status word="err" label={tested.error} />
											{/if}
										</div>
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</Card>

	<Card title={t('admin.providers.uses.title')} sub={t('admin.providers.uses.sub')}>
		{#if !canWrite}
			<Callout kind="info" title={t('admin.providers.read_only')}>
				{t('admin.providers.read_only_body')}
			</Callout>
		{/if}
		{#each SHOWN_LLM_USES as u (u)}
			{@const rule = USE_RULES[u]}
			{@const useName = t(rule.labelKey)}
			{@const sum = useSummary(data, u, t)}
			{@const choices = providersFor(data, u)}
			{@const notice = unboundNotice(data, u, t)}
			{@const models = modelChoices(lastTest(picks[u].provider_id || null), picks[u].model || null)}
			<section class="llm-use" aria-label={t('admin.providers.use.aria', { use: useName })}>
				<div class="llm-use-head">
					<strong>{useName}</strong>
					<span class="mono muted">{u}</span>
					<Status word={sum.word} label={sum.text} />
				</div>
				<p class="muted">{t(rule.purposeKey)}</p>
				{#if notice}
					<div
						class="callout gap llm-unbound"
						role="status"
						aria-label={t('admin.providers.use.not_bound_aria', { use: u })}
					>
						<strong class="mono" dir="auto">{notice}</strong>
						<button
							class="btn sm"
							type="button"
							disabled={!canWrite}
							title={canWrite ? '' : t(ROLE_HINT)}
							onclick={() => bindShortcut(data, u)}
						>
							{t('admin.providers.use.bind', { use: u })}
						</button>
					</div>
				{/if}
				<fieldset class="llm-fields" disabled={!canWrite || usesBusy !== null}>
					<div class="form-grid">
						<label class="field">
							<span class="label">
								{t('admin.providers.use.provider_label', { use: useName })}
							</span>
							<select class="input" id={`llm-use-${u}-provider`} bind:value={picks[u].provider_id}>
								<option value="">{t(rule.noneKey)}</option>
								{#each choices as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
							</select>
							{#if choices.length === 0}<span class="muted">
									{t('admin.providers.use.add_kind', { kind: kindLabel(rule.kind) })}
								</span>{/if}
						</label>
						<label class="field">
							<span class="label">
								{t('admin.providers.use.model_label', { use: useName })}
							</span>
							{#if models}
								<select class="input mono" bind:value={picks[u].model} disabled={!picks[u].provider_id}>
									<option value="">{t('admin.providers.use.choose_model')}</option>
									{#each models as m (m)}<option value={m}>{m}</option>{/each}
								</select>
							{:else}
								<input
									class="input mono"
									bind:value={picks[u].model}
									disabled={!picks[u].provider_id}
									placeholder={t('admin.providers.use.model_placeholder')}
									autocomplete="off"
									spellcheck="false"
								/>
							{/if}
						</label>
					</div>
				</fieldset>
				{#if useFailure[u]}
					<Callout kind="err" title={t('common.not_saved')}><span dir="auto">{useFailure[u]}</span></Callout>
				{/if}
				<div class="actions">
					<button
						class="btn"
						type="button"
						disabled={!canWrite || usesBusy !== null || !useDirty(data, u)}
						title={canWrite ? '' : t(ROLE_HINT)}
						onclick={() => bind(u)}
					>
						{usesBusy === u ? t('admin.providers.saving') : t('admin.providers.use.save', { use: useName })}
					</button>
				</div>
			</section>
		{/each}
	</Card>

	<Card title={t('admin.providers.platform.title')} sub={t('admin.providers.platform.sub')}>
		{#snippet actions()}
			{#if canEditPlatform}
				<button class="btn sm" type="button" onclick={editPlatform}>{t('common.edit')}</button>
			{/if}
		{/snippet}
		{#if data.platform_default.configured}
			<div class="tbl-wrap">
				<table class="tbl stack-phone" aria-label={t('admin.providers.platform.table_aria')}>
					<tbody>
						<tr>
							<th>{t('common.base_url')}</th><td class="mono" data-label="" dir="auto">
								{data.platform_default.base_url}
							</td>
						</tr>
						<tr>
							<th>{t('common.model')}</th><td class="mono" data-label="" dir="auto">
								{data.platform_default.model}
							</td>
						</tr>
						<tr>
							<th>{t('admin.providers.llm.col.token')}</th>
							<td data-label="">
								{data.platform_default.has_token
									? t('admin.providers.llm.token.set')
									: t('admin.providers.llm.token.not_set')}
								{#if data.platform_default.secret_fpr}
									<span class="muted mono"> · {data.platform_default.secret_fpr}</span>
								{/if}
								{#if data.platform_default.secret_updated_at}
									<div class="muted">
										{t('admin.providers.llm.rotated', {
											when: stamp(data.platform_default.secret_updated_at),
										})}
									</div>
								{/if}
							</td>
						</tr>
						<tr>
							<th>{t('admin.providers.col.updated')}</th>
							<td data-label="">
								{data.platform_default.updated_at
									? stamp(data.platform_default.updated_at)
									: '—'}{#if data.platform_default.updated_by}
									· <span dir="auto">{data.platform_default.updated_by}</span>{/if}
							</td>
						</tr>
					</tbody>
				</table>
			</div>
		{:else}
			<div class="empty">
				{t('admin.providers.platform.none_before')} <span class="mono">qualify</span>
				{t('admin.providers.platform.none_after')}
			</div>
		{/if}
		{#if pdOpen}
			{#if pdStale}<p class="muted" role="status">{pdStale}</p>{/if}
			<fieldset class="llm-fields" disabled={pdBusy}>
				<div class="form-grid">
					<label class="field">
						<span class="label">{t('common.base_url')}</span><input
							class="input mono"
							bind:value={pdDraft.base_url}
							placeholder="http://llm-gateway:8000/v1"
							autocomplete="off"
							spellcheck="false"
						/><span class="muted">
							{t('admin.providers.platform.in_cluster')}
						</span>
					</label>
					<label class="field">
						<span class="label">{t('common.model')}</span><input
							class="input mono"
							bind:value={pdDraft.model}
						/>
					</label>
					<label class="field">
						<span class="label">{t('admin.providers.llm.col.token')}</span><input
							class="input mono"
							type="password"
							bind:value={pdDraft.token}
							disabled={pdDraft.clear}
							placeholder={data.platform_default.has_token
								? t('admin.providers.placeholder.key_stored')
								: t('admin.providers.platform.token_optional')}
							autocomplete="new-password"
							spellcheck="false"
						/>
						{#if data.platform_default.has_token}
							<span>
								<label class="toggle">
									<input type="checkbox" bind:checked={pdDraft.clear} />
									{t('admin.providers.platform.remove_token')}
								</label>
							</span>
						{/if}
					</label>
				</div>
			</fieldset>
			<div class="actions">
				<button class="btn" type="button" disabled={pdBusy} onclick={() => (pdOpen = false)}>
					{t('common.cancel')}
				</button>
				<button class="btn primary" type="button" disabled={pdBusy} onclick={savePlatform}>
					{pdBusy ? t('admin.providers.saving') : t('admin.providers.platform.save')}
				</button>
			</div>
		{/if}
		{#if pdFailure}
			<Callout kind="err" title={t('common.not_saved')}><span dir="auto">{pdFailure}</span></Callout>
		{/if}
	</Card>

	{#if RESEARCH_ENABLED}
		<Card title={t('admin.providers.external.title')} sub={t('admin.providers.external.sub')}>
			<label class="toggle">
				<input
					type="checkbox"
					aria-label={t('admin.providers.external.aria')}
					checked={data.external_llm_allowed}
					disabled={!canWrite || externalBusy}
					title={canWrite ? '' : t(ROLE_HINT)}
					onchange={(e) => setExternal(e.currentTarget.checked)}
				/>
				{t('admin.providers.external.label')}
			</label>
			<p class="muted">
				{t('admin.providers.external.off_by_default')} <span class="mono">research</span>
				{t('admin.providers.external.or')} <span class="mono">research_write</span>
				{t('admin.providers.external.fails_with')}
				<span class="mono">external_llm_not_allowed</span>{t('admin.providers.external.never_falls_back')}
			</p>
			{#if externalFailure}
				<Callout kind="err" title={t('common.not_saved')}><span dir="auto">{externalFailure}</span></Callout>
			{/if}
		</Card>
	{/if}
{/if}

<Drawer bind:open title={editing ? editing.name : t('admin.providers.drawer.add_title')} {dirty}>
	{#if !canWrite}
		<Callout kind="info" title={t('admin.providers.read_only')}>
			{t('admin.providers.read_only_body')}
		</Callout>
	{/if}
	<fieldset class="llm-fields" disabled={!canWrite || busy}>
		<div class="form-grid">
			<label class="field">
				<span class="label">{t('common.name')}</span><input
					class="input"
					bind:value={draft.name}
					{...faultAttrs('name')}
					autocomplete="off"
				/>{#if fieldMsg('name')}<span class="field-err" id="llm-err-name">{fieldMsg('name')}</span>{/if}
			</label>
			<label class="field">
				<span class="label">{t('admin.providers.field.kind')}</span>
				<select class="input" bind:value={draft.kind} {...faultAttrs('kind')}>
					{#each LLM_KINDS as k (k)}<option value={k}>{kindLabel(k)}</option>{/each}
				</select>{#if fieldMsg('kind')}<span class="field-err" id="llm-err-kind">
						{fieldMsg('kind')}
					</span>{/if}
			</label>
			<label class="field">
				<span class="label">{t('common.base_url')}</span><input
					class="input mono"
					bind:value={draft.base_url}
					{...faultAttrs('base_url')}
					placeholder={draft.kind === 'laya' ? 'https://laya.example.eu' : 'https://llm.example.eu/v1'}
					autocomplete="off"
					spellcheck="false"
				/>{#if fieldMsg('base_url')}<span class="field-err" id="llm-err-base_url">
						{fieldMsg('base_url')}
					</span>{/if}
			</label>
			<label class="field">
				<span class="label">{t('admin.providers.field.models')}</span><input
					class="input mono"
					bind:value={draft.models}
					{...faultAttrs('models')}
					placeholder="jev-latest, local-llm"
					autocomplete="off"
					spellcheck="false"
				/>{#if fieldMsg('models')}<span class="field-err" id="llm-err-models">
						{fieldMsg('models')}
					</span>{/if}<span class="muted">
					{t('admin.providers.models_help')}
				</span>
			</label>
			<label class="field">
				<span class="label">{t('admin.providers.llm.col.token')}</span><input
					class="input mono"
					type="password"
					bind:value={draft.token}
					disabled={draft.clearToken}
					placeholder={editing?.has_token
						? t('admin.providers.placeholder.key_stored')
						: draft.kind === 'laya'
							? t('admin.providers.placeholder.token_laya')
							: t('admin.providers.placeholder.token_optional')}
					autocomplete="new-password"
					spellcheck="false"
				/>
				{#if editing?.has_token}
					<span class="row">
						{#if draft.clearToken}
							<span class="muted">{t('admin.providers.token.removed_on_save')}</span>
							<button class="btn sm" type="button" onclick={() => (draft.clearToken = false)}>
								{t('admin.providers.keep_token')}
							</button>
						{:else}
							<button
								class="btn sm"
								type="button"
								onclick={() => {
									draft.clearToken = true;
									draft.token = '';
								}}
							>
								{t('admin.providers.clear_token')}
							</button>
						{/if}
					</span>
				{/if}
			</label>
		</div>
		<div class="llm-form-test">
			<button
				class="btn sm"
				type="button"
				disabled={!canWrite || formTesting}
				title={canWrite ? t('admin.providers.form.test_title') : t(ROLE_HINT)}
				onclick={testForm}
			>
				{formTesting ? t('admin.providers.llm.testing') : t('admin.providers.llm.col.test')}
			</button>
			<span class="muted">{t('admin.providers.form.test_note')}</span>
			{#if formTest}
				<div class="llm-test" role="status" aria-label={t('admin.providers.form.test_result_aria')}>
					{#if 'ok' in formTest}
						<Status word={formTest.ok ? 'ok' : 'err'} label={testLine(formTest, t)} />
						{#if formTest.models.length}<span class="muted mono">
								{formTest.models.join(', ')}
							</span>{:else}<span class="muted">
								{t('admin.providers.form.no_models')}
							</span>{/if}
					{:else}
						<Status word="err" label={formTest.error} />
					{/if}
				</div>
			{/if}
		</div>
		<fieldset class="llm-use-for">
			<legend class="label">{t('admin.providers.use_for')}</legend>
			{#each formUses as u (u)}
				{@const fm = formModels(u)}
				<label class="toggle">
					<input type="checkbox" bind:checked={useFor[u].on} />
					{t(USE_RULES[u].useForKey)}
				</label>
				{#if useFor[u].on}
					<label class="field">
						<span class="label">
							{t('admin.providers.use.model_label', {
								use: t(USE_RULES[u].labelKey),
							})}
						</span>
						{#if fm.choices}
							<select class="input mono" bind:value={useFor[u].model}>
								<option value="">{t('admin.providers.use.choose_model')}</option>
								{#each fm.choices as m (m)}<option value={m}>{m}</option>{/each}
							</select>
						{:else}
							<input
								class="input mono"
								bind:value={useFor[u].model}
								list={fm.suggestions.length ? `llm-model-suggestions-${u}` : undefined}
								placeholder={fm.suggestions.length
									? t('admin.providers.form.model_placeholder', {
											model: LAYA_MODEL_SUGGESTIONS[0]!,
										})
									: t('admin.providers.form.model_test_placeholder')}
								autocomplete="off"
								spellcheck="false"
							/>
							<datalist id={`llm-model-suggestions-${u}`}>
								{#each fm.suggestions as m (m)}<option value={m}></option>{/each}
							</datalist>
						{/if}
					</label>
					<span class="muted">
						{t('admin.providers.form.saved_with_use', {
							purpose: t(USE_RULES[u].purposeKey),
						})}
					</span>
				{:else if data && editing && bindingOf(data, u).provider_id === editing.id}
					<span class="muted">
						{t('admin.providers.form.saving_unbinds', { use: u })}
					</span>
				{/if}
			{/each}
		</fieldset>
	</fieldset>
	{#if editing && data}
		<p class="muted">
			{t('admin.providers.form.used_by', {
				uses:
					usesOf(data, editing.id)
						.map((u) => t(USE_RULES[u].labelKey))
						.join(', ') || t('admin.providers.form.nothing'),
			})}
		</p>
	{/if}
	{#if failure}
		<Callout kind="err" title={t('common.not_saved')}><span dir="auto">{failure}</span></Callout>
	{/if}
	{#if confirmDelete && editing}
		<div class="callout err" role="alertdialog" aria-label={t('admin.providers.confirm.delete_aria')}>
			<strong>{t('admin.providers.confirm.delete', { name: editing.name })}</strong>
			<span>{t('admin.providers.confirm.delete_body')}</span>
			<div class="actions">
				<button class="btn" type="button" onclick={() => (confirmDelete = false)}>
					{t('admin.providers.keep')}
				</button>
				<button class="btn danger" type="button" disabled={busy} onclick={remove}>
					{t('common.delete')}
				</button>
			</div>
		</div>
	{/if}
	<div class="actions">
		{#if editing}
			<button
				class="btn"
				type="button"
				disabled={!canWrite || busy}
				title={canWrite ? '' : t(ROLE_HINT)}
				onclick={() => (confirmDelete = true)}
			>
				{t('admin.providers.delete_provider')}
			</button>
		{/if}
		<button
			class="btn primary"
			type="button"
			disabled={!canWrite || busy}
			title={canWrite ? '' : t(ROLE_HINT)}
			onclick={save}
		>
			{busy ? t('admin.providers.saving') : t('common.save')}
		</button>
	</div>
</Drawer>

<style>
	.llm-fields {
		border: 0;
		padding: 0;
		margin: 0;
		min-width: 0;
	}
	.field-err {
		color: var(--err);
		font-size: 12px;
	}
	.llm-test {
		display: flex;
		flex-direction: column;
		gap: 2px;
		margin-top: 4px;
		font-size: 12px;
	}
	.llm-use + .llm-use {
		border-top: 1px solid var(--line);
		margin-top: 12px;
		padding-top: 12px;
	}
	.llm-form-test {
		display: flex;
		gap: 8px;
		align-items: center;
		flex-wrap: wrap;
		margin-top: 12px;
	}
	.llm-form-test .llm-test {
		flex-basis: 100%;
	}
	.llm-use-for {
		border: 1px solid var(--line-2);
		border-radius: var(--r);
		padding: 8px 12px;
		margin: 12px 0 0;
		display: grid;
		gap: 8px;
	}
	.toggle {
		display: inline-flex;
		gap: 6px;
		align-items: center;
	}
	.llm-unbound {
		display: flex;
		gap: 8px;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		margin: 8px 0;
	}
	.llm-use-head {
		display: flex;
		gap: 8px;
		align-items: center;
		flex-wrap: wrap;
	}
</style>
