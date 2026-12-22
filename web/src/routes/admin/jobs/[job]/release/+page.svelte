<script lang="ts">
	import { api, guard } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { ApiError } from '$lib/api/client';
	import { Resource } from '$lib/load.svelte';
	import { fmt } from '$lib/format';
	import { t } from '$lib/i18n/locale.svelte';
	import {
		CONFLICT_ACTION_LABEL,
		CONFLICT_KIND_LABEL,
		OBJECT_LABEL,
		conflictActions,
		conflictKeyText,
		conflictText,
	} from '$lib/conflicts';
	import type { Paged, RefinementOp, ReleaseConflict, ReleaseReport } from '$lib/api/types';
	import Callout from '$lib/ui/Callout.svelte';
	import Card from '$lib/ui/Card.svelte';
	import Chip from '$lib/ui/Chip.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import KeyValues from '$lib/ui/KeyValues.svelte';
	import Seg from '$lib/ui/Seg.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';

	/** null = the job never had a release (404 `release`). */
	const release = new Resource<ReleaseReport | null>(
		async () => {
			try {
				return await api().currentRelease();
			} catch (e) {
				if (e instanceof ApiError && e.status === 404) return null;
				throw e;
			}
		},
		(r) => r === null,
	);
	release.refresh();
	let status = $state<'open' | 'all'>('open');
	const conflicts = new Resource<Paged<ReleaseConflict>>(() => api().releaseConflicts(status));
	$effect(() => {
		void status;
		conflicts.refresh();
	});
	const canWrite = $derived(session.can('tenant_admin'));
	let busy = $state(false);
	const when = (iso: string | null) => (iso ? new Date(iso).toLocaleString('en-GB') : '—');
	/** An object name for people; an unknown object passes its code through. */
	const objectLabel = (object: string) => {
		const key = OBJECT_LABEL[object];
		return key ? t(key) : object;
	};
	/** A conflict kind for people; an unknown kind reads as its code. */
	const kindLabel = (kind: string) => {
		const key = CONFLICT_KIND_LABEL[kind];
		return key ? t(key) : kind.replaceAll('_', ' ');
	};
	/** A resolution's label; the record only names the two a conflict offers. */
	const actionLabel = (op: RefinementOp) => {
		const key = CONFLICT_ACTION_LABEL[op];
		return key ? t(key) : op;
	};

	async function resolve(c: ReleaseConflict, op: RefinementOp) {
		if (busy) return;
		busy = true;
		const ok = await guard(
			() => api().refine(op, c.object, c.key),
			`${actionLabel(op)}: ${conflictKeyText(c)}.`,
			t('jobs_content.release.not_resolved'),
		);
		busy = false;
		if (ok) await Promise.all([conflicts.refresh(), release.refresh()]);
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('jobs_content.release.title')}</h1>
		<p>{t('jobs_content.release.intro')}</p>
	</div>
</header>
{#if !canWrite}
	<Callout kind="info" title={t('jobs_content.release.read_only')}>
		{t('jobs_content.release.read_only_body')}
	</Callout>
{/if}

<Freshness resource={release} />
{#if release.value.state === 'loading'}
	<p class="muted">{t('common.loading')}</p>
{:else if release.value.state === 'unavailable'}
	<Unavailable reason={release.value.reason} retry={release.retry} />
{:else if release.value.state === 'empty'}
	<div class="empty">{t('jobs_content.release.empty')}</div>
{:else}
	{const r = $derived(release.value.data!)}
	<Card title={t('jobs_content.release.current')} sub={r.release_id}>
		<KeyValues
			pairs={[
				[t('jobs_content.release.label.release'), r.release_id],
				[t('jobs_content.release.label.hash'), r.hash],
				[
					t('jobs_content.release.label.applied'),
					r.applied
						? t('jobs_content.release.applied_by', { when: when(r.applied_at), who: r.applied_by })
						: t('jobs_content.release.not_applied'),
				],
				[t('jobs_content.release.label.previous'), r.previous_release_id ?? '—'],
				[t('jobs_content.release.label.open_conflicts'), fmt.n(r.conflicts.length)],
				[
					t('jobs_content.release.label.objects'),
					Object.entries(r.counts)
						.filter(([, n]) => n > 0)
						.map(([k, n]) => `${OBJECT_LABEL[k] ? t(OBJECT_LABEL[k]) : k.replaceAll('_', ' ')} ${n}`)
						.join(' · ') || '—',
				],
			]}
		/>
	</Card>
{/if}

<Card title={t('jobs_content.release.conflicts')} sub={t('jobs_content.release.conflicts_sub')}>
	{#snippet actions()}
		<Freshness resource={conflicts} />
		<Seg
			items={[
				['open', t('jobs_content.release.show.open')],
				['all', t('jobs_content.release.show.all')],
			]}
			bind:active={status}
			label={t('jobs_content.release.show_aria')}
		/>
	{/snippet}
	{#if conflicts.value.state === 'loading'}
		<p class="muted">{t('common.loading')}</p>
	{:else if conflicts.value.state === 'unavailable'}
		<Unavailable reason={conflicts.value.reason} retry={conflicts.retry} />
	{:else if conflicts.value.state === 'empty'}
		<div class="empty">
			{status === 'open' ? t('jobs_content.release.empty_open') : t('jobs_content.release.empty_all')}
		</div>
	{:else}
		<div class="tbl-wrap">
			<table class="tbl stack-phone" data-testid="release-conflicts">
				<thead>
					<tr>
						<th>{t('jobs_content.release.col.object')}</th><th>{t('common.key')}</th><th>
							{t('jobs_content.release.col.conflict')}
						</th><th>{t('jobs_content.release.col.release')}</th><th>
							{t('jobs_content.release.col.detected')}
						</th><th>{t('jobs_content.release.col.resolution')}</th><th aria-label={t('common.actions')}></th>
					</tr>
				</thead>
				<tbody>
					{#each conflicts.value.data.items as c (c.id)}
						<tr data-conflict={c.id}>
							<td data-label={t('jobs_content.release.col.object')}>{objectLabel(c.object)}</td>
							<td class="mono" data-label={t('common.key')} dir="auto">{conflictKeyText(c)}</td>
							<td data-label={t('jobs_content.release.col.conflict')}>
								<Chip text={kindLabel(c.kind)} variant={c.resolved_at ? 'muted' : 'warn'} />
								<span dir="auto">{conflictText(c, t)}</span>
								{#if c.base_hash_before || c.base_hash_after}<span class="cell-sub mono" dir="auto">
										{t('jobs_content.release.base_hash', {
											before: c.base_hash_before ? c.base_hash_before.slice(0, 10) : '—',
											after: c.base_hash_after ? c.base_hash_after.slice(0, 10) : '—',
										})}
									</span>{/if}
							</td>
							<td class="mono" data-label={t('jobs_content.release.col.release')} dir="auto">
								{c.release_id}
							</td>
							<td data-label={t('jobs_content.release.col.detected')}>{when(c.detected_at)}</td>
							<td data-label={t('jobs_content.release.col.resolution')} dir="auto">
								{c.resolution
									? t('jobs_content.release.resolved_by', {
											resolution: c.resolution,
											who: c.resolved_by ?? '—',
										})
									: t('jobs_content.release.open')}
							</td>
							<td class="r" data-label="">
								{#each conflictActions(c, true) as op}
									<button
										class="btn sm"
										type="button"
										disabled={!canWrite || busy}
										title={canWrite ? '' : t('jobs_content.release.needs_admin')}
										onclick={() => resolve(c, op)}
									>
										{actionLabel(op)}
									</button>
								{/each}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</Card>
