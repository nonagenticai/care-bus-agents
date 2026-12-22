<script lang="ts">
	import { api, guard } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import { Resource } from '$lib/load.svelte';
	import {
		ACTION_LABEL,
		STATE_LABEL,
		actionsFor,
		fmtValue,
		sideBySide,
		type SideObject,
		type SideRow,
	} from '$lib/refinements';
	import type { Paged, RefinementOp, ReleaseConflict } from '$lib/api/types';
	import Card from '$lib/ui/Card.svelte';
	import Chip from '$lib/ui/Chip.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Loading from '$lib/ui/Loading.svelte';

	type Item = Record<string, unknown>;
	let {
		object,
		load,
		summary,
		conflicts,
		onchange,
		edit,
	}: {
		object: SideObject;
		/** One layer of the object's list route. */
		load: (layer: 'base' | 'tenant') => Promise<Paged<Item>>;
		/** The one-line value shown for a row that exists on one side only. */
		summary: (item: Item) => unknown;
		conflicts: ReleaseConflict[];
		/** After a refinement action: the page re-reads the conflicts. */
		onchange: () => void;
		/** Opens the page's editor for a visible row (objects with an override route, e.g. context spaces). */
		edit?: (row: SideRow) => void;
	} = $props();

	const layers = new Resource<{ base: Item[]; tenant: Item[] }>(
		async () => {
			const [b, t] = await Promise.all([load('base'), load('tenant')]);
			return { base: b.items, tenant: t.items };
		},
		(d) => d.base.length === 0 && d.tenant.length === 0,
	);
	layers.refresh();
	const canWrite = $derived(session.can('tenant_admin'));
	const rows = $derived(
		layers.value.state === 'ok'
			? sideBySide(object, layers.value.data.base, layers.value.data.tenant, conflicts, t)
			: [],
	);
	let busy = $state('');
	const VARIANT = { base: 'muted', override: 'accent', extension: 'ok', tombstone: 'warn' } as const;

	async function act(row: SideRow, op: RefinementOp) {
		if (busy) return;
		busy = `${row.keyText}:${op}`;
		const ok = await guard(
			() => api().refine(op, row.object, row.key),
			`${t(ACTION_LABEL[op])}: ${row.keyText}.`,
			t('jobs_content.refinements.table.not_changed'),
		);
		busy = '';
		if (ok) {
			await layers.refresh();
			onchange();
		}
	}
</script>

<Freshness resource={layers} />
{#if layers.value.state === 'loading'}
	<Loading />
{:else if layers.value.state === 'unavailable'}
	<Unavailable reason={layers.value.reason} retry={layers.retry} />
{:else if layers.value.state === 'empty'}
	<div class="empty">{t('jobs_content.refinements.table.empty')}</div>
{:else}
	<Card cls="flush">
		<div class="tbl-wrap">
			<table class="tbl stack-phone" data-testid="side-by-side-{object}">
				<thead>
					<tr>
						<th>{t('common.key')}</th><th>{t('jobs_content.refinements.table.state')}</th><th>
							{t('jobs_content.refinements.table.base')}
						</th><th>{t('jobs_content.refinements.table.yours')}</th><th aria-label={t('common.actions')}
						></th>
					</tr>
				</thead>
				<tbody>
					{#each rows as row (row.keyText)}
						<tr data-key={row.keyText}>
							<td class="mono" data-label={t('common.key')} dir="auto">{row.keyText}</td>
							<td data-label={t('jobs_content.refinements.table.state')}>
								<Chip text={t(STATE_LABEL[row.state])} variant={VARIANT[row.state]} />
								{#if row.conflict}<Chip
										text={t('jobs_content.refinements.table.release_conflict')}
										variant="err"
										title={row.conflict.kind}
									/>{/if}
							</td>
							{#if row.state === 'override'}
								<td data-label={t('jobs_content.refinements.table.base')}>
									{#each row.diff as d}<div>
											<span class="muted">{d.field}:</span> <span class="mono" dir="auto">{d.base}</span>
										</div>
									{:else}<span class="muted">{t('jobs_content.refinements.table.same')}</span>{/each}
								</td>
								<td data-label={t('jobs_content.refinements.table.yours')}>
									{#each row.diff as d}<div>
											<span class="muted">{d.field}:</span>{' '}
											<span class="mono" dir="auto">{d.tenant}</span>
										</div>
									{:else}<span class="muted">{t('jobs_content.refinements.table.no_changes')}</span>{/each}
								</td>
							{:else if row.state === 'base'}
								<td class="mono" data-label={t('jobs_content.refinements.table.base')} dir="auto">
									{fmtValue(summary(row.base!), t)}
								</td>
								<td class="muted" data-label={t('jobs_content.refinements.table.yours')}>
									{t('jobs_content.refinements.table.uses_base')}
								</td>
							{:else if row.state === 'extension'}
								<td class="muted" data-label={t('jobs_content.refinements.table.base')}>
									{t('jobs_content.refinements.table.not_in_release')}
								</td>
								<td class="mono" data-label={t('jobs_content.refinements.table.yours')} dir="auto">
									{fmtValue(summary(row.tenant!), t)}
								</td>
							{:else}
								<td class="mono" data-label={t('jobs_content.refinements.table.base')} dir="auto">
									{row.base ? fmtValue(summary(row.base), t) : t('jobs_content.refinements.table.gone')}
								</td>
								<td class="muted" data-label={t('jobs_content.refinements.table.yours')}>
									{t('jobs_content.refinements.table.hidden')}
								</td>
							{/if}
							<td class="r" data-label="">
								{#if edit && row.state !== 'tombstone'}
									<button
										class="btn sm"
										type="button"
										disabled={!canWrite || busy !== ''}
										title={canWrite ? '' : t('jobs_content.refinements.table.needs_admin')}
										onclick={() => edit(row)}
									>
										{t('common.edit')}
									</button>
								{/if}
								{#each actionsFor(row, true) as op}
									<button
										class="btn sm"
										type="button"
										disabled={!canWrite || busy !== ''}
										title={canWrite ? '' : t('jobs_content.refinements.table.needs_admin')}
										onclick={() => act(row, op)}
									>
										{t(ACTION_LABEL[op])}
									</button>
								{/each}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
{/if}
