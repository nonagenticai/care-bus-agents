<script lang="ts">
	import { api } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import type { ContextSpace, KnowledgeStoreItem, ReleaseConflict } from '$lib/api/types';
	import type { SideRow } from '$lib/refinements';
	import Callout from '$lib/ui/Callout.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import Tabs from '$lib/ui/Tabs.svelte';
	import ContextSpaceEditor from './ContextSpaceEditor.svelte';
	import KnowledgeStoreEditor from './KnowledgeStoreEditor.svelte';
	import OverlayTable from './OverlayTable.svelte';
	import SettingsTable from './SettingsTable.svelte';

	let tab = $state('connectors');
	let conflicts = $state<ReleaseConflict[]>([]);
	async function loadConflicts() {
		try {
			conflicts = (await api().releaseConflicts('open')).items;
		} catch {
			// The tables still render; conflicts show on the release page with its own error.
			conflicts = [];
		}
	}
	void loadConflicts();
	const canWrite = $derived(session.can('tenant_admin'));
	type Rows = { items: Record<string, unknown>[]; next: string | null };
	/** The list routes are typed per object; the side-by-side table reads them as plain records. */
	const page = (f: (l: 'base' | 'tenant') => Promise<unknown>) => (l: 'base' | 'tenant') =>
		f(l) as Promise<Rows>;

	// Context-space override: the row being edited, and a counter that remounts the table after a save.
	let editing = $state<SideRow | null>(null);
	let editorOpen = $state(false);
	let editorDirty = $state(false);
	let spacesVersion = $state(0);
	function editSpace(row: SideRow) {
		editing = row;
		editorDirty = false;
		editorOpen = true;
	}
	function spaceSaved() {
		editorOpen = false;
		spacesVersion++;
		void loadConflicts();
	}

	// Knowledge-store binding: the row being edited, and a counter that remounts the table after a save.
	let storeEditing = $state<SideRow | null>(null);
	let storeOpen = $state(false);
	let storeDirty = $state(false);
	let storeVersion = $state(0);
	function editStore(row: SideRow) {
		storeEditing = row;
		storeDirty = false;
		storeOpen = true;
	}
	function storeSaved() {
		storeOpen = false;
		storeVersion++;
		void loadConflicts();
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('jobs_content.refinements.title')}</h1>
		<p>{t('jobs_content.refinements.intro')}</p>
	</div>
</header>
{#if !canWrite}
	<Callout kind="info" title={t('jobs_content.refinements.read_only')}>
		{t('jobs_content.refinements.read_only_body')}
	</Callout>
{/if}
<Tabs
	items={[
		['connectors', t('jobs_content.refinements.tab.connectors')],
		['spaces', t('jobs_content.refinements.tab.spaces')],
		['entities', t('jobs_content.refinements.tab.entities')],
		['relations', t('jobs_content.refinements.tab.relations')],
		['stores', t('jobs_content.refinements.tab.stores')],
		['settings', t('jobs_content.refinements.tab.settings')],
	]}
	bind:active={tab}
>
	{#if tab === 'connectors'}
		<OverlayTable
			object="connector"
			load={page((l) => api().connectors(l))}
			summary={(i) => i.base_url}
			{conflicts}
			onchange={loadConflicts}
		/>
	{:else if tab === 'spaces'}
		{#key spacesVersion}
			<OverlayTable
				object="context_space"
				load={page((l) => api().contextSpaces(l))}
				summary={(i) => i.label}
				{conflicts}
				onchange={loadConflicts}
				edit={editSpace}
			/>
		{/key}
	{:else if tab === 'entities'}
		<OverlayTable
			object="ontology_entity"
			load={page((l) => api().entities({ layer: l }))}
			summary={(i) => i.label}
			{conflicts}
			onchange={loadConflicts}
		/>
	{:else if tab === 'relations'}
		<OverlayTable
			object="ontology_relation"
			load={page((l) => api().relations(l))}
			summary={(i) => i.cardinality}
			{conflicts}
			onchange={loadConflicts}
		/>
	{:else if tab === 'stores'}
		{#key storeVersion}
			<OverlayTable
				object="knowledge_store"
				load={page((l) => api().knowledgeStores(l))}
				summary={(i) => i.label}
				{conflicts}
				onchange={loadConflicts}
				edit={editStore}
			/>
		{/key}
	{:else}
		<SettingsTable />
	{/if}
</Tabs>

<Drawer
	bind:open={editorOpen}
	title={editing ? t('jobs_content.refinements.space_drawer', { key: editing.keyText }) : ''}
	wide
	dirty={editorDirty}
>
	{#if editing && editorOpen}
		{#key editing.keyText}
			<ContextSpaceEditor
				base={editing.base as ContextSpace | null}
				tenant={editing.tenant as ContextSpace | null}
				bind:dirty={editorDirty}
				onsaved={spaceSaved}
				oncancel={() => (editorOpen = false)}
			/>
		{/key}
	{/if}
</Drawer>

<Drawer
	bind:open={storeOpen}
	title={storeEditing ? t('jobs_content.refinements.store_drawer', { key: storeEditing.keyText }) : ''}
	wide
	dirty={storeDirty}
>
	{#if storeEditing && storeOpen}
		{#key storeEditing.keyText}
			<KnowledgeStoreEditor
				base={storeEditing.base as unknown as KnowledgeStoreItem | null}
				tenant={storeEditing.tenant as unknown as KnowledgeStoreItem | null}
				bind:dirty={storeDirty}
				onsaved={storeSaved}
				oncancel={() => (storeOpen = false)}
			/>
		{/key}
	{/if}
</Drawer>
