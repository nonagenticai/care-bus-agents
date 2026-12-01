<script lang="ts">
	import { api, guard } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { LANGUAGES, LANGUAGE_NAMES, languageName } from '$lib/languages';
	import { Resource } from '$lib/load.svelte';
	import { setLocale } from '$lib/i18n/locale.svelte';
	import type { TenantSettings } from '$lib/api/types';
	import Card from '$lib/ui/Card.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';

	/** routes::tenant_settings: the tenant-wide language default; null means English. */
	const settings = new Resource<TenantSettings>(() => api().tenantSettings());
	settings.refresh();
	const canWrite = $derived(session.can('tenant_admin'));
	const current = $derived(settings.value.state === 'ok' ? settings.value.data.language : null);
	/** The admin's pending pick ('' = no default); null = nothing picked yet, so the stored value shows. */
	let choice = $state<string | null>(null);
	let busy = $state(false);
	const selected = $derived(choice ?? current ?? '');

	async function save() {
		if (busy || !canWrite) return;
		busy = true;
		const ok = await guard(
			() => api().saveTenantSettings({ language: selected || null }),
			'Tenant language saved.',
			'Not saved',
		);
		busy = false;
		if (ok) {
			// The Admin UI follows the tenant language: switch immediately, then re-read the resource.
			setLocale(selected || null);
			choice = null;
			await settings.refresh();
		}
	}
</script>

<header class="page-head">
	<div>
		<h1>Tenant settings</h1>
		<p>
			The language care-bus answers customers in when a job does not set its own. A job's own language still
			wins.
		</p>
	</div>
</header>

<Freshness resource={settings} />
{#if settings.value.state === 'loading'}
	<p class="muted">Loading…</p>
{:else if settings.value.state === 'unavailable'}
	<Unavailable reason={settings.value.reason} retry={settings.retry} />
{:else}
	<Card title="Language">
		<label class="field">
			<span class="label">Tenant language</span>
			<select
				class="input"
				aria-label="Tenant language"
				value={selected}
				disabled={!canWrite || busy}
				title={canWrite ? '' : 'Needs the tenant_admin role'}
				onchange={(e) => (choice = e.currentTarget.value)}
			>
				<option value="">No default (English)</option>
				{#each LANGUAGES as code (code)}
					<option value={code}>{LANGUAGE_NAMES[code]}</option>
				{/each}
			</select>
		</label>
		<p class="muted">Applies to every job that does not set its own language. English when unset.</p>
		<p class="muted" data-testid="tenant-language-current">
			Current default: {current ? languageName(current) : 'English (no default set)'}
		</p>
		<div class="actions">
			<button
				class="btn primary"
				type="button"
				disabled={!canWrite || busy}
				title={canWrite ? '' : 'Needs the tenant_admin role'}
				onclick={save}
			>
				{busy ? 'Saving…' : 'Save'}
			</button>
		</div>
	</Card>
{/if}
