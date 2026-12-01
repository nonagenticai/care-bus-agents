<script lang="ts">
	import { onMount } from 'svelte';
	import { app, loadTenants, switchTenant } from '$lib/app.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import { filterTenants } from '$lib/tenants';
	import Chip from './Chip.svelte';

	/** A super_admin chooses the tenant every page acts in (X-Active-Tenant-Id). Plan 14: replaces the uuid input. */
	let { onpicked }: { onpicked?: () => void } = $props();
	let q = $state('');
	let listError = $state<string | null>(null);
	let error = $state('');
	let switching = $state(false);
	let typed = $state('');
	const shown = $derived(filterTenants(app.tenants, q));
	let loaded = $state(false);
	onMount(() => {
		void loadTenants().then((e) => {
			listError = e;
			loaded = true;
		});
	});

	async function pick(id: string) {
		if (switching) return;
		switching = true;
		error = (await switchTenant(id)) ?? '';
		switching = false;
		if (!error) {
			typed = '';
			onpicked?.();
		}
	}
</script>

<div class="picker" data-testid="tenant-picker">
	<label class="field">
		<span class="label">{t('ui.tenant_picker.find')}</span><input
			class="input"
			type="search"
			placeholder={t('ui.tenant_picker.find_placeholder')}
			autocomplete="off"
			bind:value={q}
		/>
	</label>
	{#if listError}
		<p class="err" role="alert" dir="auto">
			{t('ui.tenant_picker.list_unavailable', { reason: listError })}
		</p>
	{:else if app.tenants.length === 0}
		<p class="muted">
			{loaded ? t('ui.tenant_picker.no_tenants') : t('ui.tenant_picker.loading')}
		</p>
	{:else}
		<ul class="list-plain tenants" aria-label={t('ui.tenant_picker.tenants')}>
			{#each shown as tenant (tenant.id)}
				<li>
					<button
						class="tenant"
						type="button"
						aria-current={tenant.id === app.activeTenant ? 'true' : undefined}
						disabled={switching}
						onclick={() => pick(tenant.id)}
					>
						<b dir="auto">{tenant.name}</b>
						{#if tenant.status === 'suspended'}<Chip
								text={t('ui.tenant_picker.suspended')}
								variant="warn"
							/>{/if}
						{#if tenant.id === app.activeTenant}<Chip
								text={t('ui.tenant_picker.current')}
								variant="accent"
							/>{/if}
						<span class="mono muted" dir="auto">{tenant.id}</span>
					</button>
				</li>
			{:else}
				<li class="muted" dir="auto">{t('ui.tenant_picker.no_match', { query: q })}</li>
			{/each}
		</ul>
	{/if}
	<form
		class="typed"
		onsubmit={(e) => {
			e.preventDefault();
			void pick(typed);
		}}
	>
		<label class="field">
			<span class="label">{t('ui.tenant_picker.enter_id')}</span><input
				class="input mono"
				placeholder={t('ui.tenant_picker.id_placeholder')}
				autocomplete="off"
				spellcheck="false"
				bind:value={typed}
			/>
		</label>
		<button class="btn sm" type="submit" disabled={switching || !typed.trim()}>
			{t('ui.tenant_picker.act')}
		</button>
	</form>
	{#if error}<p class="err" role="alert" dir="auto">{error}</p>{/if}
</div>

<style>
	.picker {
		display: grid;
		gap: 12px;
		max-width: 60ch;
	}
	.tenants {
		display: grid;
		gap: 4px;
		max-height: 50vh;
		overflow: auto;
	}
	.tenant {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		width: 100%;
		text-align: left;
		padding: 8px 10px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--panel);
		color: inherit;
		cursor: pointer;
	}
	.tenant[aria-current='true'] {
		border-color: var(--accent);
	}
	.typed {
		display: flex;
		align-items: flex-end;
		gap: 8px;
		flex-wrap: wrap;
	}
	.err {
		color: var(--err);
	}
</style>
