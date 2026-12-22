<script lang="ts">
	import { api, guard } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { languageNameOf, t } from '$lib/i18n/locale.svelte';
	import { DEFAULT_LANGUAGE, LANGUAGES } from '$lib/languages';
	import { Resource } from '$lib/load.svelte';
	import { fmtValue } from '$lib/refinements';
	import type { JobSettingsView } from '$lib/api/types';
	import Card from '$lib/ui/Card.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';
	import Loading from '$lib/ui/Loading.svelte';

	/** routes::settings::setting_key: the job settings a release and a tenant may set, in the backend's order. */
	const KEYS = [
		'preamble',
		'actor',
		'stance',
		'max_tokens',
		'starters',
		'demo_customer',
		'language',
	] as const;
	/** GET settings also carries the tenant default (`tenant.language`); a view without it still works. */
	type View = JobSettingsView & { tenant?: { language?: string | null } | null };
	const settings = new Resource<View>(
		() => api().jobSettings(),
		() => false,
	);
	settings.refresh();
	const canWrite = $derived(session.can('tenant_admin'));
	let drafts = $state<Record<string, string>>({});
	let busy = $state(false);

	async function run(action: () => Promise<unknown>, msg: string) {
		if (busy) return;
		busy = true;
		const ok = await guard(action, msg, t('jobs_content.refinements.settings.not_changed'));
		busy = false;
		if (ok) {
			drafts = {};
			await settings.refresh();
		}
	}
	const has = (o: Record<string, unknown>, k: string) => Object.prototype.hasOwnProperty.call(o, k);
	/** The API stores an override as `{value, base_hash}`; the table edits `value` (null = hidden). */
	const overrideValue = (
		override: Record<string, { value: string | null }>,
		k: string,
	): string | null | undefined => (has(override, k) ? (override[k]?.value ?? null) : undefined);
</script>

<Freshness resource={settings} />
{#if settings.value.state === 'loading'}
	<Loading />
{:else if settings.value.state === 'unavailable'}
	<Unavailable reason={settings.value.reason} retry={settings.retry} />
{:else if settings.value.state === 'ok'}
	{const v = $derived(settings.value.data)}
	{const tenantLanguage = $derived(v.tenant?.language ?? null)}
	<Card cls="flush">
		<div class="tbl-wrap">
			<table class="tbl stack-phone" data-testid="job-settings">
				<thead>
					<tr>
						<th>{t('jobs_content.refinements.settings.setting')}</th><th>
							{t('jobs_content.refinements.settings.base')}
						</th><th>{t('jobs_content.refinements.settings.yours')}</th><th>
							{t('jobs_content.refinements.settings.effective')}
						</th><th aria-label={t('common.actions')}></th>
					</tr>
				</thead>
				<tbody>
					{#each KEYS as k}
						<tr data-key={k}>
							<td class="mono" data-label={t('jobs_content.refinements.settings.setting')}>
								{k}{#if k === 'starters'}<span class="muted">
										{t('jobs_content.refinements.settings.hint.starters')}
									</span>{:else if k === 'max_tokens'}<span class="muted">
										{t('jobs_content.refinements.settings.hint.max_tokens')}
									</span>{:else if k === 'demo_customer'}<span class="muted">
										{t('jobs_content.refinements.settings.hint.demo_customer')}
									</span>{:else if k === 'language'}<span class="muted">
										{t('jobs_content.refinements.settings.hint.language')}
										{#if tenantLanguage}· <a href="/admin/tenant">
												{t('jobs_content.refinements.settings.tenant_default', {
													language: languageNameOf(tenantLanguage),
												})}
											</a>{/if}
									</span>{/if}
							</td>
							<td data-label={t('jobs_content.refinements.settings.base')} dir="auto">
								{fmtValue(v.base[k], t)}
							</td>
							<td data-label={t('jobs_content.refinements.settings.yours')}>
								{#if k === 'starters' || k === 'preamble'}
									<textarea
										class="input"
										rows={k === 'starters' ? 3 : 6}
										aria-label={t('jobs_content.refinements.settings.your', { setting: k })}
										disabled={!canWrite || busy}
										placeholder={has(v.override, k)
											? overrideValue(v.override, k) === null
												? t('jobs_content.refinements.settings.hidden')
												: ''
											: t('jobs_content.refinements.settings.uses_base')}
										value={drafts[k] ?? overrideValue(v.override, k) ?? ''}
										oninput={(e) => (drafts[k] = e.currentTarget.value)}></textarea>
								{:else if k === 'max_tokens'}
									<input
										class="input"
										type="number"
										min="1"
										step="1"
										aria-label={t('jobs_content.refinements.settings.your', { setting: k })}
										disabled={!canWrite || busy}
										placeholder={has(v.override, k)
											? overrideValue(v.override, k) === null
												? t('jobs_content.refinements.settings.hidden')
												: ''
											: t('jobs_content.refinements.settings.uses_base')}
										value={drafts[k] ?? overrideValue(v.override, k) ?? ''}
										oninput={(e) => (drafts[k] = e.currentTarget.value)}
									/>
								{:else if k === 'language'}
									<select
										class="input"
										aria-label={t('jobs_content.refinements.settings.your', { setting: k })}
										disabled={!canWrite || busy}
										value={drafts[k] ??
											(has(v.override, k)
												? (overrideValue(v.override, k) ?? DEFAULT_LANGUAGE)
												: (v.effective[k] ?? DEFAULT_LANGUAGE))}
										onchange={(e) => (drafts[k] = e.currentTarget.value)}
									>
										{#each LANGUAGES as code (code)}
											<option value={code}>{languageNameOf(code)}</option>
										{/each}
									</select>
								{:else}
									<input
										class="input"
										aria-label={t('jobs_content.refinements.settings.your', { setting: k })}
										disabled={!canWrite || busy}
										placeholder={has(v.override, k)
											? overrideValue(v.override, k) === null
												? t('jobs_content.refinements.settings.hidden')
												: ''
											: t('jobs_content.refinements.settings.uses_base')}
										value={drafts[k] ?? overrideValue(v.override, k) ?? ''}
										oninput={(e) => (drafts[k] = e.currentTarget.value)}
									/>
								{/if}
							</td>
							<td data-label={t('jobs_content.refinements.settings.effective')} dir="auto">
								{k === 'language'
									? v.effective[k]
										? languageNameOf(v.effective[k])
										: t('jobs_content.refinements.settings.english_default')
									: fmtValue(v.effective[k], t)}
							</td>
							<td class="r" data-label="">
								<button
									class="btn sm primary"
									type="button"
									disabled={!canWrite || busy || !(drafts[k] ?? '').trim()}
									title={canWrite ? '' : t('jobs_content.refinements.settings.needs_admin')}
									onclick={() =>
										run(
											() =>
												api().saveJobSettings({
													[k]: k === 'preamble' ? drafts[k]! : drafts[k]!.trim(),
												}),
											t('jobs_content.refinements.settings.saved', { setting: k }),
										)}
								>
									{t('common.save')}
								</button>
								<button
									class="btn sm"
									type="button"
									disabled={!canWrite ||
										busy ||
										v.base[k] == null ||
										(has(v.override, k) && overrideValue(v.override, k) === null)}
									title={!canWrite
										? t('jobs_content.refinements.settings.needs_admin')
										: v.base[k] == null
											? t('jobs_content.refinements.table.not_in_release')
											: has(v.override, k) && overrideValue(v.override, k) === null
												? t('jobs_content.refinements.settings.hidden')
												: t('jobs_content.refinements.settings.hide_base_title')}
									onclick={() =>
										run(
											() => api().saveJobSettings({ [k]: null }),
											t('jobs_content.refinements.settings.hid', { setting: k }),
										)}
								>
									{t('jobs_content.refinements.settings.hide')}
								</button>
								<button
									class="btn sm"
									type="button"
									disabled={!canWrite || busy || !has(v.override, k)}
									title={!canWrite
										? t('jobs_content.refinements.settings.needs_admin')
										: !has(v.override, k)
											? t('jobs_content.refinements.settings.uses_base')
											: ''}
									onclick={() =>
										run(
											() => api().revertJobSetting(k),
											t('jobs_content.refinements.settings.reverted', { setting: k }),
										)}
								>
									{t('jobs_content.refinements.settings.revert')}
								</button>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
{/if}
