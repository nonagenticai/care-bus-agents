<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';
	import TextButton from '$lib/ui/TextButton.svelte';

	let {
		saving,
		dirty,
		errors,
		oncancel,
	}: {
		saving: boolean;
		dirty: boolean;
		errors: string[];
		oncancel: () => void;
	} = $props();
</script>

{#if errors.length}
	<div class="callout err" role="alert">
		<strong>{t('jobs_content.refinements.fix_first')}</strong>
		<span>{errors.join(' ')}</span>
	</div>
{/if}
<div class="row">
	<button type="submit" class="btn primary" disabled={saving || !dirty || errors.length > 0}>
		{saving ? t('jobs_content.refinements.saving') : t('jobs_content.refinements.save_version')}
	</button>
	<TextButton label={t('common.cancel')} onclick={oncancel} />
</div>
