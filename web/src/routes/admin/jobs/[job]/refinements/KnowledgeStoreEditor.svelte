<script lang="ts">
	import { untrack } from 'svelte';
	import { api, guard } from '$lib/app.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import type { KnowledgeStoreItem, StoreNode } from '$lib/api/types';
	import {
		STORE_LABEL_MAX,
		leafStores,
		storeDraft,
		storeDirty,
		storeFormErrors,
		storePatch,
		type StoreDraft,
	} from '$lib/refinements';

	let {
		base,
		tenant,
		dirty = $bindable(false),
		onsaved,
		oncancel,
	}: {
		/** The release's row (null for a store of the tenant's own). */
		base: KnowledgeStoreItem | null;
		/** This tenant's row (null when the store uses the base). */
		tenant: KnowledgeStoreItem | null;
		dirty?: boolean;
		onsaved: () => void;
		oncancel: () => void;
	} = $props();

	// The values in force now: the tenant row when there is one, else the base row.
	const current = $derived((tenant ?? base)!);
	// The form starts from the current values; the page remounts the editor per row.
	let draft = $state<StoreDraft>(untrack(() => storeDraft(tenant ?? base!)));
	const changed = $derived(storeDirty(current, draft));
	const errors = $derived(storeFormErrors(draft, t));
	$effect(() => {
		dirty = changed;
	});

	let stores = $state<StoreNode[]>([]);
	let storesLoaded = $state(false);
	let storesFailed = $state(false);
	void api()
		.stores()
		.then((p) => {
			stores = leafStores(p.items);
			storesLoaded = true;
		})
		.catch(() => (storesFailed = true));
	const currentName = $derived(stores.find((s) => s.id === draft.strata_store_id)?.name ?? null);
	const baseName = $derived(stores.find((s) => s.id === base?.strata_store_id)?.name ?? null);

	let saving = $state(false);
	async function save() {
		if (saving || errors.length || !changed) return;
		saving = true;
		const ok = await guard(
			() => api().saveKnowledgeStore(current.key, storePatch(current, draft)),
			t('jobs_content.refinements.store.saved', { key: current.key }),
		);
		saving = false;
		if (ok) {
			dirty = false;
			onsaved();
		}
	}
</script>

<form
	class="stack"
	novalidate
	data-testid="knowledge-store-editor"
	onsubmit={(e) => {
		e.preventDefault();
		save();
	}}
>
	<p class="muted">{t('jobs_content.refinements.store.intro')}</p>
	<div class="field">
		<label for="ks-label">{t('jobs_content.refinements.store.label')}</label>
		<input
			id="ks-label"
			class="input"
			bind:value={draft.label}
			autocomplete="off"
			maxlength={STORE_LABEL_MAX}
			dir="auto"
		/>
		{#if base && base.label !== current.label}
			<span class="muted small" dir="auto">
				{t('jobs_content.refinements.store.release_label', { label: base.label })}
			</span>
		{/if}
	</div>
	<div class="field">
		<label for="ks-store">{t('jobs_content.refinements.store.strata_store')}</label>
		<select id="ks-store" class="input" bind:value={draft.strata_store_id}>
			<option value={null}>{t('jobs_content.refinements.store.not_bound')}</option>
			{#each stores as s (s.id)}
				<option value={s.id}>{s.name}</option>
			{/each}
		</select>
		{#if storesFailed}
			<p class="muted small">{t('jobs_content.refinements.store.list_failed')}</p>
		{:else if base && base.strata_store_id !== current.strata_store_id}
			<p class="muted small" dir="auto">
				{t('jobs_content.refinements.store.release_binding', {
					binding: base.strata_store_id
						? (baseName ?? base.strata_store_id)
						: t('jobs_content.refinements.store.not_bound'),
				})}
			</p>
		{/if}
		{#if storesLoaded && draft.strata_store_id && !currentName}
			<p class="muted small" dir="auto">
				{t('jobs_content.refinements.store.bound_not_leaf', { store: draft.strata_store_id })}
			</p>
		{/if}
	</div>
	{#if errors.length}
		<div class="callout err" role="alert">
			<strong>{t('jobs_content.refinements.fix_first')}</strong>
			<span>{errors.join(' ')}</span>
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
	.field {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.small {
		font-size: 12px;
	}
</style>
