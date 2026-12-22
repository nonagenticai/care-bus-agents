<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';
	import { jobPath } from '$lib/scope';

	let { job }: { job: string } = $props();
</script>

<a class="btn" href={jobPath(job, '/knowledge')}>{t('knowledge.sources.title')}</a>
