<script lang="ts">
	import Freshness from '$lib/ui/Freshness.svelte';
	import { api, guard, guardOutcome } from '$lib/app.svelte';
	import { toast } from '$lib/ui/toaster.svelte';
	import {
		CONNECTOR_FAULTS,
		compareConnector,
		faultyMappingRows,
		fieldFault,
		reconcile,
		reconcileText,
		type ConnectorFaultField,
		type FieldFault,
		type Reconciliation,
	} from '$lib/write-outcome';
	import { session } from '$lib/auth/session.svelte';
	import { Resource } from '$lib/load.svelte';
	import { fmt } from '$lib/format';
	import { looksLikeSecret } from '$lib/api/client';
	import { toConnectorInput } from './connector-form';
	import type { Connector, ConnectorInput, Paged } from '$lib/api/types';
	import Card from '$lib/ui/Card.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import Callout from '$lib/ui/Callout.svelte';
	import FilterInput from '$lib/ui/FilterInput.svelte';
	import SortTh from '$lib/ui/SortTh.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Loading from '$lib/ui/Loading.svelte';
	import ReconcileStatus from '$lib/ui/ReconcileStatus.svelte';
	import Chip from '$lib/ui/Chip.svelte';
	import { nextSort, sortRows, type SortState } from '$lib/sort';
	import { debounce } from '$lib/debounce';
	import { fmtValue } from '$lib/refinements';
	import { t } from '$lib/i18n/locale.svelte';

	const FAULT_FIELDS: ConnectorFaultField[] = [
		'base_url',
		'auth_type',
		'secret_ref',
		'timeout_ms',
		'mappings',
	];

	let filter = $state('');
	let search = $state('');
	const pushSearch = debounce(() => (search = filter.trim()), 300);
	$effect(() => {
		// Clearing the box applies at once; typing waits out the debounce.
		if (filter.trim() === '') search = '';
		else pushSearch();
	});
	const conns = new Resource<Paged<Connector>>(() => api().connectors(undefined, search || undefined));
	$effect(() => {
		// The API filters the list, so a new search reloads it.
		void search;
		conns.refresh();
	});
	let sort = $state<SortState | null>(null);
	const toggleSort = (key: string) => (sort = nextSort(sort, key));
	const rows = $derived(conns.value.state === 'ok' ? conns.value.data.items : []);
	const shown = $derived(
		sortRows(rows, sort, (c, key) => {
			switch (key) {
				case 'name':
					return c.name;
				case 'system':
					return c.system;
				case 'auth':
					return c.auth_type;
				case 'timeout':
					return c.timeout_ms;
				case 'health':
					return c.health;
				default:
					return null;
			}
		}),
	);
	const canWrite = $derived(session.can('tenant_admin'));
	function clearSearch() {
		filter = '';
		search = '';
	}
	let open = $state(false);
	let draft = $state<Connector | null>(null);
	/** The key a NEW connector is created with; kept out of `draft.id` so a failed create stays a create. */
	let newKey = $state('');
	let original = $state('');
	const dirty = $derived(draft !== null && JSON.stringify(toConnectorInput(draft)) !== original);
	let testMsg = $state('');
	let saving = $state(false);
	let testing = $state(false);
	/** The last refusal; shown next to its field when its code names one, else above the actions. */
	let fault = $state<FieldFault<ConnectorFaultField> | null>(null);
	const badRows = $derived(draft ? faultyMappingRows(fault, draft.mappings) : []);
	/** The re-read after a save whose answer was lost, and what that save sent (Check again compares with it). */
	let check = $state<Reconciliation | null>(null);
	let pending: { input: ConnectorInput; name: string } | null = null;
	const faultAttrs = (f: ConnectorFaultField) =>
		fault?.field === f ? { 'aria-invalid': 'true' as const, 'aria-describedby': `be-err-${f}` } : {};
	const rowAttrs = (i: number) =>
		badRows.includes(i) ? { 'aria-invalid': 'true' as const, 'aria-describedby': 'be-err-mappings' } : {};
	const secretError = $derived(
		draft?.secret_ref && looksLikeSecret(draft.secret_ref) ? t('jobs.backends.secret_looks_like_key') : '',
	);

	/** The release's (base) version of the open connector, read when it refines or is a base slot (plan 14). */
	let baseConn = $state<Connector | null>(null);
	let reverting = $state(false);
	async function loadBase(id: string) {
		try {
			const b = (await api().connectors('base')).items.find((x) => x.id === id) ?? null;
			if (draft?.id === id) baseConn = b;
		} catch {
			// Without the base side the drawer still edits; it just cannot show the base values.
		}
	}
	/** The base value of `f` when the open connector refines it and the value differs from the form's. */
	function baseHint(f: ConnectorFaultField): string | null {
		if (!draft?.overridden || !baseConn) return null;
		const b = baseConn[f];
		return JSON.stringify(b ?? null) === JSON.stringify(draft[f] ?? null) ? null : fmtValue(b, t);
	}
	/** Drop this tenant's refinement: the connector is the release's again. */
	async function revertToBase() {
		if (!draft || reverting || !canWrite) return;
		reverting = true;
		const id = draft.id;
		const name = draft.name;
		const ok = await guard(
			() => api().refine('revert', 'connector', { id }),
			() => t('jobs.backends.reverted', { name }),
			t('jobs.backends.not_reverted'),
		);
		reverting = false;
		if (ok) {
			open = false;
			await conns.refresh();
		}
	}

	/** A blank draft for POST /connectors; Save creates it because the input carries no id. */
	const blankConnector = (): Connector => ({
		id: '',
		name: '',
		system: '',
		base_url: '',
		auth_type: 'none',
		secret_ref: null,
		timeout_ms: 10000,
		rate_limit: null,
		health: 'unknown',
		health_checked_at: null,
		mappings: [],
		origin: 'tenant',
		overridden: false,
		hidden: false,
	});
	function add() {
		baseConn = null;
		newKey = '';
		draft = blankConnector();
		original = JSON.stringify(toConnectorInput(draft));
		testMsg = '';
		fault = null;
		check = null;
		pending = null;
		open = true;
	}
	function edit(c: Connector) {
		baseConn = null;
		if (c.overridden || c.origin === 'base') void loadBase(c.id);
		draft = structuredClone($state.snapshot(c));
		original = JSON.stringify(toConnectorInput(draft));
		testMsg = '';
		fault = null;
		check = null;
		pending = null;
		open = true;
	}
	// The test runs the SAVED connector (the API takes no body), so label it that way.
	async function test() {
		if (!draft || testing || saving || !canWrite) return;
		testing = true;
		testMsg = t('jobs.backends.testing');
		try {
			const r = await api().testConnector(draft.id);
			testMsg = `${r.ok ? t('jobs.backends.test_ok') : t('jobs.backends.test_failed')}${r.status != null ? t('jobs.backends.test_http', { status: r.status }) : ''}: ${r.detail} · ${fmt.ms(r.latency_ms)}`;
			await conns.refresh();
		} catch (e) {
			testMsg = t('jobs.backends.test_error', { message: (e as Error).message });
		} finally {
			testing = false;
		}
	}
	async function save() {
		if (!draft || saving || !canWrite || secretError) return;
		saving = true;
		fault = null;
		check = null;
		const name = draft.name;
		// A new connector POSTs with the key typed in the form; an existing one PUTs with its id.
		const create = !draft.id;
		const input = {
			...toConnectorInput($state.snapshot(draft) as Connector),
			...(create ? { id: newKey.trim() } : {}),
		};
		const r = await guardOutcome(
			() => (create ? api().createConnector(input) : api().saveConnector(input)),
			() => t('jobs.backends.saved', { name }),
			t('common.not_saved'),
			{ reconcile: true },
		);
		if (r.kind === 'ok') {
			saving = false;
			open = false;
			await conns.refresh();
		} else if (r.kind === 'rejected') {
			saving = false;
			fault = fieldFault(r.error, CONNECTOR_FAULTS, FAULT_FIELDS);
		} else {
			pending = { input, name };
			await verify();
		}
	}
	/** After a lost answer: re-read the connector and compare it with what was sent. Never resubmits. */
	async function verify() {
		const p = pending;
		if (!p) return;
		saving = true;
		check = { kind: 'checking' };
		// The API has no single-connector read in the client; the list carries the same row.
		const res = await reconcile(
			async () => (await api().connectors()).items.find((c) => c.id === p.input.id) ?? null,
			(stored) => compareConnector(p.input, stored),
		);
		saving = false;
		if (pending !== p) return;
		check = res;
		if (res.kind === 'confirmed') {
			// The drawer closes, so the result goes to the toast.
			check = null;
			toast(reconcileText(res));
			pending = null;
			open = false;
			await conns.refresh();
		}
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('jobs.backends.title')}</h1>
		<p>{t('jobs.backends.intro')}</p>
	</div>
	<div class="actions">
		<button
			class="btn primary"
			type="button"
			disabled={!canWrite}
			title={canWrite ? '' : t('jobs.backends.needs_admin')}
			onclick={add}
		>
			{t('jobs.backends.add')}
		</button>
	</div>
</header>
<Freshness resource={conns} />

{#if conns.value.state === 'loading'}
	<Loading />
{:else if conns.value.state === 'unavailable'}
	<Unavailable reason={conns.value.reason} retry={() => conns.refresh()} />
{:else if conns.value.state === 'empty' && !search}
	<div class="empty">
		{t('jobs.backends.none')}
		<button
			class="btn primary"
			type="button"
			disabled={!canWrite}
			title={canWrite ? '' : t('jobs.backends.needs_admin')}
			onclick={add}
		>
			{t('jobs.backends.add')}
		</button>
	</div>
{:else}
	<FilterInput
		bind:value={filter}
		label={t('jobs.backends.search_label')}
		placeholder={t('jobs.backends.search_placeholder')}
	/>
	{#if conns.value.state === 'empty'}
		<div class="empty">
			{t('jobs.backends.no_match', { search })}
			<button class="btn" onclick={clearSearch}>{t('jobs.backends.clear_search')}</button>
		</div>
	{:else}
		<Card cls="flush">
			<div class="tbl-wrap">
				<table class="tbl clickable stack-phone">
					<thead>
						<tr>
							<SortTh key="name" label={t('jobs.backends.col.name')} {sort} onSort={toggleSort} />
							<SortTh key="system" label={t('jobs.backends.col.system')} {sort} onSort={toggleSort} />
							<th>{t('jobs.backends.col.base_url')}</th>
							<SortTh key="auth" label={t('jobs.backends.col.auth')} {sort} onSort={toggleSort} />
							<SortTh
								key="timeout"
								label={t('jobs.backends.col.timeout')}
								cls="r"
								{sort}
								onSort={toggleSort}
							/>
							<SortTh key="health" label={t('jobs.backends.col.health')} {sort} onSort={toggleSort} />
						</tr>
					</thead>
					<tbody>
						{#each shown as c}
							<tr>
								<td data-label={t('jobs.backends.col.name')}>
									<button type="button" class="table-action" onclick={() => edit(c)}>
										{c.name}
									</button>{#if c.overridden}
										<Chip
											text={t('jobs.backends.refined')}
											variant="accent"
											title={t('jobs.backends.refined_title')}
										/>{:else if c.origin === 'tenant'}
										<Chip
											text={t('jobs.backends.added')}
											variant="ok"
											title={t('jobs.backends.added_title')}
										/>{/if}
								</td>
								<td data-label={t('jobs.backends.col.system')}>{c.system}</td>
								<td class="mono" data-label={t('jobs.backends.col.base_url')}>{c.base_url}</td>
								<td data-label={t('jobs.backends.col.auth')}>{c.auth_type}</td>
								<td class="r" data-label={t('jobs.backends.col.timeout')}>{fmt.ms(c.timeout_ms)}</td>
								<td data-label={t('jobs.backends.col.health')}>
									<Status
										word={c.health}
										label={c.health === 'unknown'
											? t('jobs.backends.health.unknown')
											: c.health === 'ok'
												? t('jobs.backends.health.ok')
												: t('jobs.backends.health.down')}
									/>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</Card>
	{/if}
{/if}

<Drawer
	bind:open
	title={draft?.id ? draft.name || t('jobs.backends.connector') : t('jobs.backends.new_connector')}
	wide
	{dirty}
>
	{#if draft}
		{#if !canWrite}
			<Callout kind="info" title={t('jobs.backends.read_only')}>
				{t('jobs.backends.read_only_body')}
			</Callout>
		{/if}
		{#if draft.overridden}
			<Callout kind="info" title={t('jobs.backends.refined')}>
				{t('jobs.backends.refined_body')}
			</Callout>
		{:else if draft.origin === 'base'}
			<Callout kind="info" title={t('jobs.backends.from_release')}>
				{t('jobs.backends.from_release_body')}
			</Callout>
		{/if}
		<fieldset class="be-fields" disabled={!canWrite || saving}>
			<div class="form-grid">
				{#if !draft.id}
					<label class="field">
						<span class="label">{t('jobs.backends.key')}</span><input
							class="input mono"
							bind:value={newKey}
							placeholder="orders-api"
							autocomplete="off"
							spellcheck="false"
						/>
					</label>
				{/if}
				<label class="field">
					<span class="label">{t('jobs.backends.col.name')}</span><input
						class="input"
						bind:value={draft.name}
						autocomplete="off"
					/>
				</label>
				<label class="field">
					<span class="label">{t('jobs.backends.col.system')}</span><input
						class="input mono"
						bind:value={draft.system}
						placeholder="oms"
						autocomplete="off"
					/>
				</label>
				<label class="field">
					<span class="label">{t('jobs.backends.col.base_url')}</span><input
						class="input mono"
						bind:value={draft.base_url}
						{...faultAttrs('base_url')}
					/>{#if baseHint('base_url')}<span class="base-hint" data-testid="base-base_url">
							{t('jobs.backends.base_prefix')} <span class="mono">{baseHint('base_url')}</span>
						</span>{/if}{#if fault?.field === 'base_url'}<span
							class="field-err"
							dir="auto"
							id="be-err-base_url"
						>
							{fault.message}
						</span>{/if}
				</label>
				<label class="field">
					<span class="label">{t('jobs.backends.auth_type')}</span>
					<select class="input" bind:value={draft.auth_type} {...faultAttrs('auth_type')}>
						<option value="oauth2_client_credentials">{t('jobs.backends.auth.oauth2')}</option>
						<option value="api_key">{t('jobs.backends.auth.api_key')}</option>
						<option value="mtls_api_key">{t('jobs.backends.auth.mtls')}</option>
						<option value="none">{t('common.none')}</option>
					</select>{#if baseHint('auth_type')}<span class="base-hint" data-testid="base-auth_type">
							{t('jobs.backends.base_prefix')} <span class="mono">{baseHint('auth_type')}</span>
						</span>{/if}{#if fault?.field === 'auth_type'}<span
							class="field-err"
							dir="auto"
							id="be-err-auth_type"
						>
							{fault.message}
						</span>{/if}
				</label>
				<label class="field">
					<span class="label">{t('jobs.backends.secret_ref')}</span><input
						class="input mono"
						bind:value={draft.secret_ref}
						placeholder="carebus-demo/backends-token"
						autocomplete="off"
						spellcheck="false"
						{...faultAttrs('secret_ref')}
					/>{#if baseHint('secret_ref')}<span class="base-hint" data-testid="base-secret_ref">
							{t('jobs.backends.base_prefix')} <span class="mono">{baseHint('secret_ref')}</span>
						</span>{/if}{#if fault?.field === 'secret_ref'}<span
							class="field-err"
							dir="auto"
							id="be-err-secret_ref"
						>
							{fault.message}
						</span>{/if}
				</label>
				<label class="field">
					<span class="label">{t('jobs.backends.timeout')}</span><input
						class="input"
						type="number"
						min="100"
						bind:value={draft.timeout_ms}
						{...faultAttrs('timeout_ms')}
					/>{#if baseHint('timeout_ms')}<span class="base-hint" data-testid="base-timeout_ms">
							{t('jobs.backends.base_prefix')} <span class="mono">{baseHint('timeout_ms')}</span>
						</span>{/if}{#if fault?.field === 'timeout_ms'}<span
							class="field-err"
							dir="auto"
							id="be-err-timeout_ms"
						>
							{fault.message}
						</span>{/if}
				</label>
			</div>
			{#if secretError}<Callout kind="err" title={t('jobs.backends.secret_ref')}>{secretError}</Callout>{/if}
			<h3>{t('jobs.backends.field_mapping')}</h3>
			<div class="tbl-wrap">
				<table class="tbl dense stack-phone">
					<thead>
						<tr>
							<th>{t('jobs.backends.backend_field')}</th><th>{t('jobs.backends.ontology_attribute')}</th><th
								aria-label={t('jobs.backends.remove')}
							></th>
						</tr>
					</thead>
					<tbody>
						{#each draft.mappings as m, i}
							<tr>
								<td data-label={t('jobs.backends.backend_field')}>
									<input
										class="input mono"
										bind:value={m.backend_field}
										aria-label={t('jobs.backends.backend_field')}
										{...rowAttrs(i)}
									/>
								</td>
								<td data-label={t('jobs.backends.ontology_attribute')}>
									<input
										class="input mono"
										bind:value={m.attribute}
										aria-label={t('jobs.backends.ontology_attribute_aria')}
										placeholder="Order.order_id"
										{...rowAttrs(i)}
									/>
								</td>
								<td data-label="">
									<button
										class="btn sm"
										type="button"
										aria-label={t('jobs.backends.remove_mapping', {
											target: m.backend_field || i + 1,
										})}
										onclick={() => draft && (draft.mappings = draft.mappings.filter((_, j) => j !== i))}
									>
										{t('jobs.backends.remove')}
									</button>
								</td>
							</tr>
						{:else}
							<tr><td colspan="3" class="muted" data-label="">{t('jobs.backends.no_mappings')}</td></tr>
						{/each}
					</tbody>
				</table>
			</div>
			{#if fault?.field === 'mappings'}<span class="field-err" dir="auto" id="be-err-mappings">
					{fault.message}
				</span>{/if}
		</fieldset>
		{#if fault && !fault.field}
			<Callout kind="err" title={t('common.not_saved')}>{fault.message} ({fault.code})</Callout>
		{/if}
		<ReconcileStatus result={check} retry={verify} />
		{#if testMsg}<p class="mono" dir="auto">{testMsg}</p>{/if}
		<div class="actions">
			<button
				class="btn"
				type="button"
				disabled={!canWrite || saving || testing}
				title={canWrite ? '' : t('jobs.backends.needs_admin')}
				onclick={() => draft && (draft.mappings = [...draft.mappings, { backend_field: '', attribute: '' }])}
			>
				{t('jobs.backends.add_mapping')}
			</button>
			<button
				class="btn"
				type="button"
				disabled={!canWrite || saving || testing || !draft.id}
				title={!canWrite ? t('jobs.backends.needs_admin') : draft.id ? '' : t('jobs.backends.save_it_first')}
				onclick={test}
			>
				{t('jobs.backends.test_saved')}
			</button>
			{#if draft.overridden}
				<button
					class="btn"
					type="button"
					disabled={!canWrite || saving || reverting}
					title={canWrite ? t('jobs.backends.revert_title') : t('jobs.backends.needs_admin')}
					onclick={revertToBase}
				>
					{reverting ? t('jobs.backends.reverting') : t('jobs.backends.revert')}
				</button>
			{/if}
			<button
				class="btn primary"
				type="button"
				disabled={!canWrite || saving || secretError !== '' || (!draft.id && !newKey.trim())}
				title={!canWrite
					? t('jobs.backends.needs_admin')
					: secretError || (!draft.id && !newKey.trim() ? t('jobs.backends.give_key') : '')}
				onclick={save}
			>
				{saving ? t('jobs.backends.saving') : t('common.save')}
			</button>
		</div>
	{/if}
</Drawer>

<style>
	.base-hint {
		color: var(--muted);
		font-size: 12px;
	}
	.field-err {
		color: var(--err);
		font-size: 12px;
	}
	.be-fields {
		border: 0;
		padding: 0;
		margin: 0;
		min-width: 0;
		display: grid;
		gap: 12px;
	}
</style>
