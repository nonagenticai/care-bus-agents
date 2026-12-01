<script lang="ts">
	// One research run (plan 18): status, the verified memo, its claims with their citations, and the step timeline.
	// A run that is not finished is read again every 3 s until it is; a failed read backs off ($lib/poll).
	import { untrack } from 'svelte';
	import { api } from '$lib/app.svelte';
	import { ApiError } from '$lib/api/client';
	import { afterPollError } from '$lib/poll';
	import { fmt } from '$lib/format';
	import { t } from '$lib/i18n/locale.svelte';
	import { languageName } from '$lib/languages';
	import { toast } from '$lib/ui/toaster.svelte';
	import {
		RESEARCH_POLL_MS,
		budgetLabel,
		citationHref,
		claimsWithCitations,
		isTerminal,
		legalBanner,
		profileLabel,
		statusLabel,
		statusWord,
		verifyDetailText,
		verifyLabel,
		verifyVariant,
		when,
		type ResearchRun,
		type ResearchRunDetail,
	} from '$lib/api/research';
	import Callout from '$lib/ui/Callout.svelte';
	import Chip from '$lib/ui/Chip.svelte';
	import KeyValues from '$lib/ui/KeyValues.svelte';
	import Status from '$lib/ui/Status.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';

	let {
		id,
		canWrite = false,
		onchange,
	}: {
		id: string;
		/** Any member of the tenant may cancel; false hides nothing but disables Cancel. */
		canWrite?: boolean;
		/** Called with the run after every read and cancel, so the list row keeps up. */
		onchange?: (run: ResearchRun) => void;
	} = $props();

	let detail = $state<ResearchRunDetail | null>(null);
	/** The step whose request/response is expanded (steps_full). */
	let openStep = $state<number | null>(null);
	let loadError = $state('');
	/** Why following the run stopped before it ended. */
	let pollErr = $state('');
	let cancelling = $state(false);
	let cancelError = $state('');
	let failures = 0;
	let timer: ReturnType<typeof setTimeout> | undefined;
	/** Bumped per id: a read for another (or a closed) run is dropped. */
	let gen = 0;

	async function read(g: number) {
		let d: ResearchRunDetail;
		try {
			// steps_full carries each step's request/response; the timeline row expands to it.
			d = await api().researchRun(id, { stepsFull: true });
		} catch (e) {
			if (g !== gen) return;
			if (!detail) {
				loadError = e instanceof Error ? e.message : String(e);
				return;
			}
			failures += 1;
			const step = afterPollError(e, failures, RESEARCH_POLL_MS);
			if (step.kind === 'retry') {
				timer = setTimeout(() => read(g), step.delay);
				return;
			}
			pollErr =
				step.kind === 'gone'
					? t('jobs_content.research.detail.not_found')
					: step.kind === 'auth'
						? step.message
						: t('jobs_content.research.detail.poll_stopped', {
								count: failures,
								message: step.message,
							});
			return;
		}
		if (g !== gen) return;
		failures = 0;
		detail = d;
		loadError = '';
		pollErr = '';
		onchange?.(d.run);
		if (!isTerminal(d.run.status)) timer = setTimeout(() => read(g), RESEARCH_POLL_MS);
	}

	function start() {
		clearTimeout(timer);
		const g = ++gen;
		failures = 0;
		detail = null;
		loadError = '';
		pollErr = '';
		cancelError = '';
		void read(g);
	}

	function retryFollow() {
		clearTimeout(timer);
		failures = 0;
		pollErr = '';
		void read(gen);
	}

	$effect(() => {
		void id;
		untrack(start);
		return () => {
			gen += 1;
			clearTimeout(timer);
		};
	});

	async function cancel() {
		if (!detail || cancelling || !canWrite) return;
		cancelling = true;
		cancelError = '';
		try {
			const run = await api().cancelResearchRun(detail.run.id);
			detail = { ...detail, run };
			onchange?.(run);
			toast(
				run.status === 'cancelled'
					? t('jobs_content.research.detail.cancelled')
					: t('jobs_content.research.detail.cancel_requested_toast'),
			);
		} catch (e) {
			cancelError =
				e instanceof ApiError && e.code === 'run_finished'
					? t('jobs_content.research.detail.already_finished')
					: e instanceof Error
						? e.message
						: String(e);
			retryFollow();
		} finally {
			cancelling = false;
		}
	}

	const claims = $derived(detail ? claimsWithCitations(detail) : []);
	const budgetText = (b: Record<string, unknown>) =>
		Object.keys(b).length
			? Object.entries(b)
					.map(([k, v]) => `${budgetLabel(k)} ${v}`)
					.join(' · ')
			: t('jobs_content.research.budget.defaults');
	// Typed here, not in the template: prettier-plugin-svelte drops generic arguments
	// written inside a markup expression.
	const budgetOf = (b: unknown) => budgetText(b as Record<string, unknown>);
</script>

{#if loadError}
	<Unavailable reason={loadError} retry={start} />
{:else if !detail}
	<p class="muted">{t('common.loading')}</p>
{:else}
	{@const r = detail.run}
	{#if r.profile === 'legal'}
		<div class="callout gap rs-legal" role="note" aria-label={t('jobs_content.research.detail.legal_aria')}>
			<strong>{legalBanner()}</strong>
		</div>
	{/if}
	<div class="rs-head">
		<Status word={statusWord(r.status)} label={statusLabel(r.status)} />
		{#if r.cancel_requested && !isTerminal(r.status)}<Chip
				text={t('jobs_content.research.detail.cancel_requested_chip')}
				variant="warn"
			/>{/if}
		{#if !isTerminal(r.status)}
			<span class="muted" data-testid="following">
				{t('jobs_content.research.detail.updating_every', { seconds: RESEARCH_POLL_MS / 1000 })}
			</span>
			<button
				class="btn sm danger"
				type="button"
				disabled={!canWrite || cancelling || r.cancel_requested}
				title={canWrite ? '' : t('jobs_content.research.needs_role')}
				onclick={cancel}
			>
				{cancelling ? t('jobs_content.research.detail.cancelling') : t('jobs_content.research.detail.cancel')}
			</button>
		{/if}
	</div>
	{#if pollErr}
		<div class="callout err" role="alert" data-testid="poll-error">
			<span dir="auto">{pollErr}</span>
			<button class="btn sm" type="button" onclick={retryFollow}>
				{t('jobs_content.research.detail.follow_again')}
			</button>
		</div>
	{/if}
	{#if cancelError}<Callout kind="err" title={t('jobs_content.research.detail.not_cancelled')}>
			<span dir="auto">{cancelError}</span>
		</Callout>{/if}
	{#if r.error}<Callout kind="err" title={t('jobs_content.research.detail.run_failed')}>
			<span dir="auto">{r.error}</span>
		</Callout>{/if}
	<KeyValues
		pairs={[
			[t('jobs_content.research.detail.profile'), profileLabel(r.profile)],
			[
				t('jobs_content.research.detail.language'),
				r.language ? languageName(r.language) : t('jobs_content.research.detail.not_recorded'),
			],
			[t('jobs_content.research.detail.steps'), fmt.n(r.steps_used)],
			[t('jobs_content.research.detail.tokens'), fmt.n(r.tokens_used)],
			[t('jobs_content.research.detail.attempts'), fmt.n(r.attempts)],
			[t('jobs_content.research.detail.limits'), budgetOf(r.budget)],
			[
				t('jobs_content.research.detail.stores'),
				r.store_ids.length ? String(r.store_ids.length) : t('jobs_content.research.detail.none'),
			],
			[t('jobs_content.research.detail.created'), `${when(r.created_at)} · ${r.created_by}`],
			[t('jobs_content.research.detail.started'), when(r.started_at)],
			[t('jobs_content.research.detail.finished'), when(r.finished_at)],
		]}
	/>
	<h3>{t('jobs_content.research.detail.question')}</h3>
	<p class="rs-pre" dir="auto">{r.question}</p>

	<h3>{t('jobs_content.research.detail.report')}</h3>
	{#if r.report}
		<!-- No markdown renderer in this app: the memo is shown as its markdown text. -->
		<pre class="rs-report" data-testid="report" dir="auto">{r.report}</pre>
	{:else}
		<p class="muted">
			{isTerminal(r.status)
				? t('jobs_content.research.detail.no_report')
				: t('jobs_content.research.detail.report_pending')}
		</p>
	{/if}

	<h3>{t('jobs_content.research.detail.claims')}</h3>
	{#if claims.length === 0}
		<p class="muted">{t('jobs_content.research.detail.no_claims')}</p>
	{:else}
		<ol class="rs-claims" aria-label={t('jobs_content.research.detail.claims')}>
			{#each claims as { claim, citations } (claim.id)}
				<li>
					<div class="rs-claim-head">
						<span dir="auto">{claim.text}</span>
						<Status
							word={claim.status === 'supported' ? 'ok' : claim.status === 'unsupported' ? 'err' : 'queued'}
							label={claim.status}
						/>
					</div>
					{#if citations.length === 0}
						<p class="muted">{t('jobs_content.research.detail.no_citations')}</p>
					{:else}
						<ul class="rs-cites">
							{#each citations as c (c.id)}
								{@const href = citationHref(c)}
								{@const detailText = verifyDetailText(c.verify_detail)}
								<li class="rs-cite">
									<div class="rs-cite-head">
										<Chip text={c.source_kind} variant="accent" />
										{#if href}<a class="mono" {href} target="_blank" rel="noopener noreferrer" dir="auto">
												{c.locator}
											</a>{:else}<span class="mono" dir="auto">{c.locator}</span>{/if}
										{#if c.title}<span class="muted" dir="auto">{c.title}</span>{/if}
										<Chip
											text={verifyLabel(c.verify_status)}
											variant={verifyVariant(c.verify_status)}
											title={detailText || undefined}
										/>
									</div>
									<blockquote dir="auto">{c.quote}</blockquote>
								</li>
							{/each}
						</ul>
					{/if}
				</li>
			{/each}
		</ol>
	{/if}

	<details class="rs-steps">
		<summary>{t('jobs_content.research.detail.steps_count', { count: detail.steps.length })}</summary>
		{#if detail.steps.length === 0}
			<p class="muted">{t('jobs_content.research.detail.no_steps')}</p>
		{:else}
			<div class="tbl-wrap">
				<table class="tbl" aria-label={t('jobs_content.research.detail.steps')}>
					<thead>
						<tr>
							<th class="r">#</th><th>{t('jobs_content.research.detail.col.kind')}</th><th>
								{t('jobs_content.research.detail.col.tool')}
							</th><th>{t('common.status')}</th><th class="r">
								{t('jobs_content.research.detail.col.duration')}
							</th><th aria-label={t('jobs_content.research.detail.col.detail')}></th>
						</tr>
					</thead>
					<tbody>
						{#each detail.steps as s (s.ordinal)}
							{@const hasDetail = s.request !== undefined || s.response !== undefined}
							<tr>
								<td class="r">{s.ordinal}</td>
								<td>{s.kind}</td>
								<td class="mono" dir="auto">{s.tool ?? '—'}</td>
								<td>
									<Status
										word={s.status === 'denied' ? 'warn' : s.status === 'error' ? 'err' : 'ok'}
										label={s.status}
									/>
								</td>
								<td class="r">{fmt.ms(s.duration_ms)}</td>
								<td class="r">
									{#if hasDetail}
										<button
											class="btn sm"
											type="button"
											aria-expanded={openStep === s.ordinal}
											onclick={() => (openStep = openStep === s.ordinal ? null : s.ordinal)}
										>
											{openStep === s.ordinal
												? t('jobs_content.research.detail.hide')
												: t('jobs_content.research.detail.show')}
										</button>
									{/if}
								</td>
							</tr>
							{#if openStep === s.ordinal}
								<tr>
									<td colspan="6">
										<pre class="code" dir="auto">{JSON.stringify(
												{ request: s.request ?? null, response: s.response ?? null },
												null,
												2,
											)}</pre>
									</td>
								</tr>
							{/if}
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</details>
{/if}

<style>
	.rs-legal {
		margin-bottom: 12px;
	}
	.rs-head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
		margin-bottom: 12px;
	}
	.rs-pre,
	.rs-report {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.rs-report {
		font: inherit;
		margin: 0;
		padding: 12px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--panel);
	}
	.rs-claims {
		display: grid;
		gap: 12px;
		padding-left: 20px;
	}
	.rs-claim-head,
	.rs-cite-head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}
	.rs-cites {
		display: grid;
		gap: 8px;
		list-style: none;
		padding: 0;
		margin: 8px 0 0;
	}
	.rs-cite a,
	.rs-cite .mono {
		overflow-wrap: anywhere;
	}
	.rs-cite blockquote {
		margin: 4px 0 0;
		padding-left: 10px;
		border-left: 3px solid var(--line);
		color: var(--muted);
		white-space: pre-wrap;
	}
	.rs-steps {
		margin-top: 16px;
	}
	.rs-steps summary {
		cursor: pointer;
		font-weight: 600;
	}
</style>
