<script lang="ts">
	import { untrack } from 'svelte';
	import { api } from '$lib/app.svelte';
	import { ApiError } from '$lib/api/client';
	import { t } from '$lib/i18n/locale.svelte';
	import { toast } from '$lib/ui/toaster.svelte';
	import { classifyWriteError } from '$lib/write-outcome';
	import {
		PROBE_STATE_KEYS,
		SOURCE_KEYS,
		hasModel,
		hasProvider,
		probeWord,
		serviceDraftFor,
		sourceWord,
		toServiceTestInput,
		toServiceWrite,
		tokenRequired,
		validateServiceDraft,
		type ServiceDefinition,
		type ServiceDraft,
		type ServiceErrors,
		type ServiceFieldErrorKey,
		type ServiceProbeOut,
		type ServiceView,
	} from '$lib/api/services';
	import Status from '$lib/ui/Status.svelte';

	let {
		service,
		def,
		canWrite,
		onChanged,
	}: {
		service: ServiceView;
		def: ServiceDefinition;
		canWrite: boolean;
		onChanged: (view: ServiceView) => void;
	} = $props();

	let draft = $state<ServiceDraft>(untrack(() => serviceDraftFor(def, service)));
	let touched = $state(false);
	let busy = $state<'test' | 'save' | 'clear' | null>(null);
	let rowError = $state('');
	let probe = $state<ServiceProbeOut | null>(null);
	let lastView: ServiceView | null = null;

	// A server-side change (save, clear, refresh) resets the editable row; local edits keep their draft.
	$effect(() => {
		const view = service;
		if (view === lastView) return;
		lastView = view;
		untrack(() => {
			draft = serviceDraftFor(def, view);
			touched = false;
			rowError = '';
			probe = null;
		});
	});

	const errors = $derived(validateServiceDraft(def, draft, service, true, t));
	const providerOptions = $derived(def.closedFieldValues.provider ?? []);
	const settingProps = $derived(Object.keys(def.settings));
	const disabled = $derived(!canWrite || busy !== null);

	const roleTitle = $derived(canWrite ? '' : t('admin.services.needs_admin'));

	function fieldMsg(field: ServiceFieldErrorKey): string {
		return touched ? (errors[field] ?? '') : '';
	}

	function firstError(errs: ServiceErrors): string {
		return Object.values(errs).find(Boolean) ?? '';
	}

	function fieldIssues(e: ApiError): string {
		const errors = (e.details as { errors?: unknown }).errors;
		if (!Array.isArray(errors)) return '';
		return errors
			.map((raw) => {
				const f = raw as { field?: unknown; detail?: unknown; code?: unknown };
				const field = typeof f.field === 'string' ? f.field : '';
				const detail = typeof f.detail === 'string' ? f.detail : '';
				const code = typeof f.code === 'string' ? f.code : '';
				if (field && detail) return `${field}: ${detail}`;
				return detail || code;
			})
			.filter(Boolean)
			.join('; ');
	}

	function errorText(e: unknown): string {
		if (e instanceof ApiError) {
			if (e.status === 403) return t('admin.services.err.forbidden');
			const issues = fieldIssues(e);
			if (issues) return issues;
			return `${e.message} (${e.code})`;
		}
		return (e as Error)?.message ?? String(e);
	}

	const tokenPlaceholder = $derived(
		service.token_present
			? t('admin.services.token.placeholder_stored')
			: tokenRequired(def)
				? t('admin.services.token.placeholder')
				: t('admin.services.token.placeholder_optional'),
	);

	function onFormatChange(value: string) {
		draft.api_format = value;
		if (def.defaultModel && value === def.defaultModelFormat && !draft.model.trim())
			draft.model = def.defaultModel;
	}

	async function test() {
		if (busy || !canWrite) return;
		rowError = '';
		const first = firstError(validateServiceDraft(def, draft, service, false, t));
		if (first) {
			rowError = first;
			return;
		}
		busy = 'test';
		try {
			probe = await api().testService(def.key, toServiceTestInput(def, draft, service));
		} catch (e) {
			probe = null;
			rowError = errorText(e);
		} finally {
			busy = null;
		}
	}

	async function save() {
		if (busy || !canWrite) return;
		touched = true;
		rowError = '';
		const first = firstError(errors);
		if (first) {
			rowError = first;
			return;
		}
		busy = 'save';
		const input = toServiceWrite(def, draft);
		try {
			const view = await api().saveService(def.key, input);
			onChanged(view);
			toast(t('admin.services.saved', { service: def.label }));
		} catch (e) {
			if (classifyWriteError(e) === 'uncertain') {
				rowError = t('common.write.uncertain');
				try {
					onChanged(await api().service(def.key));
				} catch {
					/* the page keeps the draft and the message */
				}
			} else {
				rowError = errorText(e);
			}
		} finally {
			busy = null;
		}
	}

	async function clear() {
		if (busy || !canWrite) return;
		rowError = '';
		busy = 'clear';
		try {
			const view = await api().deleteService(def.key);
			probe = null;
			onChanged(view);
			toast(t('admin.services.cleared', { service: def.label }));
		} catch (e) {
			rowError = errorText(e);
		} finally {
			busy = null;
		}
	}
</script>

<tr data-service={def.key}>
	<td data-label={t('admin.services.col.service')}>
		<strong>{def.label}</strong>
		<div class="muted mono" dir="auto">{def.key}</div>
	</td>
	<td data-label={t('admin.services.col.source')}>
		<Status word={sourceWord(service.source)} label={t(SOURCE_KEYS[service.source])} />
	</td>
	<td data-label={t('admin.services.col.provider')}>
		{#if hasProvider(def)}
			{#if providerOptions.length > 0}
				<select
					class="input"
					aria-label={t('admin.services.col.provider')}
					bind:value={draft.provider}
					{disabled}
				>
					<option value="">—</option>
					{#each providerOptions as option (option)}
						<option value={option}>{option}</option>
					{/each}
				</select>
			{:else}
				<input
					class="input mono"
					aria-label={t('admin.services.col.provider')}
					bind:value={draft.provider}
					placeholder={def.providerLabel ?? ''}
					{disabled}
					autocomplete="off"
					spellcheck="false"
				/>
			{/if}
			{#if fieldMsg('provider')}<span class="field-err">{fieldMsg('provider')}</span>{/if}
		{:else}
			<span class="muted">—</span>
		{/if}
	</td>
	<td data-label={t('admin.services.col.format')}>
		<select
			class="input mono"
			aria-label={t('admin.services.col.format')}
			value={draft.api_format}
			{disabled}
			onchange={(e) => onFormatChange(e.currentTarget.value)}
		>
			{#each def.formats as format (format)}
				<option value={format}>{format}</option>
			{/each}
		</select>
		{#if fieldMsg('api_format')}<span class="field-err">{fieldMsg('api_format')}</span>{/if}
	</td>
	<td data-label={t('admin.services.col.destination')}>
		<input
			class="input mono"
			aria-label={t('admin.services.col.destination')}
			bind:value={draft.destination_url}
			placeholder={t('admin.services.placeholder.url')}
			{disabled}
			autocomplete="off"
			spellcheck="false"
		/>
		{#if fieldMsg('destination_url')}<span class="field-err">{fieldMsg('destination_url')}</span>{/if}
	</td>
	<td data-label={t('admin.services.col.model')}>
		{#if hasModel(def)}
			<input
				class="input mono"
				aria-label={t('admin.services.col.model')}
				bind:value={draft.model}
				placeholder={t('admin.services.placeholder.model')}
				{disabled}
				autocomplete="off"
				spellcheck="false"
			/>
			{#if fieldMsg('model')}<span class="field-err">{fieldMsg('model')}</span>{/if}
		{:else}
			<span class="muted">—</span>
		{/if}
	</td>
	<td data-label={t('admin.services.col.settings')}>
		{#if settingProps.length > 0}
			<div class="svc-settings">
				{#each settingProps as prop (prop)}
					{const schema = $derived(def.settings[prop]!)}
					<label class="svc-setting">
						<span class="muted">{prop}</span>
						<input
							class="input"
							type={schema.type === 'integer' ? 'number' : 'text'}
							aria-label={prop}
							value={draft.settings[prop] ?? ''}
							{disabled}
							autocomplete="off"
							oninput={(e) => (draft.settings[prop] = e.currentTarget.value)}
						/>
					</label>
					{#if fieldMsg(`settings.${prop}`)}<span class="field-err">
							{fieldMsg(`settings.${prop}`)}
						</span>{/if}
				{/each}
			</div>
		{:else}
			<span class="muted">—</span>
		{/if}
	</td>
	<td data-label={t('admin.services.col.token')}>
		<div class="svc-token">
			<input
				class="input mono"
				type="password"
				aria-label={t('admin.services.col.token')}
				bind:value={draft.token}
				placeholder={tokenPlaceholder}
				disabled={disabled || draft.clearToken}
				autocomplete="new-password"
				spellcheck="false"
			/>
			<span class="muted">
				{service.token_present ? t('admin.services.token.stored') : t('admin.services.token.not_set')}
			</span>
			{#if service.token_present}
				<label class="toggle">
					<input
						type="checkbox"
						checked={draft.clearToken}
						{disabled}
						onchange={(e) => {
							draft.clearToken = e.currentTarget.checked;
							if (draft.clearToken) draft.token = '';
						}}
					/>
					{t('admin.services.token.clear_stored')}
				</label>
			{/if}
			{#if fieldMsg('token')}<span class="field-err">{fieldMsg('token')}</span>{/if}
		</div>
	</td>
	<td data-label={t('admin.services.col.probe')}>
		{#if probe}
			<div
				class="svc-probe"
				role="status"
				aria-label={t('admin.services.probe.aria', { service: def.label })}
			>
				<Status word={probeWord(probe.state)} label={t(PROBE_STATE_KEYS[probe.state])} />
				<span class="muted mono">{probe.source}</span>
				{#if probe.http_status != null}
					<span class="muted">{t('admin.services.probe.http', { status: probe.http_status })}</span>
				{/if}
				{#if probe.status_class}<span class="muted">{probe.status_class}</span>{/if}
				{#if probe.latency_ms != null}
					<span class="muted">{t('admin.services.probe.latency', { ms: probe.latency_ms })}</span>
				{/if}
				{#if probe.detail}<span class="muted" dir="auto">{probe.detail}</span>{/if}
			</div>
		{:else if !rowError}
			<span class="muted">—</span>
		{/if}
		{#if rowError}<div class="field-err" role="alert">{rowError}</div>{/if}
	</td>
	<td data-label={t('admin.services.col.actions')}>
		<div class="svc-actions">
			<button class="btn sm" type="button" {disabled} title={roleTitle} onclick={test}>
				{busy === 'test' ? t('admin.services.action.testing') : t('admin.services.action.test')}
			</button>
			<button class="btn primary sm" type="button" {disabled} title={roleTitle} onclick={save}>
				{busy === 'save' ? t('admin.services.action.saving') : t('common.save')}
			</button>
			<button
				class="btn sm"
				type="button"
				disabled={disabled || service.source !== 'tenant'}
				title={roleTitle}
				onclick={clear}
			>
				{busy === 'clear' ? t('admin.services.action.clearing') : t('admin.services.action.clear')}
			</button>
		</div>
	</td>
</tr>

<style>
	.field-err {
		color: var(--err);
		font-size: 12px;
	}
	.svc-settings,
	.svc-token {
		display: grid;
		gap: 4px;
	}
	.svc-setting {
		display: grid;
		gap: 2px;
	}
	.svc-probe {
		display: flex;
		flex-direction: column;
		gap: 2px;
		font-size: 12px;
	}
	.svc-actions {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		align-items: center;
	}
	.toggle {
		display: inline-flex;
		gap: 6px;
		align-items: center;
		font-size: 12px;
	}
</style>
