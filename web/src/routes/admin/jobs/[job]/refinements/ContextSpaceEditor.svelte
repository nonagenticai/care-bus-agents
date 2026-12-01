<script lang="ts">
	import { untrack } from 'svelte';
	import { api } from '$lib/app.svelte';
	import { ApiError } from '$lib/api/client';
	import type { ContextSpace } from '$lib/api/types';
	import { t } from '$lib/i18n/locale.svelte';
	import { toast } from '$lib/ui/toaster.svelte';
	import {
		SPACE_FIELD_LABEL,
		SPACE_ROUTING,
		fmtValue,
		spaceDraft,
		spaceFormErrors,
		spacePatch,
		type SpaceDraft,
	} from '$lib/refinements';

	let {
		base,
		tenant,
		dirty = $bindable(false),
		onsaved,
		oncancel,
	}: {
		/** The release's row (null for a space of the tenant's own). */
		base: ContextSpace | null;
		/** This tenant's row (null when the space uses the base). */
		tenant: ContextSpace | null;
		dirty?: boolean;
		onsaved: () => void;
		oncancel: () => void;
	} = $props();

	// The values in force now: the tenant row when there is one, else the base row.
	const current = $derived((tenant ?? base)!);
	// The form starts from the current values; the page remounts the editor per row.
	let draft = $state<SpaceDraft>(untrack(() => spaceDraft((tenant ?? base)!)));
	const patch = $derived(spacePatch(current, draft));
	const errors = $derived(spaceFormErrors(draft, t));
	$effect(() => {
		dirty = Object.keys(patch).length > 0;
	});

	let entityNames = $state<string[]>([]);
	void api()
		.entities()
		.then((p) => (entityNames = p.items.map((e) => e.name)))
		.catch(() => (entityNames = []));
	// Entities the space names stay listed even if the ontology no longer has them (the server rejects those).
	const choices = $derived([...new Set([...entityNames, ...draft.entities])].sort());

	let saving = $state(false);
	let apiError = $state('');
	async function save() {
		if (saving || errors.length || !dirty) return;
		saving = true;
		apiError = '';
		try {
			await api().saveContextSpace(current.key, patch);
			toast(t('jobs_content.refinements.space.saved', { key: current.key }));
			dirty = false;
			onsaved();
		} catch (e) {
			apiError = e instanceof ApiError ? e.message : t('jobs_content.refinements.space.save_failed');
		} finally {
			saving = false;
		}
	}
	function toggle(name: string, on: boolean) {
		draft.entities = on ? [...draft.entities, name] : draft.entities.filter((x) => x !== name);
	}
</script>

<form
	class="stack"
	novalidate
	data-testid="context-space-editor"
	onsubmit={(e) => {
		e.preventDefault();
		save();
	}}
>
	<p class="muted">{t('jobs_content.refinements.space.intro')}</p>
	<div class="tbl-wrap">
		<table class="tbl dense">
			<thead>
				<tr>
					<th>{t('jobs_content.refinements.space.field')}</th><th>
						{t('jobs_content.refinements.space.base')}
					</th><th>{t('jobs_content.refinements.space.yours')}</th>
				</tr>
			</thead>
			<tbody>
				{#each SPACE_ROUTING as f}
					<tr>
						<td>{t(SPACE_FIELD_LABEL[f])}</td>
						<td class="mono" dir="auto">{fmtValue(base?.[f], t)}</td>
						<td class="muted" title={t('jobs_content.refinements.space.routing_title')}>
							<span class="mono" dir="auto">{fmtValue(current[f], t)}</span>{t(
								'jobs_content.refinements.space.from_release',
							)}
						</td>
					</tr>
				{/each}
				<tr>
					<td><label for="cs-label">{t(SPACE_FIELD_LABEL.label)}</label></td>
					<td dir="auto">{fmtValue(base?.label, t)}</td>
					<td>
						<input id="cs-label" class="input" bind:value={draft.label} autocomplete="off" dir="auto" />
					</td>
				</tr>
				<tr>
					<td><label for="cs-required">{t(SPACE_FIELD_LABEL.required)}</label></td>
					<td class="mono" dir="auto">{fmtValue(base?.required, t)}</td>
					<td>
						<input
							id="cs-required"
							class="input mono"
							bind:value={draft.required}
							placeholder={t('jobs_content.refinements.space.required_placeholder')}
							autocomplete="off"
							dir="auto"
						/>
						<span class="muted small">{t('jobs_content.refinements.space.required_hint')}</span>
					</td>
				</tr>
				<tr>
					<td>{t(SPACE_FIELD_LABEL.entities)}</td>
					<td class="mono" dir="auto">{fmtValue(base?.entities, t)}</td>
					<td>
						<fieldset class="choices" aria-label={t(SPACE_FIELD_LABEL.entities)}>
							{#each choices as name (name)}
								<label class="choice">
									<input
										type="checkbox"
										checked={draft.entities.includes(name)}
										onchange={(e) => toggle(name, e.currentTarget.checked)}
									/>
									<span class="mono" dir="auto">{name}</span>
								</label>
							{:else}<span class="muted">{t('jobs_content.refinements.space.no_entities')}</span>{/each}
						</fieldset>
					</td>
				</tr>
			</tbody>
		</table>
	</div>
	{#if errors.length}
		<div class="callout err" role="alert">
			<strong>{t('jobs_content.refinements.fix_first')}</strong>
			<span>{errors.join(' ')}</span>
		</div>
	{/if}
	{#if apiError}
		<div class="callout err" role="alert">
			<strong>{t('jobs_content.refinements.not_saved')}</strong><span dir="auto">{apiError}</span>
		</div>
	{/if}
	<div class="row">
		<button type="submit" class="btn primary" disabled={saving || !dirty || errors.length > 0}>
			{saving ? t('jobs_content.refinements.saving') : t('jobs_content.refinements.save_version')}
		</button>
		<button type="button" class="btn" onclick={oncancel}>{t('common.cancel')}</button>
	</div>
</form>

<style>
	.choices {
		border: 0;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
	}
	.choice {
		display: inline-flex;
		align-items: center;
		gap: 4px;
	}
	.small {
		display: block;
		font-size: 12px;
	}
</style>
