<script lang="ts">
	import { jobPath } from '$lib/scope';
	import { app } from '$lib/app.svelte';
	import type { SourceMapping } from '$lib/api/types';
	import { mapAllFields, unmappedCount } from '$lib/sources';
	import { t } from '$lib/i18n/locale.svelte';
	let {
		rows = $bindable(),
		options,
		fields,
		disabled,
		why = '',
	}: {
		rows: SourceMapping[];
		options: { entity: string; attribute: string; label: string }[];
		fields: string[];
		disabled: boolean;
		why?: string;
	} = $props();
	const listId = `source-fields-${Math.random().toString(36).slice(2)}`;
	const target = (m: SourceMapping) => (m.entity ? `${m.entity}.${m.attribute}` : '');
	const unmapped = $derived(unmappedCount(fields, rows));
	let note = $state('');
	function setTarget(i: number, v: string) {
		const [entity = '', attribute = ''] = v.split('.');
		rows[i] = { ...rows[i]!, entity, attribute };
	}
	function mapAll() {
		const r = mapAllFields(fields, rows, options);
		rows = r.rows;
		const rest = r.added - r.matched;
		note =
			(r.added === 1
				? t('knowledge.source.map.added_one', { added: r.added, matched: r.matched })
				: t('knowledge.source.map.added_many', { added: r.added, matched: r.matched })) +
			(rest ? t('knowledge.source.map.pick_rest', { count: rest }) : '');
	}
	function add() {
		rows = [...rows, { source_field: '', entity: '', attribute: '' }];
		note = options.length ? '' : t('knowledge.source.map.row_no_attrs');
	}
</script>

{#if options.length === 0}
	<div class="callout gap" role="note">
		<strong>{t('knowledge.source.map.no_attrs_title')}</strong>
		<span>
			{t('knowledge.source.map.no_attrs_lead')}<a href={jobPath(app.job, '/ontology')}>
				{t('knowledge.source.map.no_attrs_link')}
			</a>{t('knowledge.source.map.no_attrs_tail')}
		</span>
	</div>
{/if}
<div class="tbl-wrap">
	<table class="tbl dense stack-phone">
		<thead>
			<tr>
				<th>{t('knowledge.source.map.col_field')}</th><th>{t('knowledge.source.map.col_attribute')}</th><th
				></th>
			</tr>
		</thead>
		<tbody>
			{#each rows as m, i}
				<tr>
					<td data-label={t('knowledge.source.map.col_field')}>
						<input
							class="input mono"
							list={listId}
							bind:value={m.source_field}
							aria-label={t('knowledge.source.map.col_field')}
							{disabled}
						/>
					</td>
					<td data-label={t('knowledge.source.map.col_attribute')}>
						<select
							class="input"
							value={target(m)}
							onchange={(e) => setTarget(i, e.currentTarget.value)}
							aria-label={t('knowledge.source.map.col_attribute')}
							{disabled}
						>
							<option value="">{t('knowledge.source.map.pick')}</option>
							{#each options as o}<option value={`${o.entity}.${o.attribute}`}>{o.label}</option>{/each}
						</select>
					</td>
					<td data-label="">
						<button
							type="button"
							class="btn sm"
							{disabled}
							title={why}
							onclick={() => (rows = rows.filter((_, j) => j !== i))}
						>
							{t('common.remove')}
						</button>
					</td>
				</tr>
			{:else}
				<tr>
					<td colspan="3" class="muted" data-label="">
						{t('knowledge.source.map.empty')}{fields.length ? '' : t('knowledge.source.map.empty_hint')}
					</td>
				</tr>
			{/each}
		</tbody>
	</table>
</div>
<datalist id={listId}>
	{#each fields as f}<option value={f}></option>{/each}
</datalist>
<div class="actions">
	<button type="button" class="btn sm" {disabled} title={why} onclick={add}>
		{t('knowledge.source.map.add')}
	</button>
	{#if unmapped > 0}
		<button type="button" class="btn sm" {disabled} title={why} onclick={mapAll}>
			{unmapped === 1
				? t('knowledge.source.map.all_one', { count: unmapped })
				: t('knowledge.source.map.all_many', { count: unmapped })}
		</button>
	{/if}
	{#if note}<span class="muted" role="status">{note}</span>{/if}
</div>
