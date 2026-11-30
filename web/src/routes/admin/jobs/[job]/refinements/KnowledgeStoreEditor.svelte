<script lang="ts">
	import { untrack } from 'svelte';
	import { api, guard } from '$lib/app.svelte';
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
	const errors = $derived(storeFormErrors(draft));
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
			`Saved ${current.key}.`,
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
	<p class="muted">
		Your version replaces the release's for this tenant only. Revert on the table brings the release's back; a
		new release that changes this store is flagged as a conflict.
	</p>
	<div class="field">
		<label for="ks-label">Label</label>
		<input
			id="ks-label"
			class="input"
			bind:value={draft.label}
			autocomplete="off"
			maxlength={STORE_LABEL_MAX}
		/>
		{#if base && base.label !== current.label}
			<span class="muted small">Release label: {base.label}</span>
		{/if}
	</div>
	<div class="field">
		<label for="ks-store">Strata store</label>
		<select id="ks-store" class="input" bind:value={draft.strata_store_id}>
			<option value={null}>Not bound</option>
			{#each stores as s (s.id)}
				<option value={s.id}>{s.name}</option>
			{/each}
		</select>
		{#if storesFailed}
			<p class="muted small">
				The strata store list could not be loaded. The current binding is kept as it is unless you change it.
			</p>
		{:else if base && base.strata_store_id !== current.strata_store_id}
			<p class="muted small">
				Release binding: {base.strata_store_id ? (baseName ?? base.strata_store_id) : 'not bound'}
			</p>
		{/if}
		{#if storesLoaded && draft.strata_store_id && !currentName}
			<p class="muted small">Bound to {draft.strata_store_id}, which is not a leaf in the strata list.</p>
		{/if}
	</div>
	{#if errors.length}
		<div class="callout err" role="alert">
			<strong>Fix these first</strong>
			<span>{errors.join(' ')}</span>
		</div>
	{/if}
	<div class="row">
		<button type="submit" class="btn primary" disabled={saving || !dirty || errors.length > 0}>
			{saving ? 'Saving…' : 'Save my version'}
		</button>
		<button type="button" class="btn" onclick={oncancel}>Cancel</button>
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
