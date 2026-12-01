<script lang="ts">
	import { app } from '$lib/app.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import { jobPath } from '$lib/scope';
	import Card from './Card.svelte';
	import Status from './Status.svelte';
</script>

{#if app.jobs.length === 0}
	<div class="empty">{t('ui.job_list.empty')}</div>
{:else}
	<Card cls="flush">
		<div class="tbl-wrap">
			<table class="tbl stack-phone" data-testid="job-list">
				<thead>
					<tr>
						<th>{t('ui.job_list.job')}</th><th>{t('common.key')}</th><th>{t('ui.job_list.agents')}</th>
					</tr>
				</thead>
				<tbody>
					{#each app.jobs as j (j.key)}
						<tr>
							<td data-label={t('ui.job_list.job')}>
								<a href={jobPath(j.key)} dir="auto" aria-current={j.key === app.job ? 'true' : undefined}>
									{j.label}
								</a>
							</td>
							<td class="mono" data-label={t('common.key')}>{j.key}</td>
							<td data-label={t('ui.job_list.agents')}>
								<Status
									word={j.on_bus ? 'ok' : 'queued'}
									label={j.on_bus ? t('ui.job_list.serving') : t('ui.job_list.not_on_bus')}
								/>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
{/if}
