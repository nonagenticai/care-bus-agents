<script lang="ts">
	import { api } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { Resource } from '$lib/load.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import {
		SERVICE_DEFINITIONS,
		SERVICE_GROUPS,
		emptyServiceView,
		type ServiceKey,
		type ServiceListOut,
		type ServiceView,
	} from '$lib/api/services';
	import Card from '$lib/ui/Card.svelte';
	import Callout from '$lib/ui/Callout.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import ServiceRow from './ServiceRow.svelte';

	const services = new Resource<ServiceListOut>(
		() => api().services(),
		(d) => d.services.length === 0,
	);
	services.refresh();

	const data = $derived(
		services.value.state === 'ok' || services.value.state === 'empty' ? services.value.data : null,
	);
	const canWrite = $derived(session.can('tenant_admin'));
	const views = $derived(new Map((data?.services ?? []).map((s) => [s.service, s])));

	function viewOf(key: ServiceKey): ServiceView {
		return views.get(key) ?? emptyServiceView(SERVICE_DEFINITIONS[key]);
	}

	function changed(view: ServiceView) {
		const current = data;
		if (!current) return;
		const next = current.services.map((s) => (s.service === view.service ? view : s));
		services.value = { state: 'ok', data: { services: next } };
	}
</script>

<header class="page-head">
	<div>
		<h1>{t('admin.services.title')}</h1>
		<p>{t('admin.services.intro')}</p>
	</div>
	<div class="actions"><Freshness resource={services} /></div>
</header>

{#if !canWrite}
	<Callout kind="info" title={t('common.read_only')}>{t('admin.services.read_only_body')}</Callout>
{/if}

{#if services.value.state === 'loading'}
	<p class="muted">{t('admin.services.loading')}</p>
{:else if services.value.state === 'unavailable'}
	<Unavailable reason={services.value.reason} retry={services.retry} />
{:else if services.value.state === 'empty'}
	<div class="empty">{t('admin.services.empty')}</div>
{:else if data}
	{#each SERVICE_GROUPS as group (group.key)}
		<Card
			title={t(group.titleKey)}
			sub={group.key === 'strata' ? t('admin.services.strata.optional') : undefined}
			cls="flush"
		>
			<div class="tbl-wrap">
				<table class="tbl stack-phone" aria-label={t(group.titleKey)}>
					<thead>
						<tr>
							<th>{t('admin.services.col.service')}</th>
							<th>{t('admin.services.col.source')}</th>
							<th>{t('admin.services.col.provider')}</th>
							<th>{t('admin.services.col.format')}</th>
							<th>{t('admin.services.col.destination')}</th>
							<th>{t('admin.services.col.model')}</th>
							<th>{t('admin.services.col.settings')}</th>
							<th>{t('admin.services.col.token')}</th>
							<th>{t('admin.services.col.probe')}</th>
							<th>{t('admin.services.col.actions')}</th>
						</tr>
					</thead>
					<tbody>
						{#each group.services as key (key)}
							<ServiceRow
								service={viewOf(key)}
								def={SERVICE_DEFINITIONS[key]}
								{canWrite}
								onChanged={changed}
							/>
						{/each}
					</tbody>
				</table>
			</div>
		</Card>
	{/each}
{/if}
