<script lang="ts">
	import { tick } from 'svelte';
	import { api, guard, guardOutcome } from '$lib/app.svelte';
	import { toast } from '$lib/ui/toaster.svelte';
	import { compareSource, orNull, reconcile, reconcileText, type Reconciliation } from '$lib/write-outcome';
	import ReconcileStatus from '$lib/ui/ReconcileStatus.svelte';
	import { looksLikeSecret } from '$lib/api/client';
	import {
		attributeOptions,
		deleteMessage,
		draftDirty,
		draftErrors,
		draftOf,
		inputOf,
		leafStores,
		SOURCE_TYPES,
		structured,
		testErrorText,
		testPlan,
		WEBSITE_MODES,
	} from '$lib/sources';
	import type {
		ApiSample,
		ColumnPreview,
		OntologyEntity,
		Source,
		SourceDeleted,
		SourceInput,
		StoreNode,
	} from '$lib/api/types';
	import Callout from '$lib/ui/Callout.svelte';
	import JsonView from '$lib/ui/JsonView.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import MappingEditor from './MappingEditor.svelte';

	let {
		source,
		stores,
		entities,
		canWrite,
		onsaved,
		dirty = $bindable(false),
	}: {
		source: Source | null;
		stores: StoreNode[];
		entities: OntologyEntity[];
		canWrite: boolean;
		onsaved: (s: Source | null) => void;
		/** True while the form differs from the stored source (or from an empty form when adding). */
		dirty?: boolean;
	} = $props();

	let draft = $state(draftOf(null));
	let sample = $state<ApiSample | null>(null);
	let preview = $state<ColumnPreview | null>(null);
	let saving = $state(false);
	// The last previewed file, so ticking the header box re-reads it with the new setting.
	let previewed: File | null = null;
	let testing = $state(false);
	let testError = $state('');
	let blockedReasons = $state<string[]>([]);
	let confirmDelete = $state(false);
	let purge = $state(false);
	/** The re-read after a save whose answer was lost, and what that save sent (Check again compares with it). */
	let check = $state<Reconciliation | null>(null);
	let pending: { id: string | null; input: SourceInput } | null = null;
	$effect(() => {
		draft = draftOf(source);
		sample = null;
		preview = null;
		previewed = null;
		testError = '';
		blockedReasons = [];
		confirmDelete = false;
		purge = false;
		check = null;
		pending = null;
	});

	const errors = $derived(draftErrors(draft));
	$effect(() => {
		dirty = source ? draftDirty(draft, source) : JSON.stringify(draft) !== JSON.stringify(draftOf(null));
	});
	const uses = $derived(structured(draft.type) && draft.authType !== 'none');
	const secretInSettings = $derived([draft.url, draft.headerName, draft.sheet].some(looksLikeSecret));
	const knownFields = $derived(preview?.columns ?? sample?.fields ?? []);
	const why = $derived(!canWrite ? t('knowledge.needs_admin') : '');
	const plan = $derived(testPlan(draft, source, { secretInSettings }));
	const storeOptions = $derived(leafStores(stores));
	// Clear a stale "what is missing" list as soon as the draft becomes testable.
	$effect(() => {
		if (plan.kind !== 'blocked') blockedReasons = [];
	});

	/** Saves the draft; resolves to the stored source (the drawer switches to it), or null when refused. */
	async function save(): Promise<Source | null> {
		if (saving || !canWrite || errors.length || secretInSettings) return null;
		saving = true;
		check = null;
		const box: { v: Source | null } = { v: null };
		const id = source?.id ?? null;
		const input = inputOf(draft, source?.has_credentials ?? false);
		const r = await guardOutcome(
			async () => {
				box.v = id ? await api().saveSource(id, input) : await api().createSource(input);
			},
			id ? t('knowledge.source.saved') : t('knowledge.source.added'),
			t('common.not_saved'),
			{ reconcile: true },
		);
		saving = false;
		if (r.kind === 'ok' && box.v) {
			onsaved(box.v);
			// Let the parent hand the saved source back in (it resets the draft) before anything is shown for it.
			await tick();
			return box.v;
		}
		if (r.kind === 'uncertain') {
			pending = { id, input };
			return verify();
		}
		return null;
	}
	/**
	 * After a lost answer: re-read the source (a new one by its name, which is unique) and compare it with what
	 * was sent. Never resubmits.
	 */
	async function verify(): Promise<Source | null> {
		const p = pending;
		if (!p || saving) return null;
		saving = true;
		check = { kind: 'checking' };
		const got: { v: Source | null } = { v: null };
		const res = await reconcile(
			async () => {
				got.v = p.id
					? await orNull(api().source(p.id))
					: ((await api().sources({ limit: 200 })).items.find((x) => x.name === p.input.name) ?? null);
				return got.v;
			},
			(s) => compareSource(p.input, s, (x) => inputOf(draftOf(x), x.has_credentials)),
		);
		saving = false;
		if (pending !== p) return null;
		if (res.kind === 'confirmed' && got.v) {
			const saved = got.v;
			toast(reconcileText(res));
			onsaved(saved);
			// The parent hands the stored source back in, which resets the form; show the result after that.
			await tick();
			check = res;
			return saved;
		}
		check = res;
		return null;
	}
	/** Tests what the form says, saved or not; a test never saves. */
	async function test() {
		testError = '';
		blockedReasons = [];
		const p = plan;
		if (p.kind === 'blocked') {
			blockedReasons = p.reasons;
			return;
		}
		sample = null;
		testing = true;
		try {
			sample =
				p.kind === 'unsaved'
					? await api().testUnsavedSource(p.body)
					: await api().testSource(p.id, p.body ?? undefined);
		} catch (e) {
			testError = testErrorText(e);
		} finally {
			testing = false;
		}
	}
	async function readColumns(e: Event) {
		const f = (e.currentTarget as HTMLInputElement).files?.[0];
		if (!f) return;
		previewed = f;
		await previewAgain();
	}
	async function previewAgain() {
		const f = previewed;
		if (!f) return;
		preview = null;
		await guard(async () => {
			preview = await api().previewColumns(f, draft.sheet, draft.headerRow);
		}, t('knowledge.source.columns_read'));
	}
	async function remove() {
		if (!source) return;
		let res: SourceDeleted | null = null;
		const ok = await guard(
			async () => {
				res = await api().deleteSource(source.id, purge);
			},
			() => (res ? deleteMessage(res) : t('knowledge.source.deleted')),
			t('knowledge.not_deleted'),
		);
		if (ok) onsaved(null);
	}
</script>

{#if !canWrite}
	<Callout kind="info" title={t('knowledge.source.read_only_title')}>
		{t('knowledge.source.read_only_body')}
	</Callout>
{/if}
{#if structured(draft.type)}
	<Callout kind="info" title={t('knowledge.source.capability_title')}>
		{t('knowledge.source.capability_body')}
	</Callout>
{/if}
<fieldset class="editor-fields" disabled={!canWrite || saving}>
	<form
		class="form-grid"
		onsubmit={(e) => {
			e.preventDefault();
			save();
		}}
	>
		<label class="field">
			<span class="label">{t('common.name')}</span><input class="input" bind:value={draft.name} />
		</label>
		<fieldset class="field span" disabled={!!source}>
			<legend class="label">{t('common.type')}</legend>
			<div class="types">
				{#each SOURCE_TYPES as [type, labelKey, hintKey]}
					<label class="type" class:on={draft.type === type}>
						<input type="radio" name="source-type" value={type} bind:group={draft.type} />
						<span>{t(labelKey)}</span><span class="cell-sub">{t(hintKey)}</span>
					</label>
				{/each}
			</div>
			{#if source}<span class="cell-sub">{t('knowledge.source.type_fixed')}</span>{/if}
		</fieldset>
		{#if draft.type === 'website'}
			<fieldset class="field span">
				<legend class="label">{t('knowledge.source.pages')}</legend>
				<div class="types">
					{#each WEBSITE_MODES as [m, labelKey, hintKey]}
						<label class="type" class:on={draft.mode === m}>
							<input type="radio" name="website-mode" value={m} bind:group={draft.mode} />
							<span>{t(labelKey)}</span><span class="cell-sub">{t(hintKey)}</span>
						</label>
					{/each}
				</div>
			</fieldset>
			{#if draft.mode === 'urls'}
				<label class="field span">
					<span class="label">{t('knowledge.source.urls_label')}</span><textarea
						class="input mono"
						rows="4"
						bind:value={draft.urls}></textarea>
				</label>
			{:else}
				<label class="field span">
					<span class="label">
						{draft.mode === 'crawl' ? t('knowledge.source.start_page') : t('knowledge.source.sitemap_url')}
					</span><input
						class="input mono"
						bind:value={draft.url}
						placeholder={draft.mode === 'crawl'
							? 'https://help.example.nl/'
							: 'https://help.example.nl/sitemap.xml'}
					/>
				</label>
			{/if}
			{#if draft.mode === 'crawl'}
				<label class="field">
					<span class="label">{t('knowledge.source.depth')}</span><input
						class="input"
						type="number"
						min="1"
						max="5"
						step="1"
						bind:value={draft.maxDepth}
						placeholder="2"
					/>
				</label>
				<label class="field">
					<span class="label">{t('knowledge.source.max_pages')}</span><input
						class="input"
						type="number"
						min="1"
						max="200"
						step="1"
						bind:value={draft.maxPages}
						placeholder="50"
					/>
				</label>
				<label class="field">
					<span class="label">{t('knowledge.source.domains')}</span><textarea
						class="input mono"
						rows="2"
						bind:value={draft.allowedDomains}
						placeholder="help.example.nl"></textarea><span class="cell-sub">
						{t('knowledge.source.domains_default')}
					</span>
				</label>
				<label class="field">
					<span class="label">{t('knowledge.source.link_query')}</span><input
						class="input"
						bind:value={draft.linkQuery}
						placeholder={t('knowledge.source.link_query_placeholder')}
					/><span class="cell-sub">{t('knowledge.source.link_query_hint')}</span>
				</label>
			{:else if draft.mode === 'sitemap'}
				<label class="field">
					<span class="label">{t('knowledge.source.max_urls')}</span><input
						class="input"
						type="number"
						min="1"
						max="1000"
						step="1"
						bind:value={draft.maxUrls}
						placeholder="200"
					/>
				</label>
				<label class="field">
					<span class="label">{t('knowledge.source.include')}</span><textarea
						class="input mono"
						rows="2"
						bind:value={draft.include}
						placeholder="/help/"></textarea>
				</label>
				<label class="field">
					<span class="label">{t('knowledge.source.exclude')}</span><textarea
						class="input mono"
						rows="2"
						bind:value={draft.exclude}
						placeholder="/archive/"></textarea>
				</label>
			{/if}
		{/if}
		{#if structured(draft.type)}
			<label class="field span">
				<span class="label">
					{draft.type === 'api' ? t('knowledge.source.endpoint') : t('knowledge.source.table_url')}
				</span><input
					class="input mono"
					bind:value={draft.url}
					placeholder="https://api.example.nl/v2/customers"
				/>
			</label>
			<label class="field">
				<span class="label">{t('knowledge.source.auth')}</span>
				<select class="input" bind:value={draft.authType}>
					<option value="none">{t('knowledge.source.auth_none')}</option>
					<option value="bearer">{t('knowledge.source.auth_bearer')}</option>
					<option value="header">{t('knowledge.source.auth_header')}</option>
				</select>
			</label>
			{#if draft.authType === 'header'}
				<label class="field">
					<span class="label">{t('knowledge.source.header_name')}</span><input
						class="input mono"
						bind:value={draft.headerName}
						placeholder="X-Api-Key"
					/>
				</label>
			{/if}
		{/if}
		{#if draft.type === 'datatable'}
			<label class="field">
				<span class="label">{t('knowledge.source.format')}</span>
				<select class="input" bind:value={draft.format}>
					<option value="csv">CSV</option>
					<option value="xlsx">XLSX</option>
				</select>
			</label>
			<label class="field">
				<span class="label">{t('knowledge.source.sheet')}</span><input
					class="input"
					bind:value={draft.sheet}
				/>
			</label>
			<label class="check">
				<input type="checkbox" bind:checked={draft.headerRow} onchange={previewAgain} />
				{t('knowledge.source.header_row')}
			</label>
		{/if}
		{#if draft.type === 'file'}
			<p class="muted span">{t('knowledge.source.file_note')}</p>
		{/if}
		{#if uses}
			<label class="field span">
				<span class="label">
					{t('knowledge.source.credentials')}
					{#if source?.has_credentials && !draft.clearSecret}<span class="chip">
							{t('knowledge.source.chip_set')}
						</span>{/if}
				</span>
				<input
					class="input mono"
					type="password"
					autocomplete="new-password"
					aria-label={t('knowledge.source.credentials_aria')}
					bind:value={draft.secret}
					placeholder={source?.has_credentials
						? t('knowledge.source.secret_keep')
						: t('knowledge.source.secret_paste')}
				/>
			</label>
			{#if source?.has_credentials}
				<label class="check">
					<input type="checkbox" bind:checked={draft.clearSecret} />
					{t('knowledge.source.secret_remove')}
				</label>
			{/if}
			<p class="cell-sub span">
				{t('knowledge.source.secret_note')}
			</p>
		{/if}
		<label class="field">
			<span class="label">{t('knowledge.target_store')}</span>
			<select class="input" bind:value={draft.targetStoreId}>
				<option value="" disabled>{t('knowledge.source.pick_leaf')}</option>
				{#each storeOptions as s}<option value={s.id}>{s.name}</option>{/each}
			</select>
			{#if storeOptions.length === 0}<span class="cell-sub">
					{t('knowledge.source.no_leaf_lead')}<a href="/admin/knowledge/stores">
						{t('knowledge.source.no_leaf_link')}
					</a>{t('knowledge.source.no_leaf_tail')}
				</span>{/if}
		</label>
		<label class="field">
			<span class="label">{t('knowledge.source.schedule')}</span><input
				class="input mono"
				bind:value={draft.schedule}
				placeholder="0 3 * * *"
			/><span class="cell-sub">
				{t('knowledge.source.schedule_note')}
			</span>
		</label>
		<label class="check"><input type="checkbox" bind:checked={draft.enabled} /> {t('common.enabled')}</label>
	</form>

	{#if structured(draft.type)}
		<h3>{t('knowledge.source.field_mapping')}</h3>
		<div class="row">
			{#if draft.type === 'api'}
				<button
					class="btn"
					type="button"
					disabled={!canWrite || testing || saving}
					title={why}
					onclick={test}
				>
					{testing ? t('knowledge.source.testing') : t('knowledge.source.test_connection')}
				</button>
				{#if canWrite && !testing && plan.kind !== 'blocked' && plan.note}
					<span class="muted">{plan.note}</span>
				{/if}
			{:else}
				<label class="btn" aria-disabled={!canWrite} title={why}>
					{t('knowledge.source.preview_columns')}
					<input
						class="visually-hidden"
						type="file"
						accept=".csv,.xlsx,text/csv,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
						disabled={!canWrite}
						onchange={readColumns}
					/>
				</label>
			{/if}
		</div>
		{#if blockedReasons.length}
			<Callout kind="gap" title={t('knowledge.source.cannot_test')}>
				<span dir="auto">{blockedReasons.join(' ')}</span>
			</Callout>
		{/if}
		{#if testError}
			<Callout kind="err" title={t('knowledge.source.test_failed')}>
				<span dir="auto">{testError}</span>
			</Callout>
		{/if}
		{#if sample}
			<div class="callout test-result" class:ok={sample.ok} class:err={!sample.ok} role="status">
				<strong>
					{sample.ok ? t('knowledge.source.connection_works') : t('knowledge.source.connection_failed')}
				</strong>
				<span dir="auto">
					{t('knowledge.source.test_http', {
						status: sample.status ?? '—',
						detail: sample.detail,
					})}{sample.truncated ? t('knowledge.source.test_truncated') : ''}
				</span>
				{#if sample.ok}
					<span class="muted">
						{sample.fields.length
							? t('knowledge.source.discovered', { fields: sample.fields.join(', ') })
							: t('knowledge.source.no_fields')}
					</span>
				{/if}
			</div>
			{#if sample.sample != null}<JsonView value={sample.sample} />{/if}
		{/if}
		{#if preview}
			<p class="muted">
				{t('knowledge.source.preview', {
					rows: preview.row_count,
					columns: preview.columns.join(', '),
				})}
			</p>
		{/if}
		<MappingEditor
			bind:rows={draft.mapping}
			options={attributeOptions(entities)}
			fields={knownFields}
			disabled={!canWrite}
			{why}
		/>
	{/if}

	{#if secretInSettings}
		<Callout kind="err" title={t('knowledge.source.secret_looks_like_key_title')}>
			{t('knowledge.source.secret_looks_like_key_body')}
		</Callout>
	{/if}
	{#if errors.length}
		<Callout kind="info" title={t('knowledge.source.before_save')}>
			<span dir="auto">{errors.join(' ')}</span>
		</Callout>
	{/if}
</fieldset>
<ReconcileStatus result={check} retry={verify} />
<div class="actions">
	<button
		class="btn primary"
		type="button"
		disabled={!canWrite || saving || errors.length > 0 || secretInSettings}
		title={why}
		onclick={save}
	>
		{saving ? t('knowledge.source.saving') : source ? t('common.save') : t('knowledge.sources.add')}
	</button>
	{#if source}
		<button class="btn" type="button" disabled={!canWrite} title={why} onclick={() => (confirmDelete = true)}>
			{t('common.delete')}
		</button>
	{/if}
</div>
{#if confirmDelete && source}
	<div class="callout err" role="alertdialog" aria-label={t('knowledge.source.delete_confirm_aria')}>
		<strong dir="auto">{t('knowledge.source.delete_confirm', { name: source.name })}</strong>
		<span>
			{purge ? t('knowledge.source.delete_purge') : t('knowledge.source.delete_keep')}
		</span>
		<label class="check">
			<input type="checkbox" bind:checked={purge} />
			{t('knowledge.source.delete_also_docs')}
		</label>
		<span>
			<button class="btn sm" type="button" onclick={remove}>{t('knowledge.source.delete_button')}</button>
			<button class="btn sm" type="button" onclick={() => (confirmDelete = false)}>
				{t('common.keep_it')}
			</button>
		</span>
	</div>
{/if}

<style>
	.editor-fields {
		border: 0;
		padding: 0;
		margin: 0;
		min-width: 0;
		display: grid;
		gap: 12px;
	}
	.span {
		grid-column: 1 / -1;
	}
	.types {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
		gap: 8px;
	}
	.type {
		display: grid;
		gap: 2px;
		padding: 8px;
		border: 1px solid var(--line);
		border-radius: 8px;
		cursor: pointer;
	}
	.type.on {
		border-color: var(--accent);
	}
	.check {
		display: flex;
		gap: 6px;
		align-items: center;
	}
	.test-result.ok {
		border-color: color-mix(in srgb, var(--ok) 45%, var(--line));
		background: color-mix(in srgb, var(--ok) 7%, var(--panel));
	}
	.test-result.ok strong {
		color: var(--ok);
	}
	.visually-hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip: rect(0 0 0 0);
	}
</style>
