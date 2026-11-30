<script lang="ts">
	import { api, guard } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { DEFAULT_LANGUAGE, LANGUAGES, LANGUAGE_NAMES, languageName } from '$lib/languages';
	import { Resource } from '$lib/load.svelte';
	import { fmtValue } from '$lib/refinements';
	import type { JobSettingsView } from '$lib/api/types';
	import Card from '$lib/ui/Card.svelte';
	import Freshness from '$lib/ui/Freshness.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';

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
		const ok = await guard(action, msg, 'Not changed');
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
	<p class="muted">Loading…</p>
{:else if settings.value.state === 'unavailable'}
	<Unavailable reason={settings.value.reason} retry={settings.retry} />
{:else if settings.value.state === 'ok'}
	{@const v = settings.value.data}
	{@const tenantLanguage = v.tenant?.language ?? null}
	<Card cls="flush">
		<div class="tbl-wrap">
			<table class="tbl stack-phone" data-testid="job-settings">
				<thead>
					<tr>
						<th>Setting</th><th>Base (release)</th><th>Yours</th><th>Effective</th><th aria-label="Actions"
						></th>
					</tr>
				</thead>
				<tbody>
					{#each KEYS as k}
						<tr data-key={k}>
							<td class="mono" data-label="Setting">
								{k}{#if k === 'starters'}<span class="muted">
										one prompt per line; the live console shows them
									</span>{:else if k === 'max_tokens'}<span class="muted">
										the answer token budget
									</span>{:else if k === 'demo_customer'}<span class="muted">
										the customer id the console acts as; empty means a visitor
									</span>{:else if k === 'language'}<span class="muted">
										the language the assistant answers in; English when unset
										{#if tenantLanguage}· <a href="/admin/tenant">
												tenant default: {languageName(tenantLanguage)}
											</a>{/if}
									</span>{/if}
							</td>
							<td data-label="Base (release)">{fmtValue(v.base[k])}</td>
							<td data-label="Yours">
								{#if k === 'starters' || k === 'preamble'}
									<textarea
										class="input"
										rows={k === 'starters' ? 3 : 6}
										aria-label={`Your ${k}`}
										disabled={!canWrite || busy}
										placeholder={has(v.override, k)
											? overrideValue(v.override, k) === null
												? 'Hidden'
												: ''
											: 'Uses the base'}
										value={drafts[k] ?? overrideValue(v.override, k) ?? ''}
										oninput={(e) => (drafts[k] = e.currentTarget.value)}></textarea>
								{:else if k === 'max_tokens'}
									<input
										class="input"
										type="number"
										min="1"
										step="1"
										aria-label={`Your ${k}`}
										disabled={!canWrite || busy}
										placeholder={has(v.override, k)
											? overrideValue(v.override, k) === null
												? 'Hidden'
												: ''
											: 'Uses the base'}
										value={drafts[k] ?? overrideValue(v.override, k) ?? ''}
										oninput={(e) => (drafts[k] = e.currentTarget.value)}
									/>
								{:else if k === 'language'}
									<select
										class="input"
										aria-label={`Your ${k}`}
										disabled={!canWrite || busy}
										value={drafts[k] ??
											(has(v.override, k)
												? (overrideValue(v.override, k) ?? DEFAULT_LANGUAGE)
												: (v.effective[k] ?? DEFAULT_LANGUAGE))}
										onchange={(e) => (drafts[k] = e.currentTarget.value)}
									>
										{#each LANGUAGES as code (code)}
											<option value={code}>{LANGUAGE_NAMES[code]}</option>
										{/each}
									</select>
								{:else}
									<input
										class="input"
										aria-label={`Your ${k}`}
										disabled={!canWrite || busy}
										placeholder={has(v.override, k)
											? overrideValue(v.override, k) === null
												? 'Hidden'
												: ''
											: 'Uses the base'}
										value={drafts[k] ?? overrideValue(v.override, k) ?? ''}
										oninput={(e) => (drafts[k] = e.currentTarget.value)}
									/>
								{/if}
							</td>
							<td data-label="Effective">
								{k === 'language'
									? v.effective[k]
										? languageName(v.effective[k])
										: 'English (default)'
									: fmtValue(v.effective[k])}
							</td>
							<td class="r" data-label="">
								<button
									class="btn sm primary"
									type="button"
									disabled={!canWrite || busy || !(drafts[k] ?? '').trim()}
									title={canWrite ? '' : 'Needs the tenant_admin role'}
									onclick={() =>
										run(
											() =>
												api().saveJobSettings({
													[k]: k === 'preamble' ? drafts[k]! : drafts[k]!.trim(),
												}),
											`Saved ${k}.`,
										)}
								>
									Save
								</button>
								<button
									class="btn sm"
									type="button"
									disabled={!canWrite ||
										busy ||
										v.base[k] == null ||
										(has(v.override, k) && overrideValue(v.override, k) === null)}
									title={canWrite ? 'Hide the base value' : 'Needs the tenant_admin role'}
									onclick={() => run(() => api().saveJobSettings({ [k]: null }), `Hid ${k}.`)}
								>
									Hide
								</button>
								<button
									class="btn sm"
									type="button"
									disabled={!canWrite || busy || !has(v.override, k)}
									title={canWrite ? '' : 'Needs the tenant_admin role'}
									onclick={() => run(() => api().revertJobSetting(k), `Reverted ${k} to the base.`)}
								>
									Revert to base
								</button>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
{/if}
