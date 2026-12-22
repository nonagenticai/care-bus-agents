<script lang="ts">
	// One legal matter: its settings (lead or tenant_admin), members panel (lead or tenant_admin; an admin who is not
	// a lead cannot add themselves) and stores panel (lead only). Every rule is the server's (routes::legal_matters);
	// the controls only reflect it.
	import { untrack } from 'svelte';
	import { api } from '$lib/app.svelte';
	import { ApiError } from '$lib/api/client';
	import { session } from '$lib/auth/session.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import { toast } from '$lib/ui/toaster.svelte';
	import type { KnowledgeStoreItem, TenantUser } from '$lib/api/types';
	import {
		MATTER_ROLES,
		MATTER_ROLE_LABEL,
		canEditStores,
		canGrant,
		canManage,
		isLastLead,
		matterLabel,
		matterProblem,
		type LegalMatter,
		type LegalMatterDetail,
		type MatterRole,
	} from '$lib/api/legal';
	import { when } from '$lib/api/research';
	import Callout from '$lib/ui/Callout.svelte';
	import KeyValues from '$lib/ui/KeyValues.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Loading from '$lib/ui/Loading.svelte';

	let {
		id,
		isAdmin = false,
		onchange,
	}: {
		id: string;
		/** tenant_admin (or a super_admin in the tenant). */
		isAdmin?: boolean;
		/** Called with the matter after every change; `null` once it is deleted. */
		onchange?: (id: string, m: LegalMatter | null) => void;
	} = $props();

	let detail = $state<LegalMatterDetail | null>(null);
	let loadError = $state('');
	let busy = $state(false);
	let problem = $state('');
	let users = $state<TenantUser[]>([]);
	let stores = $state<KnowledgeStoreItem[]>([]);
	let gen = 0;

	const me = $derived(session.me?.sub ?? session.user?.sub ?? '');
	const manage = $derived(detail ? canManage(detail.matter, isAdmin) : false);
	const editStores = $derived(detail ? canEditStores(detail.matter) : false);
	const tenantId = $derived(session.me?.active_tenant ?? session.me?.tenant?.id ?? null);

	async function read() {
		const g = ++gen;
		try {
			const d = await api().legalMatter(id);
			if (g !== gen) return;
			detail = d;
			loadError = '';
		} catch (e) {
			if (g !== gen) return;
			loadError = e instanceof Error ? e.message : String(e);
		}
	}
	$effect(() => {
		void id;
		untrack(() => {
			detail = null;
			void read();
		});
	});
	// the pickers: tenant users (members) and the job's indexed knowledge stores
	$effect(() => {
		const tid = tenantId;
		untrack(() => {
			if (tid)
				api()
					.tenantUsers(tid)
					.then((p) => (users = p.items))
					.catch(() => (users = []));
			api()
				.knowledgeStores()
				.then((p) => (stores = p.items.filter((s) => !!s.strata_store_id)))
				.catch(() => (stores = []));
		});
	});

	function why(err: unknown): string {
		if (err instanceof ApiError)
			return t('jobs_content.matters.detail.failed', {
				message: matterProblem(err.code, t) ?? err.message,
				code: err.code,
			});
		return err instanceof Error ? err.message : String(err);
	}

	/** Runs one write, then reads the matter again and reports it to the list. */
	async function act(fn: () => Promise<unknown>, done: string) {
		if (busy) return;
		busy = true;
		problem = '';
		try {
			await fn();
			toast(done);
			await read();
			if (detail) onchange?.(id, detail.matter);
		} catch (err) {
			problem = why(err);
		} finally {
			busy = false;
		}
	}

	// ---- settings ----
	let editName = $state('');
	let editReference = $state('');
	$effect(() => {
		const m = detail?.matter;
		if (m)
			untrack(() => {
				editName = m.name;
				editReference = m.reference ?? '';
			});
	});
	function save(e: Event) {
		e.preventDefault();
		void act(
			() => api().updateLegalMatter(id, { name: editName.trim(), reference: editReference.trim() }),
			t('jobs_content.matters.detail.saved'),
		);
	}
	function setClosed(closed: boolean) {
		void act(
			() => api().updateLegalMatter(id, { closed }),
			closed
				? t('jobs_content.matters.detail.closed_toast')
				: t('jobs_content.matters.detail.reopened_toast'),
		);
	}
	async function remove() {
		if (busy) return;
		busy = true;
		problem = '';
		try {
			await api().deleteLegalMatter(id);
			toast(t('jobs_content.matters.detail.deleted_toast'));
			onchange?.(id, null);
		} catch (err) {
			problem = why(err);
		} finally {
			busy = false;
		}
	}

	// ---- members ----
	let newSub = $state('');
	let newRole = $state<MatterRole>('member');
	const candidates = $derived(
		users.filter(
			(u) =>
				!detail?.members.some((m) => m.user_sub === u.sub) && (!detail || canGrant(detail.matter, me, u.sub)),
		),
	);
	function addMember(e: Event) {
		e.preventDefault();
		const sub = newSub.trim();
		if (!sub) return;
		void act(async () => {
			await api().setMatterMember(id, sub, newRole);
			newSub = '';
		}, t('jobs_content.matters.detail.member_added'));
	}

	// ---- stores ----
	let newStore = $state('');
	const storeLabel = (sid: string) => {
		const s = stores.find((x) => x.strata_store_id === sid);
		return s ? `${s.label} (${s.key})` : sid;
	};
	const attachable = $derived(
		stores.filter((s) => !detail?.stores.some((x) => x.store_id === s.strata_store_id)),
	);
	function attach(e: Event) {
		e.preventDefault();
		const sid = newStore;
		if (!sid) return;
		void act(async () => {
			await api().attachMatterStore(id, sid);
			newStore = '';
		}, t('jobs_content.matters.detail.store_attached'));
	}
</script>

{#if loadError && !detail}
	<Unavailable reason={loadError} retry={read} />
{:else if !detail}
	<Loading />
{:else}
	{const m = $derived(detail.matter)}
	<section
		class="lm-detail"
		aria-label={t('jobs_content.matters.detail.section_aria', { matter: matterLabel(m) })}
	>
		<h2 dir="auto">{matterLabel(m)}</h2>
		<KeyValues
			pairs={[
				[
					t('jobs_content.matters.detail.your_role'),
					m.my_role ? t(MATTER_ROLE_LABEL[m.my_role]) : t('jobs_content.matters.detail.not_member'),
				],
				[
					t('jobs_content.matters.detail.state'),
					m.closed_at
						? t('jobs_content.matters.detail.closed_when', { when: when(m.closed_at) })
						: t('jobs_content.matters.state.open'),
				],
				[
					t('jobs_content.matters.detail.created'),
					t('jobs_content.matters.detail.created_by', {
						when: when(m.created_at),
						who: m.created_by,
					}),
				],
			]}
		/>
		{#if problem}<Callout kind="err" title={t('jobs_content.matters.detail.not_done')}>
				<span dir="auto">{problem}</span>
			</Callout>{/if}

		{#if manage}
			<form class="lm-row" onsubmit={save} aria-label={t('jobs_content.matters.detail.settings_aria')}>
				<label class="field">
					<span class="label">{t('common.name')}</span><input
						class="input"
						bind:value={editName}
						autocomplete="off"
						dir="auto"
					/>
				</label>
				<label class="field">
					<span class="label">{t('jobs_content.matters.detail.reference')}</span><input
						class="input"
						bind:value={editReference}
						autocomplete="off"
						dir="auto"
					/>
				</label>
				<div class="actions">
					<button class="btn" type="submit" disabled={busy || !editName.trim()}>
						{t('common.save')}
					</button>
					<button class="btn" type="button" disabled={busy} onclick={() => setClosed(!m.closed_at)}>
						{m.closed_at ? t('jobs_content.matters.detail.reopen') : t('jobs_content.matters.detail.close')}
					</button>
					<button class="btn danger" type="button" disabled={busy} onclick={remove}>
						{t('jobs_content.matters.detail.delete')}
					</button>
				</div>
			</form>
		{/if}

		<h3>{t('jobs_content.matters.detail.members')}</h3>
		<table class="tbl" aria-label={t('jobs_content.matters.detail.members_aria')}>
			<thead>
				<tr>
					<th>{t('jobs_content.matters.detail.col.person')}</th><th>
						{t('jobs_content.matters.detail.col.role')}
					</th><th>{t('jobs_content.matters.detail.col.added')}</th><th></th>
				</tr>
			</thead>
			<tbody>
				{#each detail.members as x (x.user_sub)}
					{const last = $derived(isLastLead(detail.members, x.user_sub))}
					<tr>
						<td>
							<span dir="auto">{x.display_name ?? x.user_sub}</span>
							<span class="muted mono" dir="auto">{x.user_sub}</span>
						</td>
						<td>
							{#if manage && canGrant(m, me, x.user_sub)}
								<select
									class="input"
									aria-label={t('jobs_content.matters.detail.role_of', { user: x.user_sub })}
									value={x.role}
									disabled={busy || last}
									title={last ? t('jobs_content.matters.detail.last_lead_demote') : ''}
									onchange={(e) => {
										const role = e.currentTarget.value as MatterRole;
										void act(
											() => api().setMatterMember(id, x.user_sub, role),
											t('jobs_content.matters.detail.role_changed'),
										);
									}}
								>
									{#each MATTER_ROLES as r (r)}<option value={r}>{t(MATTER_ROLE_LABEL[r])}</option>{/each}
								</select>
							{:else}
								{t(MATTER_ROLE_LABEL[x.role])}
							{/if}
						</td>
						<td>{when(x.added_at)}</td>
						<td>
							{#if manage}
								<button
									class="btn"
									type="button"
									disabled={busy || last}
									title={last ? t('jobs_content.matters.detail.last_lead_remove') : ''}
									aria-label={t('jobs_content.matters.detail.remove_aria', { user: x.user_sub })}
									onclick={() =>
										act(
											() => api().removeMatterMember(id, x.user_sub),
											t('jobs_content.matters.detail.member_removed'),
										)}
								>
									{t('common.remove')}
								</button>
							{/if}
						</td>
					</tr>
				{/each}
			</tbody>
		</table>
		{#if manage}
			<form class="lm-row" onsubmit={addMember} aria-label={t('jobs_content.matters.detail.add_member_aria')}>
				<label class="field">
					<span class="label">{t('jobs_content.matters.detail.person')}</span>
					{#if candidates.length}
						<select class="input" bind:value={newSub} dir="auto">
							<option value="">{t('jobs_content.matters.detail.choose')}</option>
							{#each candidates as u (u.sub)}<option value={u.sub}>{u.display_name ?? u.sub}</option>{/each}
						</select>
					{:else}
						<input
							class="input"
							bind:value={newSub}
							placeholder={t('jobs_content.matters.detail.user_id_placeholder')}
							autocomplete="off"
						/>
					{/if}
				</label>
				<label class="field">
					<span class="label">{t('common.role')}</span>
					<select class="input" bind:value={newRole}>
						{#each MATTER_ROLES as r (r)}<option value={r}>{t(MATTER_ROLE_LABEL[r])}</option>{/each}
					</select>
				</label>
				<div class="actions">
					<button class="btn primary" type="submit" disabled={busy || !newSub.trim()}>
						{t('jobs_content.matters.detail.add_member')}
					</button>
				</div>
			</form>
			{#if isAdmin && m.my_role !== 'lead'}
				<p class="muted">{t('jobs_content.matters.detail.admin_note')}</p>
			{/if}
		{/if}

		<h3>{t('jobs_content.matters.detail.stores')}</h3>
		{#if detail.stores.length === 0}
			<p class="muted">{t('jobs_content.matters.detail.no_stores')}</p>
		{:else}
			<ul class="lm-stores" aria-label={t('jobs_content.matters.detail.stores_aria')}>
				{#each detail.stores as st (st.store_id)}
					<li>
						<span dir="auto">{storeLabel(st.store_id)}</span>
						{#if m.my_role === 'lead'}
							<button
								class="btn"
								type="button"
								disabled={busy}
								aria-label={t('jobs_content.matters.detail.detach_aria', {
									store: storeLabel(st.store_id),
								})}
								onclick={() =>
									act(
										() => api().detachMatterStore(id, st.store_id),
										t('jobs_content.matters.detail.store_detached'),
									)}
							>
								{t('jobs_content.matters.detail.detach')}
							</button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
		{#if editStores}
			<form class="lm-row" onsubmit={attach} aria-label={t('jobs_content.matters.detail.attach_aria')}>
				<label class="field">
					<span class="label">{t('common.store')}</span>
					<select class="input" bind:value={newStore}>
						<option value="">{t('jobs_content.matters.detail.choose')}</option>
						{#each attachable as s (s.key)}<option value={s.strata_store_id}>
								{s.label} ({s.key})
							</option>{/each}
					</select>
				</label>
				<div class="actions">
					<button class="btn primary" type="submit" disabled={busy || !newStore}>
						{t('jobs_content.matters.detail.attach')}
					</button>
				</div>
			</form>
			<p class="muted">{t('jobs_content.matters.detail.walled_note')}</p>
		{:else if m.my_role !== 'lead'}
			<p class="muted">{t('jobs_content.matters.detail.lead_only')}</p>
		{/if}
	</section>
{/if}

<style>
	.lm-detail {
		display: grid;
		gap: 12px;
	}
	.lm-row {
		display: flex;
		flex-wrap: wrap;
		gap: 12px;
		align-items: flex-end;
	}
	.lm-stores {
		display: grid;
		gap: 6px;
		margin: 0;
		padding-left: 18px;
	}
</style>
