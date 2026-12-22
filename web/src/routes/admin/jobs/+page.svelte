<script lang="ts">
	import JobList from '$lib/ui/JobList.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import PageHead from '$lib/ui/PageHead.svelte';

	const title = $derived(t('admin.jobs.title'));
	const sub = $derived(t('admin.jobs.intro'));
</script>

<PageHead {title} {sub} />
<JobList />
