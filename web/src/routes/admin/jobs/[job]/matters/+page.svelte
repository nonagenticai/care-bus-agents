<script lang="ts">
	// Legal matters (plan 18 compliance): the ethical wall around legal research. Lists the matters the caller may
	// see (members; a tenant_admin sees every matter of the job), creates one (the creator becomes its lead), and
	// opens one in a drawer with its members and stores (routes::legal_matters).
	import { api } from '$lib/app.svelte';
	import { ApiError } from '$lib/api/client';
	import { session } from '$lib/auth/session.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import { toast } from '$lib/ui/toaster.svelte';
	import {
		MATTER_NAME_MAX,
		MATTER_REFERENCE_MAX,
		MATTER_ROLE_LABEL,
		emptyMatterDraft,
		matterProblem,
		toMatterInput,
		validateMatterDraft,
		type LegalMatter,
		type MatterDraft,
	} from '$lib/api/legal';
	import { when } from '$lib/api/research';
	import Card from '$lib/ui/Card.svelte';
	import Callout from '$lib/ui/Callout.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import MatterDetail from './MatterDetail.svelte';

	const canWrite = $derived(session.can('tenant_user'));
	const isAdmin = $derived(session.can('tenant_admin'));

	// ---- list ----
	let mine = $state(false);
	let openOnly = $state(false);
	let rows = $state<LegalMatter[]>([]);
	let listState = $state<'loading' | 'ok' | 'unavailable'>('loading');
	let listError = $state('');
	let gen = 0;

	async function loadMatters() {
		const g = ++gen;
		listState = 'loading';
		try {
			const p = await api().legalMatters({ mine: mine || undefined, open: openOnly || undefined });
			if (g !== gen) return;
			rows = p.items;
			listState = 'ok';
		} catch (e) {
			if (g !== gen) return;
			listError = e instanceof Error ? e.message : String(e);
			listState = 'unavailable';
		}
	}
	$effect(() => {
		void mine;
		void openOnly;
		void loadMatters();
	});

	/** A matter changed in the drawer (or just created) updates its row; `null` = it was deleted. */
	function changed(id: string, m: LegalMatter | null) {
		if (!m) {
			rows = rows.filter((r) => r.id !== id);
			open = false;
			return;
		}
		const i = rows.findIndex((r) => r.id === id);
		if (i >= 0) rows[i] = m;
		else rows = [m, ...rows];
	}

	// ---- new matter ----
	let draft = $state<MatterDraft>(emptyMatterDraft());
	let touched = $state(false);
	let creating = $state(false);
	let failure = $state('');
	const errors = $derived(validateMatterDraft(draft, t));
	const msg = (f: keyof MatterDraft) => (touched ? (errors[f] ?? '') : '');

	async function create(e: Event) {
		e.preventDefault();
		touched = true;
		if (!canWrite || creating || Object.keys(errors).length) return;
		creating = true;
		failure = '';
		try {
			const m = await api().createLegalMatter(toMatterInput(draft));
			toast(t('jobs_content.matters.created'));
			draft = emptyMatterDraft();
			touched = false;
			changed(m.id, m);
			listState = 'ok';
			show(m.id);
		} catch (err) {
			failure =
				err instanceof ApiError
					? t('jobs_content.matters.create_failed', {
							message: matterProblem(err.code, t) ?? err.message,
							code: err.code,
						})
					: err instanceof Error
						? err.message
						: String(err);
		} finally {
			creating = false;
		}
	}

	// ---- detail drawer ----
	let open = $state(false);
	let detailId = $state('');
	function show(id: string) {
		detailId = id;
		open = true;
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('jobs_content.matters.title')}</h1>
		<p>{t('jobs_content.matters.intro')}</p>
	</div>
</header>

<Card title={t('jobs_content.matters.new')} sub={t('jobs_content.matters.new_sub')}>
	{#if !canWrite}
		<Callout kind="info" title={t('jobs_content.matters.read_only')}>
			{t('jobs_content.matters.read_only_body')}
		</Callout>
	{/if}
	<form onsubmit={create} aria-label={t('jobs_content.matters.form_aria')}>
		<fieldset class="lm-form" disabled={!canWrite || creating}>
			<div class="form-grid">
				<label class="field">
					<span class="label">{t('common.name')}</span>
					<input
						class="input"
						bind:value={draft.name}
						maxlength={MATTER_NAME_MAX}
						autocomplete="off"
						dir="auto"
						aria-invalid={msg('name') ? 'true' : undefined}
					/>
					{#if msg('name')}<span class="field-err">{msg('name')}</span>{/if}
				</label>
				<label class="field">
					<span class="label">{t('jobs_content.matters.reference')}</span>
					<input
						class="input"
						bind:value={draft.reference}
						maxlength={MATTER_REFERENCE_MAX}
						placeholder={t('jobs_content.matters.reference_placeholder')}
						autocomplete="off"
						dir="auto"
						aria-invalid={msg('reference') ? 'true' : undefined}
					/>
					{#if msg('reference')}<span class="field-err">{msg('reference')}</span>{/if}
				</label>
			</div>
		</fieldset>
		{#if failure}<Callout kind="err" title={t('jobs_content.matters.not_created')}>
				<span dir="auto">{failure}</span>
			</Callout>{/if}
		<div class="actions">
			<button class="btn primary" type="submit" disabled={!canWrite || creating}>
				{creating ? t('jobs_content.matters.creating') : t('jobs_content.matters.create')}
			</button>
		</div>
	</form>
</Card>

<Card title={t('jobs_content.matters.list')} cls="flush">
	{#snippet actions()}
		<label class="toggle">
			<input type="checkbox" bind:checked={mine} />
			{t('jobs_content.matters.mine_only')}
		</label>
		<label class="toggle">
			<input type="checkbox" bind:checked={openOnly} />
			{t('jobs_content.matters.open_only')}
		</label>
	{/snippet}
	{#if listState === 'loading'}
		<p class="muted lm-pad">{t('common.loading')}</p>
	{:else if listState === 'unavailable'}
		<Unavailable reason={listError} retry={loadMatters} />
	{:else if rows.length === 0}
		<div class="empty">
			{mine || openOnly ? t('jobs_content.matters.empty_filtered') : t('jobs_content.matters.empty')}
		</div>
	{:else}
		<div class="tbl-wrap">
			<table class="tbl stack-phone" aria-label={t('jobs_content.matters.table')}>
				<thead>
					<tr>
						<th>{t('jobs_content.matters.col.matter')}</th><th>
							{t('jobs_content.matters.col.reference')}
						</th><th>{t('jobs_content.matters.col.role')}</th><th class="r">
							{t('jobs_content.matters.col.members')}
						</th><th class="r">{t('jobs_content.matters.col.stores')}</th><th>
							{t('jobs_content.matters.col.created')}
						</th><th>{t('jobs_content.matters.col.state')}</th>
					</tr>
				</thead>
				<tbody>
					{#each rows as r (r.id)}
						<tr>
							<td data-label={t('jobs_content.matters.col.matter')}>
								<button class="table-action" type="button" dir="auto" onclick={() => show(r.id)}>
									{r.name}
								</button>
							</td>
							<td data-label={t('jobs_content.matters.col.reference')} dir="auto">{r.reference ?? '—'}</td>
							<td data-label={t('jobs_content.matters.col.role')}>
								{r.my_role
									? t(MATTER_ROLE_LABEL[r.my_role])
									: isAdmin
										? t('jobs_content.matters.admin_no_access')
										: '—'}
							</td>
							<td class="r" data-label={t('jobs_content.matters.col.members')}>{r.member_count}</td>
							<td class="r" data-label={t('jobs_content.matters.col.stores')}>{r.store_count}</td>
							<td data-label={t('jobs_content.matters.col.created')}>{when(r.created_at)}</td>
							<td data-label={t('jobs_content.matters.col.state')}>
								{r.closed_at ? t('jobs_content.matters.state.closed') : t('jobs_content.matters.state.open')}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</Card>

<Drawer bind:open title={t('jobs_content.matters.drawer_title')} wide>
	{#if open && detailId}
		<MatterDetail id={detailId} {isAdmin} onchange={changed} />
	{/if}
</Drawer>

<style>
	.lm-form {
		display: grid;
		gap: 12px;
		border: 0;
		padding: 0;
		margin: 0;
	}
	.lm-pad {
		padding: 12px 16px;
	}
</style>
