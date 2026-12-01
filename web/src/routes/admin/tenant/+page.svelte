<script lang="ts">
	import { api, guard } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { LANGUAGE_ENDONYMS, LANGUAGES, languageCode } from '$lib/languages';
	import { Resource } from '$lib/load.svelte';
	import { setLocale, t } from '$lib/i18n/locale.svelte';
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
	const currentLabel = $derived(
		current ? LANGUAGE_ENDONYMS[languageCode(current)] : t('admin.tenant.english_unset'),
	);

	async function save() {
		if (busy || !canWrite) return;
		busy = true;
		const ok = await guard(
			() => api().saveTenantSettings({ language: selected || null }),
			() => t('admin.tenant.saved'),
			t('common.not_saved'),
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
		<h1>{t('admin.tenant.title')}</h1>
		<p>{t('admin.tenant.intro')}</p>
	</div>
</header>

<Freshness resource={settings} />
{#if settings.value.state === 'loading'}
	<p class="muted">{t('common.loading')}</p>
{:else if settings.value.state === 'unavailable'}
	<Unavailable reason={settings.value.reason} retry={settings.retry} />
{:else}
	<Card title={t('admin.tenant.language_card')}>
		<label class="field">
			<span class="label">{t('admin.tenant.language_label')}</span>
			<select
				class="input"
				aria-label={t('admin.tenant.language_label')}
				value={selected}
				disabled={!canWrite || busy}
				title={canWrite ? '' : t('admin.tenant.needs_admin')}
				onchange={(e) => (choice = e.currentTarget.value)}
			>
				<option value="">{t('admin.tenant.no_default')}</option>
				{#each LANGUAGES as code (code)}
					<option value={code}>{LANGUAGE_ENDONYMS[code]}</option>
				{/each}
			</select>
		</label>
		<p class="muted">{t('admin.tenant.applies')}</p>
		<p class="muted" data-testid="tenant-language-current">
			{t('admin.tenant.current', { language: currentLabel })}
		</p>
		<div class="actions">
			<button
				class="btn primary"
				type="button"
				disabled={!canWrite || busy}
				title={canWrite ? '' : t('admin.tenant.needs_admin')}
				onclick={save}
			>
				{busy ? t('admin.tenant.saving') : t('common.save')}
			</button>
		</div>
	</Card>
{/if}
