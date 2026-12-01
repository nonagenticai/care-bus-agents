<script lang="ts">
	import { api } from '$lib/app.svelte';
	import { ApiError } from '$lib/api/client';
	import { session } from '$lib/auth/session.svelte';
	import { Resource } from '$lib/load.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import { toast } from '$lib/ui/toaster.svelte';
	import {
		CHECKING_TEXT,
		classifyWriteError,
		compareProvider,
		compareRemoved,
		reconcile,
		reconcileText,
		type Comparison,
		type Reconciliation,
	} from '$lib/write-outcome';
	import ReconcileStatus from '$lib/ui/ReconcileStatus.svelte';
	import {
		PROBE_CAVEAT_KEY,
		TEMPERATURE_RANGE,
		draftFor,
		errorField,
		keyRequired,
		ruleFor,
		sourceLabel,
		toProviderInput,
		validateDraft,
		type CapabilityRule,
		type ProviderCapability,
		type ProviderDraft,
		type ProviderView,
		type ProviderSlots,
	} from '$lib/api/providers';
	import Card from '$lib/ui/Card.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import Callout from '$lib/ui/Callout.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import LlmProviders from './LlmProviders.svelte';

	const providers = new Resource<ProviderSlots>(
		() => api().providerSlots(),
		(d) => d.capabilities.length === 0,
	);
	providers.refresh();
	const data = $derived(providers.value.state === 'ok' ? providers.value.data : null);
	const canWrite = $derived(session.can('tenant_admin'));

	let open = $state(false);
	let cap = $state<ProviderCapability | null>(null);
	let draft = $state<ProviderDraft | null>(null);
	let busy = $state(false);
	let baseline = $state('');
	const dirty = $derived(!!draft && JSON.stringify(draft) !== baseline);
	let touched = $state(false);
	/** The owner's refusal: shown next to its field when it names one, else above the actions. */
	let failure = $state<{ code: string; message: string } | null>(null);
	let confirmRemove = $state(false);
	/** The re-read after a write whose answer was lost, and how to judge it (Check again reuses it). */
	let check = $state<Reconciliation | null>(null);
	let pending: { capability: string; compare: (v: ProviderView | null) => Comparison } | null = null;

	const rule = $derived(cap ? ruleFor(cap.capability, cap.owner) : null);
	const errors = $derived(cap && draft ? validateDraft(cap, draft, t) : {});
	const failField = $derived(failure ? errorField(failure.code) : null);
	const fieldMsg = (f: keyof ProviderDraft) =>
		failField === f ? failure!.message : touched ? (errors[f] ?? '') : '';
	/** aria wiring for a field with a message, so it is announced with the input. */
	const faultAttrs = (f: keyof ProviderDraft) =>
		fieldMsg(f) ? { 'aria-invalid': 'true' as const, 'aria-describedby': `pv-err-${f}` } : {};
	/** The capability's name: the catalog's, else its raw value (a capability the page has no rule for). */
	const labelOf = (c: ProviderCapability) => {
		const r = ruleFor(c.capability, c.owner);
		return r.labelKey ? t(r.labelKey) : c.capability;
	};
	const purposeOf = (r: CapabilityRule) => t(r.purposeKey, r.purposeVars);

	function edit(c: ProviderCapability) {
		if (!c.available) return;
		cap = c;
		draft = draftFor(c);
		baseline = JSON.stringify(draft);
		touched = false;
		failure = null;
		confirmRemove = false;
		check = null;
		pending = null;
		open = true;
	}

	function apply(next: ProviderSlots) {
		providers.value = { state: 'ok', data: next };
		const fresh = next.capabilities.find((c) => c.capability === cap?.capability);
		if (fresh) cap = fresh;
	}

	async function run(
		action: () => Promise<ProviderSlots>,
		okMsg: string,
		compare: (v: ProviderView | null) => Comparison,
	) {
		if (busy || !canWrite || !cap) return;
		busy = true;
		failure = null;
		check = null;
		const capability = cap.capability;
		try {
			apply(await action());
			toast(okMsg);
			open = false;
		} catch (e) {
			if (classifyWriteError(e) === 'uncertain') {
				// No answer came back: re-read and compare instead of guessing. Never resubmits.
				toast(CHECKING_TEXT, 'err');
				pending = { capability, compare };
				busy = false;
				await verify();
				return;
			}
			if (e instanceof ApiError && e.status === 403)
				failure = { code: 'forbidden', message: t('admin.providers.failure.forbidden') };
			else if (e instanceof ApiError) failure = { code: e.code, message: e.message };
			else failure = { code: 'error', message: (e as Error).message };
		} finally {
			busy = false;
		}
	}

	/** After a lost answer: re-read the providers and compare this capability with what was sent. */
	async function verify() {
		const p = pending;
		if (!p || busy) return;
		busy = true;
		check = { kind: 'checking' };
		const fresh: { v: ProviderSlots | null } = { v: null };
		const res = await reconcile(async () => {
			fresh.v = await api().providerSlots();
			const c = fresh.v.capabilities.find((x) => x.capability === p.capability);
			// An owner that cannot be asked proves nothing either way.
			if (!c?.available) throw new Error('owner unavailable');
			return c.source === 'tenant' ? c.provider : null;
		}, p.compare);
		busy = false;
		if (pending !== p) return;
		check = res;
		if (fresh.v) apply(fresh.v);
		if (res.kind === 'confirmed') {
			// The drawer closes, so the result goes to the toast.
			check = null;
			toast(reconcileText(res));
			pending = null;
			open = false;
		}
	}

	function save() {
		if (!cap || !draft) return;
		touched = true;
		if (Object.keys(errors).length > 0) return;
		const c = cap;
		const input = toProviderInput(c, draft);
		run(
			() => api().saveProviderSlot(c.capability, input),
			t('admin.providers.registered', { provider: labelOf(c) }),
			(v) => compareProvider(input, v),
		);
	}

	function remove() {
		if (!cap) return;
		const c = cap;
		run(
			() => api().removeProviderSlot(c.capability),
			t('admin.providers.removed', { provider: labelOf(c) }),
			compareRemoved,
		);
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('admin.providers.title')}</h1>
		<p>{t('admin.providers.intro')}</p>
	</div>
</header>

<LlmProviders />

<header class="page-head">
	<div>
		<h2>{t('admin.providers.slots.title')}</h2>
		<p>{t('admin.providers.slots.intro')}</p>
	</div>
</header>
<Freshness resource={providers} />

{#if providers.value.state === 'loading'}
	<p class="muted">{t('common.loading')}</p>
{:else if providers.value.state === 'unavailable'}
	<Unavailable reason={providers.value.reason} retry={() => providers.refresh()} />
{:else if providers.value.state === 'empty'}
	<div class="empty">{t('admin.providers.empty')}</div>
{:else if data}
	{#each data.services.filter((s) => s.status !== 'ok') as s}
		<Callout
			kind="err"
			title={s.status === 'unconfigured'
				? t('admin.providers.service.unconfigured', { service: s.name })
				: t('admin.providers.service.unavailable', { service: s.name })}
		>
			{t('admin.providers.service.body')}
		</Callout>
	{/each}
	<Card cls="flush">
		<div class="tbl-wrap">
			<table class="tbl clickable stack-phone">
				<thead>
					<tr>
						<th>{t('admin.providers.col.capability')}</th>
						<th>{t('admin.providers.col.service')}</th>
						<th>{t('admin.providers.col.source')}</th>
						<th>{t('admin.providers.col.model')}</th>
						<th>{t('admin.providers.col.endpoint')}</th>
						<th>{t('admin.providers.col.key')}</th>
						<th>{t('admin.providers.col.updated')}</th>
					</tr>
				</thead>
				<tbody>
					{#each data.capabilities as c (c.capability)}
						{@const st = sourceLabel(c, t)}
						<tr>
							<td data-label={t('admin.providers.col.capability')}>
								<button class="table-action" onclick={() => edit(c)}>{labelOf(c)}</button>
							</td>
							<td class="mono" data-label={t('admin.providers.col.service')} dir="auto">{c.owner}</td>
							<td data-label={t('admin.providers.col.source')}>
								<Status word={st.word} label={st.label} />
							</td>
							<td class="mono" data-label={t('admin.providers.col.model')} dir="auto">
								{#if c.provider}{c.provider.dialect} · {c.provider.model}{#if c.provider.dims != null}
										· {c.provider.dims}d{/if}
								{:else if c.default}{c.default.dialect} · {c.default.model}{#if c.default.dims != null}
										· {c.default.dims}d{/if}
								{:else}—{/if}
							</td>
							<td class="mono" data-label={t('admin.providers.col.endpoint')} dir="auto">
								{c.provider?.base_url ?? '—'}
							</td>
							<td data-label={t('admin.providers.col.key')}>
								{c.provider
									? c.provider.has_api_key
										? t('admin.providers.key.stored')
										: t('admin.providers.key.none')
									: '—'}
							</td>
							<td data-label={t('admin.providers.col.updated')}>
								{c.provider?.updated_at ? c.provider.updated_at.slice(0, 16).replace('T', ' ') : '—'}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
	<p class="muted">{t(PROBE_CAVEAT_KEY)}</p>
{/if}

<Drawer bind:open title={cap ? labelOf(cap) : ''} wide {dirty}>
	{#if cap && draft && rule}
		<p class="muted">{purposeOf(rule)}</p>
		{#if cap.source === 'default' && cap.default}
			<Callout kind="info" title={t('admin.providers.default.using')}>
				{t('admin.providers.default.using_body', {
					dialect: cap.default.dialect,
					model: cap.default.model,
				})}
			</Callout>
		{/if}
		<Callout kind="info" title={t('admin.providers.before_saving')}>{t(PROBE_CAVEAT_KEY)}</Callout>
		{#if !canWrite}
			<Callout kind="info" title={t('admin.providers.read_only')}>
				{t('admin.providers.read_only_body')}
			</Callout>
		{/if}
		<fieldset class="pv-fields" disabled={!canWrite || busy}>
			<div class="form-grid">
				<label class="field">
					<span class="label">{t('common.base_url')}</span><input
						class="input mono"
						bind:value={draft.base_url}
						{...faultAttrs('base_url')}
						placeholder="https://api.example.eu/v1"
						autocomplete="off"
						spellcheck="false"
					/>{#if fieldMsg('base_url')}<span class="field-err" id="pv-err-base_url">
							{fieldMsg('base_url')}
						</span>{/if}
				</label>
				<label class="field">
					<span class="label">{t('admin.providers.field.dialect')}</span>
					<select class="input" bind:value={draft.dialect} {...faultAttrs('dialect')}>
						{#each rule.dialects as d}<option>{d}</option>{/each}
					</select>{#if fieldMsg('dialect')}<span class="field-err" id="pv-err-dialect">
							{fieldMsg('dialect')}
						</span>{/if}
				</label>
				<label class="field">
					<span class="label">{t('common.model')}</span><input
						class="input mono"
						bind:value={draft.model}
						{...faultAttrs('model')}
					/>{#if fieldMsg('model')}<span class="field-err" id="pv-err-model">{fieldMsg('model')}</span>{/if}
				</label>
				<label class="field">
					<span class="label">{t('admin.providers.field.model_id')}</span><input
						class="input mono"
						bind:value={draft.model_id}
						placeholder={t('admin.providers.placeholder.model_id')}
					/>
				</label>
				{#if rule.dims !== null}
					<label class="field">
						<span class="label">{t('admin.providers.field.dimensions')}</span><input
							class="input"
							type="number"
							bind:value={draft.dims}
							{...faultAttrs('dims')}
						/>{#if fieldMsg('dims')}<span class="field-err" id="pv-err-dims">{fieldMsg('dims')}</span>{/if}
					</label>
				{/if}
				<label class="field">
					<span class="label">{t('admin.providers.field.regions')}</span><input
						class="input"
						bind:value={draft.regions}
						{...faultAttrs('regions')}
						placeholder="eu"
					/>{#if fieldMsg('regions')}<span class="field-err" id="pv-err-regions">
							{fieldMsg('regions')}
						</span>{/if}
				</label>
				<label class="field">
					<span class="label">
						{t('admin.providers.field.timeout', { max: rule.maxTimeoutMs })}
					</span><input
						class="input"
						type="number"
						min="1"
						max={rule.maxTimeoutMs}
						bind:value={draft.timeout_ms}
						{...faultAttrs('timeout_ms')}
					/>{#if fieldMsg('timeout_ms')}<span class="field-err" id="pv-err-timeout_ms">
							{fieldMsg('timeout_ms')}
						</span>{/if}
				</label>
				<label class="field">
					<span class="label">
						{t('admin.providers.field.concurrency', { max: rule.maxConcurrency })}
					</span><input
						class="input"
						type="number"
						min="1"
						max={rule.maxConcurrency}
						bind:value={draft.concurrency}
						{...faultAttrs('concurrency')}
					/>{#if fieldMsg('concurrency')}<span class="field-err" id="pv-err-concurrency">
							{fieldMsg('concurrency')}
						</span>{/if}
				</label>
				{#if rule.chatSettings}
					<label class="field">
						<span class="label">{t('admin.providers.field.thinking')}</span>
						<span>
							<input
								type="checkbox"
								checked={draft.thinking ?? false}
								onchange={(e) => draft && (draft.thinking = e.currentTarget.checked)}
							/>
							{draft.thinking === null
								? t('admin.providers.thinking.unset')
								: draft.thinking
									? t('admin.providers.thinking.on')
									: t('admin.providers.thinking.off')}
						</span>
					</label>
					<label class="field">
						<span class="label">
							{t('admin.providers.field.temperature', {
								min: TEMPERATURE_RANGE.min,
								max: TEMPERATURE_RANGE.max,
							})}
						</span><input
							class="input"
							type="number"
							step="0.1"
							min={TEMPERATURE_RANGE.min}
							max={TEMPERATURE_RANGE.max}
							bind:value={draft.temperature}
							{...faultAttrs('temperature')}
							placeholder={t('admin.providers.placeholder.provider_default')}
						/>{#if fieldMsg('temperature')}<span class="field-err" id="pv-err-temperature">
								{fieldMsg('temperature')}
							</span>{/if}
					</label>
				{/if}
				<label class="field">
					<span class="label">{t('admin.providers.field.zdr')}</span>
					<span>
						<input type="checkbox" bind:checked={draft.zdr} {...faultAttrs('zdr')} />
						{t('admin.providers.zdr.body')}
					</span>{#if fieldMsg('zdr')}<span class="field-err" id="pv-err-zdr">{fieldMsg('zdr')}</span>{/if}
				</label>
				<label class="field">
					<span class="label">{t('admin.providers.field.api_key')}</span><input
						class="input mono"
						type="password"
						bind:value={draft.api_key}
						{...faultAttrs('api_key')}
						placeholder={keyRequired(cap, draft)
							? t('admin.providers.placeholder.key_required')
							: t('admin.providers.placeholder.key_stored')}
						autocomplete="new-password"
						spellcheck="false"
					/>{#if fieldMsg('api_key')}<span class="field-err" id="pv-err-api_key">
							{fieldMsg('api_key')}
						</span>{/if}
				</label>
			</div>
		</fieldset>
		{#if failure && !failField}
			<Callout kind="err" title={t('common.not_saved')}>
				<span dir="auto">{failure.message}</span> ({failure.code})
			</Callout>
		{/if}
		<ReconcileStatus result={check} retry={verify} />
		{#if confirmRemove}
			<div class="callout err" role="alertdialog" aria-label={t('admin.providers.remove_aria')}>
				<strong>{t('admin.providers.confirm.remove', { provider: labelOf(cap) })}</strong>
				<span>
					{t('admin.providers.confirm.remove_body', {
						owner: cap.owner,
						fallback: cap.default
							? t('admin.providers.confirm.default_applies')
							: t('admin.providers.confirm.nothing_serves'),
					})}
				</span>
				<div class="actions">
					<button class="btn" type="button" onclick={() => (confirmRemove = false)}>
						{t('admin.providers.keep')}
					</button>
					<button class="btn danger" type="button" disabled={busy} onclick={remove}>
						{t('common.remove')}
					</button>
				</div>
			</div>
		{/if}
		<div class="actions">
			{#if cap.source === 'tenant'}
				<button
					class="btn"
					type="button"
					disabled={!canWrite || busy}
					title={canWrite ? '' : t('admin.providers.needs_admin')}
					onclick={() => (confirmRemove = true)}
				>
					{t('admin.providers.remove_registration')}
				</button>
			{/if}
			<button
				class="btn primary"
				type="button"
				disabled={!canWrite || busy}
				title={canWrite ? '' : t('admin.providers.needs_admin')}
				onclick={save}
			>
				{busy ? t('admin.providers.saving_testing') : t('common.save')}
			</button>
		</div>
	{/if}
</Drawer>

<style>
	.pv-fields {
		border: 0;
		padding: 0;
		margin: 0;
		min-width: 0;
	}
	.field-err {
		color: var(--err);
		font-size: 12px;
	}
</style>
