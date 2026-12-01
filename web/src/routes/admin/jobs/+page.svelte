<script lang="ts">
	import JobList from '$lib/ui/JobList.svelte';
	import { t } from '$lib/i18n/locale.svelte';
</script>

<header class="page-head">
	<div>
		<h1>{t('admin.jobs.title')}</h1>
		<p>{t('admin.jobs.intro')}</p>
	</div>
</header>
<JobList />
