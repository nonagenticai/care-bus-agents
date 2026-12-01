<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { app } from '$lib/app.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import { jobPath, legacyAdminTarget } from '$lib/scope';

	// Pre-W3 admin URLs name no job: send them to the same page of the current job (plan 14). Rendered only once
	// the root layout has finished sign-in, so `app.job` is the tenant's job.
	const target = $derived(legacyAdminTarget(page.url.pathname, page.url.search, page.url.hash, app.job));
	$effect(() => {
		if (target) void goto(target, { replaceState: true });
	});
</script>

{#if !target}
	<header class="page-head">
		<div>
			<h1>{t('ui.not_found.title')}</h1>
			<p dir="auto">{t('ui.not_found.body', { path: page.url.pathname })}</p>
		</div>
	</header>
	<p><a href={jobPath(app.job)}>{t('ui.not_found.dashboard')}</a></p>
{/if}
