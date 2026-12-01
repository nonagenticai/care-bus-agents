<script lang="ts">
	// Onboarding: the early-access signup queue (care-bus 17; UX from agent's platform/signups page), super_admin
	// only, on carebus-api `/api/signup-approvals*`. A request arrives from the website or the signup chat;
	// approving it founds the requester's workspace with them as its tenant admin (login, workspace, seat, licences,
	// one set-password email in their language), journaled step by step and shown here. Rejecting sends nothing and
	// undoes what an interrupted approve had founded. The Telegram notice links `?signup=<id>` here (with
	// `&action=approve|reject` the decision opens prefilled; nothing is posted until confirmed).
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { replaceState } from '$app/navigation';
	import { api } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { ApiError } from '$lib/api/client';
	import { t } from '$lib/i18n/locale.svelte';
	import type { AdminKey } from '$lib/i18n/messages';
	import {
		FILTERS,
		LOCALE_NAMES,
		REMOVAL_STEP_VARIANT,
		ROW_STATE,
		SIGNUP_LOCALES,
		STEP_VARIANT,
		UNCERTAIN_ACTION_KEY,
		UNCERTAIN_EMAIL_KEY,
		Latest,
		applies,
		canRemove,
		canRetry,
		canRetryRemoval,
		emailNote,
		emptyInvite,
		inviteFault,
		isFilter,
		localeLabel,
		maskEmail,
		removalConfirmed,
		removalStepLabel,
		repairLine,
		replaceRow,
		rowState,
		serverStatus,
		stepLabel,
		stepSummary,
		toInviteInput,
		uncertainEmail,
		uncertainFailure,
		validateInvite,
		visible,
		type Fault,
		type Filter,
		type InviteField,
		type RemovalStep,
		type Signup,
		type SignupPage,
		type SignupStep,
	} from '$lib/api/signups';
	import Callout from '$lib/ui/Callout.svelte';
	import Card from '$lib/ui/Card.svelte';
	import Chip from '$lib/ui/Chip.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import { toast } from '$lib/ui/toaster.svelte';

	const allowed = $derived(session.superAdmin);
	const when = (iso: string | null) => (iso ? new Date(iso).toLocaleString('en-GB') : '—');

	// ---- the queue --------------------------------------------------------------------------------------------
	const initialFilter = page.url.searchParams.get('status');
	let filter = $state<Filter>(isFilter(initialFilter) ? initialFilter : 'pending');
	let list = $state<
		| { state: 'loading' }
		| { state: 'off'; message: string }
		| { state: 'error'; message: string; retryable: boolean }
		| { state: 'ok'; page: SignupPage; items: Signup[] }
	>({ state: 'loading' });
	let loadingMore = $state(false);
	const listReq = new Latest();
	const rows = $derived(list.state === 'ok' ? visible(filter, list.items) : []);
	const meta = $derived(list.state === 'ok' ? list.page : null);

	function offOrError(e: unknown): { state: 'off'; message: string } | null {
		return e instanceof ApiError && e.code === 'signup_not_configured'
			? { state: 'off', message: e.message }
			: null;
	}

	/** The first page of the filter; an answer for an older filter or an older load is dropped. */
	async function load() {
		const req = listReq.next();
		list = { state: 'loading' };
		try {
			const p = await api().signups({ status: serverStatus(filter) });
			if (!listReq.current(req)) return;
			list = { state: 'ok', page: p, items: p.items };
		} catch (e) {
			if (!listReq.current(req)) return;
			list = offOrError(e) ?? {
				state: 'error',
				message:
					e instanceof ApiError && e.status === 403
						? t('admin.onboarding.super_admin_body')
						: (e as Error).message,
				retryable: !(e instanceof ApiError && e.status === 403),
			};
		}
	}

	async function more() {
		if (list.state !== 'ok' || !list.page.next || loadingMore) return;
		const req = listReq.next();
		loadingMore = true;
		try {
			const p = await api().signups({ status: serverStatus(filter), before: list.page.next });
			if (!listReq.current(req) || list.state !== 'ok') return;
			list = { state: 'ok', page: p, items: [...list.items, ...p.items] };
		} catch (e) {
			if (listReq.current(req))
				toast(t('admin.onboarding.not_loaded', { error: (e as Error).message }), 'err');
		} finally {
			loadingMore = false;
		}
	}

	function show(f: Filter) {
		filter = f;
		// The tab is a shareable view: keep `?status=` in step (the default tab keeps the URL clean).
		try {
			const u = new URL(page.url.href);
			if (f === 'pending') u.searchParams.delete('status');
			else u.searchParams.set('status', f);
			replaceState(u, {});
		} catch {
			/* before the router is ready: the URL just stays */
		}
		void load();
	}

	/** An action's answer, folded into the loaded rows (the row may have left the filter: the reload decides). */
	function patchRow(s: Signup) {
		if (list.state === 'ok') list = { ...list, items: replaceRow(list.items, s) };
	}

	// ---- the detail drawer ------------------------------------------------------------------------------------
	type Mode = 'view' | 'approve' | 'reject' | 'retry' | 'remove';
	type Action = 'approve' | 'reject' | 'retry' | 'remove' | 'removal_retry';
	let selectedId = $state<string | null>(null);
	let drawerOpen = $state(false);
	// The drawer closed itself (Escape, scrim, close button): the selection goes with it.
	$effect(() => {
		if (!drawerOpen && selectedId !== null) closeDetail();
	});
	let detail = $state<Signup | null>(null);
	let detailState = $state<'idle' | 'loading' | 'ok' | 'missing' | 'error'>('idle');
	let detailError = $state('');
	let mode = $state<Mode>('view');
	/** Why the mode a link asked for was not opened (the signup was decided already). */
	let modeNote = $state('');
	const detailReq = new Latest();
	let tenantNameInput = $state('');
	/** The user changed the suggested workspace name: a late detail read must not put the suggestion back. */
	let tenantNameEdited = $state(false);
	let reasonInput = $state('');
	/** The action running, and for which signup: its button says so and every action button waits. */
	let busy = $state<{ id: string; action: Action } | null>(null);
	let confirmInput = $state('');
	let fault = $state<Fault | null>(null);
	let notice = $state<{ title: string; text: string; steps: SignupStep[] } | null>(null);
	let linkError = $state('');

	function setUrl(id: string | null) {
		try {
			const u = new URL(page.url.href);
			if (id) u.searchParams.set('signup', id);
			else u.searchParams.delete('signup');
			u.searchParams.delete('action');
			replaceState(u, {});
		} catch {
			/* before the router is ready: the URL just stays */
		}
	}

	function enter(m: Mode, s: Signup | null) {
		modeNote = '';
		if ((m === 'approve' || m === 'reject') && s && s.status !== 'pending') {
			modeNote =
				m === 'approve'
					? t('admin.onboarding.already_approved', { status: s.status })
					: t('admin.onboarding.already_rejected', { status: s.status });
			m = 'view';
		}
		if (m === 'retry' && s && !canRetry(s)) m = 'view';
		if (m === 'remove' && s && !canRemove(s)) m = 'view';
		if (m === 'remove') confirmInput = '';
		mode = m;
		fault = null;
		// Prefill the suggestion only until the user types their own name; entering approve again (a refresh)
		// must not overwrite a name already being edited.
		if (m === 'approve' && s && !tenantNameEdited) tenantNameInput = s.suggested_tenant_name;
		if (m !== 'approve') tenantNameEdited = false;
		if (m === 'reject') reasonInput = '';
	}

	/** Re-reads one signup. Its answer applies only while it is still the selected one and the latest read. */
	async function readDetail(id: string): Promise<Signup | null> {
		const req = detailReq.next();
		if (!detail || detail.id !== id) detailState = 'loading';
		try {
			const s = await api().signup(id);
			if (!applies(detailReq, req, id, selectedId)) return null;
			detail = s;
			detailState = 'ok';
			patchRow(s);
			return s;
		} catch (e) {
			if (!applies(detailReq, req, id, selectedId)) return null;
			if (e instanceof ApiError && e.status === 404) detailState = 'missing';
			else {
				detailState = detail?.id === id ? 'ok' : 'error';
				detailError = (e as Error).message;
				if (detailState === 'ok')
					toast(t('admin.onboarding.not_refreshed', { error: (e as Error).message }), 'err');
			}
			return null;
		}
	}

	async function select(id: string, m: Mode = 'view') {
		selectedId = id;
		drawerOpen = true;
		notice = null;
		const known = list.state === 'ok' ? (list.items.find((x) => x.id === id) ?? null) : null;
		detail = known;
		detailState = known ? 'ok' : 'loading';
		enter(m, known);
		setUrl(id);
		const fresh = await readDetail(id);
		// The fresh state decides whether the asked-for decision can still be taken.
		if (fresh && selectedId === id && mode === m) enter(m, fresh);
	}

	function closeDetail() {
		selectedId = null;
		drawerOpen = false;
		detail = null;
		detailState = 'idle';
		mode = 'view';
		fault = null;
		modeNote = '';
		setUrl(null);
	}

	/** Shared by approve / reject / retry: in-flight state, uncertain answers re-read, never resent. */
	async function act(s: Signup, action: Action, run: () => Promise<void>): Promise<void> {
		if (busy) return;
		busy = { id: s.id, action };
		fault = null;
		try {
			await run();
		} catch (e) {
			if (uncertainFailure(e)) {
				if (selectedId === s.id)
					fault = { field: null, code: 'no_answer', message: t(UNCERTAIN_ACTION_KEY), steps: [] };
				else toast(t(UNCERTAIN_ACTION_KEY), 'err');
				if (selectedId === s.id) {
					await readDetail(s.id);
					mode = 'view';
				}
			} else {
				const f = inviteFault(e, t);
				if (selectedId === s.id) fault = { ...f, field: null };
				else toast(t('admin.onboarding.action_failed', { action, error: f.message }), 'err');
				if (
					e instanceof ApiError &&
					[
						'signup_not_pending',
						'approval_in_progress',
						'removal_exists',
						'removal_in_progress',
						'removal_done',
						'signup_not_approved',
					].includes(e.code)
				) {
					if (selectedId === s.id) await readDetail(s.id);
				}
			}
			void load();
		} finally {
			busy = null;
		}
	}

	function approve(e: SubmitEvent) {
		e.preventDefault();
		const s = detail;
		if (!s) return;
		const name = tenantNameInput.trim();
		if (name.length < 2 || name.length > 120) {
			fault = {
				field: null,
				code: 'invalid_body',
				message: t('admin.onboarding.err.workspace_name'),
				steps: [],
			};
			return;
		}
		void act(s, 'approve', async () => {
			const r = await api().approveSignup(s.id, name === s.suggested_tenant_name ? undefined : name);
			notice = {
				title: t('admin.onboarding.notice.approved_title'),
				text: t('admin.onboarding.notice.approved', {
					who: s.company ?? s.name,
					workspace: r.tenant.name,
					email: maskEmail(s.email),
					email_note: emailNote(r.steps, t),
				}),
				steps: r.steps,
			};
			toast(t('admin.onboarding.toast.approved'));
			if (selectedId === s.id) {
				detail = r.signup;
				mode = 'view';
			}
			patchRow(r.signup);
			void load();
		});
	}

	function reject(e: SubmitEvent) {
		e.preventDefault();
		const s = detail;
		if (!s) return;
		const reason = reasonInput.trim();
		if (reason.length > 500) {
			fault = {
				field: null,
				code: 'invalid_body',
				message: t('admin.onboarding.err.reason'),
				steps: [],
			};
			return;
		}
		void act(s, 'reject', async () => {
			const r = await api().rejectSignup(s.id, reason || undefined);
			const repaired = repairLine(r.reject_repair);
			notice = {
				title: t('admin.onboarding.notice.rejected_title'),
				text: repaired
					? t('admin.onboarding.notice.rejected_repaired', {
							who: s.company ?? s.name,
							repaired,
						})
					: t('admin.onboarding.notice.rejected', { who: s.company ?? s.name }),
				steps: [],
			};
			toast(t('admin.onboarding.toast.rejected'));
			if (selectedId === s.id) {
				detail = { ...s, ...r, steps: s.steps };
				mode = 'view';
			}
			void load();
		});
	}

	/** Retry from a row or the drawer. An uncertain email is confirmed in the drawer first: a resend kills the first link. */
	function retry(s: Signup, confirmed = false) {
		if (uncertainEmail(s) && !confirmed) {
			void select(s.id, 'retry');
			return;
		}
		void act(s, 'retry', async () => {
			const r = await api().retrySignup(s.id);
			const still = stepSummary(r.steps).failed.length;
			toast(
				still
					? still === 1
						? t('admin.onboarding.toast.retried_one', { count: still })
						: t('admin.onboarding.toast.retried_many', { count: still })
					: t('admin.onboarding.toast.retry_done'),
				still ? 'err' : 'ok',
			);
			const next = { ...s, steps: r.steps };
			patchRow(next);
			if (selectedId === s.id) {
				detail = next;
				mode = 'view';
				await readDetail(s.id);
			}
		});
	}

	/** Remove an approved signup end to end, confirmed with the workspace slug typed back. */
	function remove(e: SubmitEvent) {
		e.preventDefault();
		const s = detail;
		if (!s) return;
		if (!removalConfirmed(confirmInput, s.tenant_slug)) {
			fault = {
				field: null,
				code: 'removal_confirm_mismatch',
				message: t('admin.onboarding.err.confirm_slug'),
				steps: [],
			};
			return;
		}
		void act(s, 'remove', async () => {
			const r = await api().removeSignup(s.id, confirmInput.trim());
			removalDone(r, 'admin.onboarding.removal.what');
		});
	}

	function retryRemoval(s: Signup) {
		void act(s, 'removal_retry', async () => {
			const r = await api().retryRemoval(s.id);
			removalDone(r, 'admin.onboarding.removal.retried_what');
		});
	}

	function removalDone(r: Signup, whatKey: AdminKey) {
		const state = r.removal?.state ?? r.removal_state;
		const what = t(whatKey);
		toast(
			state === 'done'
				? t('admin.onboarding.removal.done', { what })
				: state === 'pending'
					? t('admin.onboarding.removal.pending', { what })
					: t('admin.onboarding.removal.stopped_toast', {
							what,
							state: String(state),
						}),
			state === 'done' || state === 'pending' ? 'ok' : 'err',
		);
		patchRow(r);
		if (selectedId === r.id) {
			detail = r;
			mode = 'view';
		}
		void load();
	}

	const label = (s: Signup, action: Action, idle: AdminKey, running: AdminKey) =>
		busy?.id === s.id && busy.action === action ? t(running) : t(idle);

	// ---- invite -----------------------------------------------------------------------------------------------
	let inviteOpen = $state(false);
	let inv = $state(emptyInvite());
	let inviteTouched = $state(false);
	let inviting = $state(false);
	let inviteError = $state<Fault | null>(null);
	const inviteErrors = $derived(validateInvite(inv, t));
	const fieldMsg = (f: InviteField) =>
		inviteError?.field === f ? inviteError.message : inviteTouched ? (inviteErrors[f] ?? '') : '';
	const faultAttrs = (f: InviteField) =>
		fieldMsg(f) ? { 'aria-invalid': 'true' as const, 'aria-describedby': `inv-err-${f}` } : {};
	const inviteDirty = $derived(
		!inviting && Object.values(inv).some((v) => typeof v === 'string' && v.trim() !== ''),
	);

	function openInvite() {
		inv = emptyInvite();
		inviteTouched = false;
		inviteError = null;
		inviteOpen = true;
	}

	async function sendInvite(e: SubmitEvent) {
		e.preventDefault();
		if (inviting) return;
		inviteTouched = true;
		inviteError = null;
		if (Object.keys(inviteErrors).length) return;
		const input = toInviteInput(inv);
		inviting = true;
		try {
			const r = await api().inviteSignup(input);
			notice = {
				title: t('admin.onboarding.notice.invited_title'),
				text: t('admin.onboarding.notice.invited', {
					name: input.name,
					workspace: r.tenant.name,
					email: maskEmail(input.email),
					language: input.locale
						? t('admin.onboarding.notice.invited_language', {
								language: LOCALE_NAMES[input.locale],
							})
						: '',
					email_note: emailNote(r.steps, t),
					reused: r.reused_pending ? t('admin.onboarding.notice.invited_reused') : '',
				}),
				steps: r.steps,
			};
			toast(t('admin.onboarding.toast.invited'));
			inviteOpen = false;
			show('approved');
		} catch (err) {
			inviteError = uncertainFailure(err)
				? {
						field: null,
						code: 'no_answer',
						message: t('admin.onboarding.err.invite_unknown'),
						steps: [],
					}
				: inviteFault(err, t);
			if (uncertainFailure(err)) void load();
		} finally {
			inviting = false;
		}
	}

	onMount(() => {
		if (!allowed) return;
		const target = page.url.searchParams.get('signup');
		const action = page.url.searchParams.get('action');
		void load();
		if (target) {
			void select(target, action === 'approve' || action === 'reject' ? action : 'view').then(() => {
				if (detailState === 'missing') linkError = t('admin.onboarding.no_signup', { id: target });
			});
		}
	});
</script>

{#snippet journal(list: SignupStep[])}
	{#if list.length}
		<ol class="journal" aria-label={t('admin.onboarding.journal_aria')} data-testid="provisioning-steps">
			{#each list as st (st.step)}
				<li data-testid="provisioning-step" data-step={st.step} data-status={st.status}>
					<Chip text={st.status} variant={STEP_VARIANT[st.status] ?? 'muted'} />
					<b>{stepLabel(st.step, t)}</b>
					{#if st.attempts > 1}<span class="cell-sub">
							{t('admin.onboarding.attempts', { count: st.attempts })}
						</span>{/if}
					{#if st.status === 'pending' && st.next_attempt_at}<span class="cell-sub">
							{t('admin.onboarding.next_try', { when: when(st.next_attempt_at) })}
						</span>{/if}
					{#if st.code || st.message}
						<details class="raw">
							<summary>{t('admin.onboarding.error_details')}</summary>
							<code class="mono">{st.code ?? ''}</code>{#if st.message}<span class="cell-sub">
									{st.message}
								</span>{/if}
						</details>
					{/if}
				</li>
			{/each}
		</ol>
	{/if}
{/snippet}

{#snippet removalJournal(list: RemovalStep[])}
	<ol class="journal" aria-label={t('admin.onboarding.removal_journal_aria')} data-testid="removal-steps">
		{#each list as st (st.step)}
			<li data-testid="removal-step" data-step={st.step} data-status={st.status}>
				<Chip text={st.status} variant={REMOVAL_STEP_VARIANT[st.status] ?? 'muted'} />
				<b>{removalStepLabel(st.step, t)}</b>
				{#if st.attempts > 1}<span class="cell-sub">
						{t('admin.onboarding.attempts', { count: st.attempts })}
					</span>{/if}
				{#if st.code || st.message}
					<details class="raw">
						<summary>{t('common.details')}</summary>
						<code class="mono">{st.code ?? ''}</code>{#if st.message}<span class="cell-sub">
								{st.message}
							</span>{/if}
					</details>
				{/if}
			</li>
		{/each}
	</ol>
{/snippet}

{#snippet faultBox(f: Fault)}
	<Callout kind="err" title={f.code === 'no_answer' ? t('admin.onboarding.outcome_unknown') : f.code}>
		<span dir="auto">{f.message}</span>
	</Callout>
	{#if f.steps.length}
		<p class="note">{t('admin.onboarding.fault.resume')}</p>
		{@render journal(f.steps)}
	{/if}
{/snippet}

<header class="page-head">
	<div>
		<h1>{t('admin.onboarding.title')}</h1>
		<p>{t('admin.onboarding.intro')}</p>
	</div>
	{#if allowed && list.state !== 'off'}
		<button class="btn primary" type="button" data-testid="invite-open" onclick={openInvite}>
			{t('admin.onboarding.invite')}
		</button>
	{/if}
</header>

{#if !allowed}
	<Callout kind="err" title={t('admin.onboarding.super_admin_only')}>
		{t('admin.onboarding.super_admin_body')}
	</Callout>
{:else}
	{#if linkError}<Callout kind="err" title={t('admin.onboarding.link_not_found')}>{linkError}</Callout>{/if}
	{#if notice}
		<Callout kind="info" title={notice.title}>
			<span data-testid="onboarding-notice" dir="auto">{notice.text}</span>
			{@render journal(notice.steps)}
		</Callout>
	{/if}

	{#if list.state === 'off'}
		<Card>
			<div class="empty" role="status" data-testid="signups-off">
				<h2>{t('admin.onboarding.signups_off.title')}</h2>
				<p>
					{t('admin.onboarding.signups_off.before')} <code>signup_not_configured</code>
					{t('admin.onboarding.signups_off.middle')}
					<code>CAREBUS_SIGNUP_ENABLED</code>
					{t('admin.onboarding.signups_off.after')}
				</p>
				<p class="cell-sub" dir="auto">{list.message}</p>
			</div>
		</Card>
	{:else}
		<div class="split bar">
			<div class="seg" role="group" aria-label={t('admin.onboarding.filters_aria')}>
				{#each FILTERS as [f, nameKey] (f)}
					<button
						type="button"
						class="tab"
						class:on={filter === f}
						aria-pressed={filter === f}
						onclick={() => show(f)}
					>
						{t(nameKey)}{#if meta && f === 'pending'}<span class="count">
								{meta.pending}
							</span>{:else if meta && f === 'approved'}<span class="count">
								{meta.counts.approved}
							</span>{:else if meta && f === 'rejected'}<span class="count">
								{meta.counts.rejected}
							</span>{:else if meta && f === 'removed' && meta.counts.removed !== undefined}<span
								class="count"
							>
								{meta.counts.removed}
							</span>{/if}
					</button>
				{/each}
			</div>
			{#if meta}
				<span class="muted" data-testid="queue-meta">
					{t('admin.onboarding.queue_meta', {
						pending: meta.pending,
						cap: meta.queue_cap,
						received: meta.counts.received,
						when: when(meta.as_of),
					})}
				</span>
			{/if}
		</div>

		{#if list.state === 'loading'}
			<p class="muted" role="status">{t('admin.onboarding.loading_signups')}</p>
		{:else if list.state === 'error'}
			<Unavailable reason={list.message} retry={list.retryable ? () => void load() : undefined} />
		{:else if rows.length}
			<Card cls="flush">
				<div class="tbl-wrap">
					<table class="tbl" data-testid="signup-rows">
						<thead>
							<tr>
								<th>{t('admin.onboarding.col.requested')}</th>
								<th>{t('admin.onboarding.col.who')}</th>
								<th>{t('admin.onboarding.col.company')}</th>
								<th>{t('admin.onboarding.col.via')}</th>
								<th>{t('admin.onboarding.col.state')}</th>
								<th>{t('admin.onboarding.col.steps')}</th>
								<th aria-label={t('common.actions')}></th>
							</tr>
						</thead>
						<tbody>
							{#each rows as s (s.id)}
								{@const st = rowState(s)}
								{@const sum = stepSummary(s.steps)}
								<tr data-testid="signup-row" data-id={s.id} class:sel={selectedId === s.id}>
									<td class="nowrap">{when(s.created_at)}</td>
									<td>
										<button class="linkish" type="button" onclick={() => select(s.id)} dir="auto">
											{s.name}
										</button>
										<span class="cell-sub mono" dir="auto" title={t('admin.onboarding.email_hidden_title')}>
											{maskEmail(s.email)}
										</span>
									</td>
									<td dir="auto">{s.company ?? '—'}</td>
									<td>
										<Chip text={s.source} />
										<span class="cell-sub">{localeLabel(s.locale, t)}</span>
									</td>
									<td><Chip text={t(ROW_STATE[st].labelKey)} variant={ROW_STATE[st].variant} /></td>
									<td>
										{#if sum.total}
											<span data-testid="step-summary">
												{t('admin.onboarding.step_summary', {
													done: sum.done,
													total: sum.total,
												})}
											</span>
											{#if sum.failed.length}<span class="cell-sub err-text">
													{t('admin.onboarding.steps_failed', {
														steps: sum.failed.map((x) => stepLabel(x.step, t)).join(', '),
													})}
												</span>{:else if sum.pending.length}<span class="cell-sub">
													{t('admin.onboarding.step_next', {
														step: stepLabel(sum.pending[0]!.step, t),
													})}
												</span>{/if}
										{:else}
											<span class="muted">—</span>
										{/if}
										{#if uncertainEmail(s)}
											<span class="cell-sub warn-text" data-testid="uncertain-email">
												{t('admin.onboarding.email_unknown')}
											</span>
										{/if}
									</td>
									<td class="r nowrap">
										{#if s.status === 'pending'}
											<button
												class="btn sm primary"
												type="button"
												disabled={!!busy || s.approving}
												title={s.approving ? t('admin.onboarding.approve_running') : ''}
												onclick={() => select(s.id, 'approve')}
											>
												{t('admin.onboarding.approve')}
											</button>
											<button
												class="btn sm"
												type="button"
												disabled={!!busy}
												onclick={() => select(s.id, 'reject')}
											>
												{t('admin.onboarding.reject')}
											</button>
										{:else if canRetry(s)}
											<button
												class="btn sm"
												type="button"
												data-testid="signup-retry"
												disabled={!!busy}
												onclick={() => retry(s)}
											>
												{label(
													s,
													'retry',
													uncertainEmail(s) ? 'admin.onboarding.retry_ellipsis' : 'admin.onboarding.retry',
													'admin.onboarding.retrying',
												)}
											</button>
										{/if}
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</Card>
			{#if list.page.next}
				<button class="btn" type="button" disabled={loadingMore} onclick={more}>
					{loadingMore ? t('common.loading') : t('admin.onboarding.load_more')}
				</button>
			{/if}
		{:else}
			<Card>
				<p class="empty">
					{filter === 'pending'
						? t('admin.onboarding.empty.pending')
						: filter === 'failed'
							? list.page.next
								? t('admin.onboarding.empty.failed_more')
								: t('admin.onboarding.empty.failed')
							: filter === 'all'
								? t('admin.onboarding.empty.all')
								: t('admin.onboarding.empty.filtered', { filter })}
				</p>
				{#if filter === 'failed' && list.page.next}
					<button class="btn sm" type="button" disabled={loadingMore} onclick={more}>
						{loadingMore ? t('common.loading') : t('admin.onboarding.look_further')}
					</button>
				{/if}
			</Card>
		{/if}
	{/if}
{/if}

<Drawer
	bind:open={drawerOpen}
	title={detail ? (detail.company ?? detail.name) : t('admin.onboarding.signup')}
	wide
>
	{#snippet sub()}{#if detail}<span class="mono" dir="auto">{detail.email}</span>{/if}{/snippet}
	{#if detailState === 'loading'}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else if detailState === 'missing'}
		<Callout kind="err" title={t('admin.onboarding.not_found')}>
			{t('admin.onboarding.no_signup', { id: String(selectedId) })}
		</Callout>
	{:else if detailState === 'error' || !detail}
		<Unavailable
			reason={detailError || t('admin.onboarding.not_loaded_reason')}
			retry={() => selectedId && void readDetail(selectedId)}
		/>
	{:else}
		{@const s = detail}
		{@const st = rowState(s)}
		<div class="stack" data-testid="signup-detail" data-id={s.id}>
			{#if modeNote}<Callout kind="info" title={t('admin.onboarding.already_decided')}>
					{modeNote}
				</Callout>{/if}
			<div class="row">
				<Chip text={t(ROW_STATE[st].labelKey)} variant={ROW_STATE[st].variant} />
				<Chip text={t('admin.onboarding.via', { source: s.source })} />
				{#if s.invited_by}<Chip text={t('admin.onboarding.invited_by', { who: s.invited_by })} />{/if}
				<Chip text={localeLabel(s.locale, t)} variant="accent" />
				{#if s.trust}<Chip text={t('admin.onboarding.trust', { trust: s.trust })} variant="ok" />{/if}
			</div>
			<dl class="kv">
				<dt>{t('common.name')}</dt>
				<dd dir="auto">{s.name}</dd>
				<dt>{t('admin.onboarding.company')}</dt>
				<dd dir="auto">{s.company ?? '—'}</dd>
				<dt>{t('admin.onboarding.col.requested')}</dt>
				<dd>{when(s.created_at)}</dd>
				{#if s.status !== 'pending'}
					<dt>{t('admin.onboarding.decided')}</dt>
					<dd dir="auto">
						{when(s.decided_at)}{s.decided_by ? ` · ${s.decided_by}` : ''}{s.decided_via
							? ` · ${s.decided_via}`
							: ''}
					</dd>
				{/if}
				{#if s.tenant_id}
					<dt>{t('admin.onboarding.workspace')}</dt>
					<dd class="mono" dir="auto">{s.tenant_id}</dd>
				{/if}
				{#if s.reason}
					<dt>{t('admin.onboarding.reason')}</dt>
					<dd dir="auto">{s.reason}</dd>
				{/if}
				{#if repairLine(s.reject_repair)}
					<dt>{t('admin.onboarding.cleaned_up')}</dt>
					<dd dir="auto">{repairLine(s.reject_repair)}</dd>
				{/if}
			</dl>
			{#if s.message}<blockquote class="msg" dir="auto">{s.message}</blockquote>{/if}
			{#if uncertainEmail(s)}
				<Callout kind="gap" title={t('admin.onboarding.email_unknown_title')}>
					{t(UNCERTAIN_EMAIL_KEY)}
				</Callout>
			{/if}
			{#if s.steps.length}
				<div>
					<span class="label">{t('admin.onboarding.provisioning')}</span>
					{@render journal(s.steps)}
				</div>
			{/if}
			{#if s.removal}
				<div data-testid="removal" data-state={s.removal.state}>
					<span class="label" dir="auto">
						{t('admin.onboarding.removal_summary', {
							state: s.removal.state,
							who: s.removal.requested_by,
							when: when(s.removal.requested_at),
						})}
					</span>
					{#if s.removal.state === 'blocked' || s.removal.state === 'failed'}
						<Callout kind="err" title={t('admin.onboarding.removal_stopped')}>
							{t('admin.onboarding.removal_stopped_body')}
						</Callout>
					{/if}
					{@render removalJournal(s.removal.steps)}
				</div>
			{/if}

			{#if mode === 'approve'}
				<form class="stack confirm" onsubmit={approve} data-testid="approve-form">
					<div class="field">
						<label for="tenant-name">{t('admin.onboarding.workspace_name')}</label>
						<input
							id="tenant-name"
							class="input"
							bind:value={tenantNameInput}
							oninput={() => (tenantNameEdited = true)}
							minlength="2"
							maxlength="120"
							required
						/>
					</div>
					<div>
						<span class="label">{t('admin.onboarding.when_confirm')}</span>
						<ol class="plan">
							<li>{t('admin.onboarding.plan.login', { email: s.email })}</li>
							<li>
								{t('admin.onboarding.plan.workspace', {
									workspace: tenantNameInput.trim() || '…',
									admin: s.name,
								})}
							</li>
							<li>
								{t('admin.onboarding.plan.licences', {
									language: s.locale ? localeLabel(s.locale, t) : t('admin.onboarding.english'),
								})}
							</li>
						</ol>
					</div>
					{#if fault}{@render faultBox(fault)}{/if}
					<div class="row">
						<button class="btn primary" type="submit" disabled={!!busy}>
							{label(s, 'approve', 'admin.onboarding.approve_create', 'admin.onboarding.approving')}
						</button>
						<button class="btn" type="button" disabled={!!busy} onclick={() => enter('view', s)}>
							{t('common.cancel')}
						</button>
					</div>
				</form>
			{:else if mode === 'reject'}
				<form class="stack confirm" onsubmit={reject} data-testid="reject-form">
					<p class="note">
						{t('admin.onboarding.reject_note', { name: s.name })}
					</p>
					<div class="field">
						<label for="reject-reason">{t('admin.onboarding.reason_label')}</label>
						<textarea id="reject-reason" class="input" rows="3" maxlength="500" bind:value={reasonInput}
						></textarea>
					</div>
					{#if fault}{@render faultBox(fault)}{/if}
					<div class="row">
						<button class="btn danger" type="submit" disabled={!!busy}>
							{label(s, 'reject', 'admin.onboarding.reject_signup', 'admin.onboarding.rejecting')}
						</button>
						<button class="btn" type="button" disabled={!!busy} onclick={() => enter('view', s)}>
							{t('common.cancel')}
						</button>
					</div>
				</form>
			{:else if mode === 'remove'}
				<form class="stack confirm" onsubmit={remove} data-testid="remove-form">
					<div>
						<span class="label">{t('admin.onboarding.removing_workspace')}</span>
						<ol class="plan">
							<li>{t('admin.onboarding.remove.plan.suspend')}</li>
							<li>{t('admin.onboarding.remove.plan.members')}</li>
							<li>{t('admin.onboarding.remove.plan.licences')}</li>
							<li>{t('admin.onboarding.remove.plan.login', { email: s.email })}</li>
						</ol>
						<p class="note">{t('admin.onboarding.remove.irreversible')}</p>
					</div>
					<div class="field">
						<label for="remove-confirm">
							{t('admin.onboarding.remove.confirm_before')}
							<code class="mono">{s.tenant_slug ?? '…'}</code>
							{t('admin.onboarding.remove.confirm_after')}
						</label>
						<input
							id="remove-confirm"
							class="input mono"
							autocomplete="off"
							bind:value={confirmInput}
							data-testid="remove-confirm"
						/>
					</div>
					{#if fault}{@render faultBox(fault)}{/if}
					<div class="row">
						<button
							class="btn danger"
							type="submit"
							disabled={!!busy || !removalConfirmed(confirmInput, s.tenant_slug)}
						>
							{label(s, 'remove', 'admin.onboarding.remove_workspace', 'admin.onboarding.removing')}
						</button>
						<button class="btn" type="button" disabled={!!busy} onclick={() => enter('view', s)}>
							{t('common.cancel')}
						</button>
					</div>
				</form>
			{:else if mode === 'retry'}
				<div class="stack confirm" data-testid="retry-confirm">
					<p>
						{t('admin.onboarding.retry_text', {
							email: uncertainEmail(s) ? t('admin.onboarding.retry_email_suffix') : '',
						})}
					</p>
					{#if fault}{@render faultBox(fault)}{/if}
					<div class="row">
						<button class="btn primary" type="button" disabled={!!busy} onclick={() => retry(s, true)}>
							{label(s, 'retry', 'admin.onboarding.retry_failed_steps', 'admin.onboarding.retrying')}
						</button>
						<button class="btn" type="button" disabled={!!busy} onclick={() => enter('view', s)}>
							{t('common.cancel')}
						</button>
					</div>
				</div>
			{:else}
				{#if fault}{@render faultBox(fault)}{/if}
				<div class="row">
					{#if s.status === 'pending'}
						<button
							class="btn primary"
							type="button"
							disabled={!!busy || s.approving}
							onclick={() => enter('approve', s)}
						>
							{t('admin.onboarding.approve')}
						</button>
						<button class="btn" type="button" disabled={!!busy} onclick={() => enter('reject', s)}>
							{t('admin.onboarding.reject')}
						</button>
					{:else if canRetry(s)}
						<button
							class="btn"
							type="button"
							disabled={!!busy}
							onclick={() => (uncertainEmail(s) ? enter('retry', s) : retry(s, true))}
						>
							{label(
								s,
								'retry',
								uncertainEmail(s) ? 'admin.onboarding.retry_ellipsis' : 'admin.onboarding.retry_failed_steps',
								'admin.onboarding.retrying',
							)}
						</button>
					{/if}
					{#if canRemove(s)}
						<button
							class="btn danger"
							type="button"
							data-testid="signup-remove"
							disabled={!!busy || !s.tenant_slug}
							title={s.tenant_slug ? '' : t('admin.onboarding.loading_slug')}
							onclick={() => enter('remove', s)}
						>
							{t('admin.onboarding.remove_ellipsis')}
						</button>
					{/if}
					{#if canRetryRemoval(s)}
						<button
							class="btn"
							type="button"
							data-testid="removal-retry"
							disabled={!!busy}
							onclick={() => retryRemoval(s)}
						>
							{label(s, 'removal_retry', 'admin.onboarding.retry_removal', 'admin.onboarding.retrying')}
						</button>
					{/if}
					<button class="btn" type="button" onclick={() => readDetail(s.id)}>{t('common.reload')}</button>
				</div>
			{/if}
		</div>
	{/if}
</Drawer>

<Drawer bind:open={inviteOpen} title={t('admin.onboarding.invite_title')} dirty={inviteDirty}>
	{#snippet sub()}{t('admin.onboarding.invite_sub')}{/snippet}
	<form class="stack" onsubmit={sendInvite} data-testid="invite-form" novalidate>
		<div class="field">
			<label for="inv-email">{t('admin.onboarding.email')}</label>
			<input
				id="inv-email"
				class="input"
				type="email"
				autocomplete="off"
				bind:value={inv.email}
				{...faultAttrs('email')}
			/>
			{#if fieldMsg('email')}<span class="field-err" id="inv-err-email">{fieldMsg('email')}</span>{/if}
		</div>
		<div class="field">
			<label for="inv-name">{t('common.name')}</label>
			<input id="inv-name" class="input" bind:value={inv.name} {...faultAttrs('name')} />
			{#if fieldMsg('name')}<span class="field-err" id="inv-err-name">{fieldMsg('name')}</span>{/if}
		</div>
		<div class="field">
			<label for="inv-company">{t('admin.onboarding.company_optional')}</label>
			<input id="inv-company" class="input" bind:value={inv.company} {...faultAttrs('company')} />
			{#if fieldMsg('company')}<span class="field-err" id="inv-err-company">{fieldMsg('company')}</span>{/if}
		</div>
		<div class="field">
			<label for="inv-tenant">{t('admin.onboarding.workspace_optional')}</label>
			<input
				id="inv-tenant"
				class="input"
				bind:value={inv.tenantName}
				placeholder={inv.company || inv.name || t('admin.onboarding.workspace_placeholder')}
				{...faultAttrs('tenantName')}
			/>
			{#if fieldMsg('tenantName')}<span class="field-err" id="inv-err-tenantName">
					{fieldMsg('tenantName')}
				</span>{/if}
		</div>
		<div class="field">
			<label for="inv-locale">{t('admin.onboarding.language')}</label>
			<select id="inv-locale" class="input" bind:value={inv.locale} {...faultAttrs('locale')}>
				<option value="">{t('admin.onboarding.english_not_told')}</option>
				{#each SIGNUP_LOCALES as l (l)}<option value={l}>{LOCALE_NAMES[l]} ({l})</option>{/each}
			</select>
			{#if fieldMsg('locale')}<span class="field-err" id="inv-err-locale">{fieldMsg('locale')}</span>{/if}
		</div>
		<p class="note">
			{t('admin.onboarding.invite_note')}
		</p>
		{#if inviteError && !inviteError.field}{@render faultBox(inviteError)}{/if}
		<div class="row">
			<button class="btn primary" type="submit" disabled={inviting}>
				{inviting ? t('admin.onboarding.inviting') : t('admin.onboarding.invite_send')}
			</button>
		</div>
	</form>
</Drawer>

<style>
	.page-head {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		align-items: flex-start;
	}
	.bar {
		margin-bottom: 10px;
	}
	.linkish {
		border: 0;
		background: none;
		padding: 0;
		font: inherit;
		font-weight: 600;
		color: var(--accent);
		cursor: pointer;
		text-align: left;
	}
	.linkish:hover,
	.linkish:focus-visible {
		text-decoration: underline;
	}
	tr.sel {
		background: var(--sunk);
	}
	.nowrap {
		white-space: nowrap;
	}
	.err-text,
	.field-err {
		color: var(--err);
	}
	.field-err {
		font-size: 12px;
	}
	.warn-text {
		color: var(--warn);
	}
	.journal {
		margin: 6px 0 0;
		padding: 0;
		list-style: none;
		display: grid;
		gap: 6px;
		font-size: 13px;
	}
	.journal li {
		display: flex;
		gap: 8px;
		align-items: baseline;
		flex-wrap: wrap;
	}
	.raw {
		flex-basis: 100%;
		margin-left: 4px;
	}
	.raw summary {
		cursor: pointer;
		font-size: 12px;
		color: var(--muted);
	}
	.kv {
		display: grid;
		grid-template-columns: max-content minmax(0, 1fr);
		gap: 4px 14px;
		margin: 0;
		font-size: 13px;
	}
	.kv dt {
		color: var(--muted);
	}
	.kv dd {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.msg {
		margin: 0;
		padding: 8px 12px;
		border-left: 3px solid var(--line);
		color: var(--muted);
		white-space: pre-wrap;
	}
	.confirm {
		border-top: 1px solid var(--line);
		padding-top: 12px;
	}
	.plan {
		margin: 6px 0 0;
		padding-left: 20px;
		display: grid;
		gap: 4px;
	}
</style>
