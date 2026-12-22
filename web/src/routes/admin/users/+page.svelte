<script lang="ts">
	import { api, app, guard } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { Resource } from '$lib/load.svelte';
	import { isLastAdmin } from '$lib/tenants';
	import { t } from '$lib/i18n/locale.svelte';
	import PageHead from '$lib/ui/PageHead.svelte';
	import type { Paged, TenantRole, TenantUser } from '$lib/api/types';
	import Callout from '$lib/ui/Callout.svelte';
	import Card from '$lib/ui/Card.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Loading from '$lib/ui/Loading.svelte';

	/** The tenant the page acts in: a super_admin's chosen tenant, else the caller's own. */
	const tenant = app.activeTenant ?? session.me?.active_tenant ?? session.me?.tenant?.id ?? '';
	const users = new Resource<Paged<TenantUser>>(() => api().tenantUsers(tenant));
	users.refresh();
	const canWrite = $derived(session.can('tenant_admin'));
	/** A tenant admin may not remove or demote the last tenant_admin; a super_admin may (routes::tenancy). */
	const guardLast = $derived(!session.superAdmin);
	const list = $derived(users.value.state === 'ok' ? users.value.data.items : []);
	let busy = $state(false);
	let sub = $state('');
	let displayName = $state('');
	let role = $state<TenantRole>('tenant_user');

	async function run(action: () => Promise<unknown>, msg: string, fail: string): Promise<boolean> {
		if (busy) return false;
		busy = true;
		const ok = await guard(action, msg, fail);
		busy = false;
		await users.refresh();
		return ok;
	}
	async function add(e: SubmitEvent) {
		e.preventDefault();
		const s = sub.trim();
		if (!s) return;
		const ok = await run(
			() => api().saveTenantUser(tenant, s, { tenant_role: role, display_name: displayName.trim() || null }),
			t('admin.users.added', { user: s }),
			t('admin.users.not_added'),
		);
		if (ok) {
			sub = '';
			displayName = '';
			role = 'tenant_user';
		}
	}
	const setRole = (u: TenantUser, r: TenantRole) =>
		run(
			() => api().saveTenantUser(tenant, u.sub, { tenant_role: r, display_name: u.display_name }),
			t('admin.users.role_changed', { user: u.display_name ?? u.sub, role: r }),
			t('admin.users.role_not_changed'),
		);
	/** Two-step removal: the first click arms the row, the second removes. */
	let confirmSub = $state<string | null>(null);
	async function remove(u: TenantUser) {
		if (confirmSub !== u.sub) {
			confirmSub = u.sub;
			return;
		}
		confirmSub = null;
		await run(
			() => api().removeTenantUser(tenant, u.sub),
			t('admin.users.removed', { user: u.display_name ?? u.sub }),
			t('admin.users.not_removed'),
		);
	}
	const lastAdmin = (u: TenantUser) => guardLast && isLastAdmin(list, u.sub);
	const when = (iso: string) => new Date(iso).toLocaleString('en-GB');
</script>

<PageHead title={t('admin.users.title')} sub={t('admin.users.intro')} />
{#if !canWrite}
	<Callout kind="info" title={t('admin.users.read_only')}>
		{t('admin.users.read_only_body')}
	</Callout>
{/if}

<Freshness resource={users} />
{#if users.value.state === 'loading'}
	<Loading />
{:else if users.value.state === 'unavailable'}
	<Unavailable reason={users.value.reason} retry={users.retry} />
{:else if users.value.state === 'empty'}
	<div class="empty">{t('admin.users.empty')}</div>
{:else}
	<Card cls="flush">
		<div class="tbl-wrap">
			<table class="tbl stack-phone" data-testid="tenant-users">
				<thead>
					<tr>
						<th>{t('admin.users.col.user')}</th>
						<th>{t('common.name')}</th>
						<th>{t('common.role')}</th>
						<th>{t('admin.users.col.updated')}</th>
						<th aria-label={t('common.actions')}></th>
					</tr>
				</thead>
				<tbody>
					{#each list as u (u.sub)}
						<tr data-sub={u.sub}>
							<td class="mono" data-label={t('admin.users.col.user')} dir="auto">{u.sub}</td>
							<td data-label={t('common.name')} dir="auto">{u.display_name ?? '—'}</td>
							<td data-label={t('common.role')}>
								<select
									class="input"
									aria-label={t('admin.users.role_aria', { user: u.sub })}
									value={u.tenant_role}
									disabled={!canWrite || busy || lastAdmin(u)}
									title={!canWrite
										? t('admin.users.needs_admin')
										: lastAdmin(u)
											? t('admin.users.last_admin')
											: ''}
									onchange={(e) => setRole(u, e.currentTarget.value as TenantRole)}
								>
									<option value="tenant_admin">tenant_admin</option>
									<option value="tenant_user">tenant_user</option>
								</select>
							</td>
							<td data-label={t('admin.users.col.updated')}>
								{when(u.updated_at)} · <span dir="auto">{u.updated_by}</span>
							</td>
							<td class="r" data-label="">
								{#if confirmSub === u.sub}
									<span class="muted">{t('admin.users.confirm_remove')}</span>
									<button class="btn sm danger" type="button" disabled={busy} onclick={() => remove(u)}>
										{t('common.remove')}
									</button>
									<button class="btn sm" type="button" disabled={busy} onclick={() => (confirmSub = null)}>
										{t('admin.users.keep')}
									</button>
								{:else}
									<button
										class="btn sm"
										type="button"
										disabled={!canWrite || busy || lastAdmin(u)}
										title={!canWrite
											? t('admin.users.needs_admin')
											: lastAdmin(u)
												? t('admin.users.last_admin')
												: ''}
										onclick={() => (confirmSub = u.sub)}
									>
										{t('common.remove')}
									</button>
								{/if}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
{/if}

<Card title={t('admin.users.add_card')}>
	<form class="add" onsubmit={add}>
		<fieldset class="fields" disabled={!canWrite || busy}>
			<label class="field">
				<span class="label">{t('admin.users.sub_label')}</span><input
					class="input mono"
					autocomplete="off"
					spellcheck="false"
					bind:value={sub}
				/>
			</label>
			<label class="field">
				<span class="label">{t('admin.users.display_name')}</span><input
					class="input"
					bind:value={displayName}
				/>
			</label>
			<label class="field">
				<span class="label">{t('common.role')}</span>
				<select class="input" bind:value={role}>
					<option value="tenant_user">tenant_user</option>
					<option value="tenant_admin">tenant_admin</option>
				</select>
			</label>
		</fieldset>
		<button
			class="btn primary"
			type="submit"
			disabled={!canWrite || busy || !sub.trim()}
			title={canWrite ? '' : t('admin.users.needs_admin')}
		>
			{t('admin.users.add')}
		</button>
	</form>
</Card>

<style>
	.add {
		display: grid;
		gap: 12px;
	}
	.fields {
		border: 0;
		padding: 0;
		margin: 0;
		min-width: 0;
		display: grid;
		gap: 12px;
		grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
	}
</style>
