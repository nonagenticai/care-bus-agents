<script lang="ts">
	import JobList from '$lib/ui/JobList.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import PageHead from '$lib/ui/PageHead.svelte';
</script>

<PageHead title={t('admin.jobs.title')} sub={t('admin.jobs.intro')} />
<JobList />
