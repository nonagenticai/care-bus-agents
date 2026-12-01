<script lang="ts">
	import { api, guard } from '$lib/app.svelte';
	import { session } from '$lib/auth/session.svelte';
	import { t } from '$lib/i18n/locale.svelte';
	import { Resource } from '$lib/load.svelte';
	import { armedFaults, FAULT_TOOLS, faultToolLabel, TABLES } from './tables';
	import type { FaultInput, FaultState, ScenarioList } from '$lib/api/types';
	import Card from '$lib/ui/Card.svelte';
	import Callout from '$lib/ui/Callout.svelte';
	import Unavailable from '$lib/ui/Unavailable.svelte';

	const scenarios = new Resource<ScenarioList>(
		() => api().demoScenarios(),
		(l) => l.scenarios.length === 0,
	);
	const faults = new Resource<FaultState>(
		() => api().faults(),
		() => false,
	);
	scenarios.refresh();
	faults.refresh();

	const DEFAULT_SEED = 42; // P00 DEMO_SEED (F21)
	let seed = $state(DEFAULT_SEED);
	let confirmReset = $state(false);
	let confirmScenario = $state<string | null>(null);
	const admin = $derived(session.canWriteDemo);

	let faultTool = $state('delivery_track_shipment');
	let faultMode = $state<FaultInput['mode']>('timeout');
	let faultCount = $state(1);
</script>

<header class="page-head">
	<div>
		<h1>{t('console.demo.title')}</h1>
		<p>{t('console.demo.page_intro')}</p>
	</div>
</header>
<Callout kind="info" title={t('console.demo.banner_title')}>
	{t('console.demo.banner_body')}
</Callout>

<div class="grid g4">
	{#each TABLES as table (table.id)}
		<a class="card dm-tile" href="/demo/{table.id}">
			<b>{table.label}</b><span class="muted mono">{table.id}</span>
		</a>
	{/each}
</div>

<div class="grid g2">
	<Card title={t('console.demo.scenarios.title')} sub={t('console.demo.scenarios.sub')}>
		{#if scenarios.value.state === 'unavailable'}
			<Unavailable reason={scenarios.value.reason} retry={() => scenarios.refresh()} />
		{:else if scenarios.value.state === 'ok'}
			<ul class="list-plain">
				{#each scenarios.value.data.scenarios as s (s.name)}
					<li>
						<span>
							<span class="cell-title mono">{s.name}</span>
							<span class="cell-sub" dir="auto">{s.description}</span>
						</span>
						{#if confirmScenario !== s.name}
							<button
								class="btn sm"
								type="button"
								disabled={!admin}
								title={admin ? '' : t('console.needs_super_admin')}
								onclick={() => (confirmScenario = s.name)}
							>
								{t('console.demo.run')}
							</button>
						{:else}
							<span
								class="actions"
								role="group"
								aria-label={t('console.demo.confirm_aria', { name: s.name })}
							>
								<span>{t('console.demo.confirm_run')}</span>
								<button
									class="btn sm"
									type="button"
									onclick={() =>
										guard(
											() => api().runScenario(s.name),
											t('console.demo.scenario_done', { name: s.name }),
										).then((ok) => {
											if (ok) confirmScenario = null;
										})}
								>
									{t('console.demo.yes_run')}
								</button>
								<button class="btn sm" type="button" onclick={() => (confirmScenario = null)}>
									{t('common.cancel')}
								</button>
							</span>
						{/if}
					</li>
				{/each}
			</ul>
		{:else if scenarios.value.state === 'empty'}
			<div class="empty">{t('console.demo.no_scenarios')}</div>
		{:else}
			<p class="muted">{t('common.loading')}</p>
		{/if}
	</Card>

	<Card title={t('console.demo.fault.title')} sub={t('console.demo.fault.sub')}>
		<div class="form-grid">
			<label class="field">
				<span class="label">{t('console.demo.tool')}</span>
				<select
					class="input"
					bind:value={faultTool}
					disabled={!admin}
					title={admin ? '' : t('console.needs_super_admin')}
				>
					{#each FAULT_TOOLS as tool (tool)}<option value={tool}>{faultToolLabel(tool)}</option>{/each}
				</select>
			</label>
			<label class="field">
				<span class="label">{t('console.demo.mode')}</span>
				<select
					class="input"
					bind:value={faultMode}
					disabled={!admin}
					title={admin ? '' : t('console.needs_super_admin')}
				>
					<option value="none">{t('console.demo.mode_none')}</option>
					<option value="timeout">{t('console.demo.mode_timeout')}</option>
					<option value="error">{t('console.demo.mode_error')}</option>
				</select>
			</label>
			<label class="field">
				<span class="label">{t('console.demo.count')}</span>
				<input
					class="input"
					type="number"
					min="0"
					max="20"
					bind:value={faultCount}
					disabled={!admin}
					title={admin ? '' : t('console.needs_super_admin')}
				/>
			</label>
		</div>
		<div class="actions">
			<button
				class="btn"
				type="button"
				disabled={!admin}
				title={admin ? '' : t('console.needs_super_admin')}
				onclick={() =>
					guard(
						() => api().setFault({ tool: faultTool, mode: faultMode, count: faultCount }),
						faultMode === 'none'
							? t('console.demo.fault_cleared', { tool: faultToolLabel(faultTool) })
							: t('console.demo.fault_armed', {
									count: faultCount,
									tool: faultToolLabel(faultTool),
									mode: faultMode,
								}),
					).then((ok) => {
						if (!ok) return;
						faults.refresh();
					})}
			>
				{t('console.demo.apply')}
			</button>
		</div>
		{#if faults.value.state === 'ok'}
			<ul class="list-plain">
				{#each armedFaults(faults.value.data) as f (f.tool)}
					<li>
						<span>{faultToolLabel(f.tool)}</span><span>
							{t('console.demo.armed_left', {
								mode: f.mode,
								remaining: f.remaining,
							})}
						</span>
					</li>
				{:else}
					<li class="muted">{t('console.demo.no_faults')}</li>
				{/each}
			</ul>
		{:else if faults.value.state === 'unavailable'}
			<Unavailable reason={faults.value.reason} retry={() => faults.refresh()} />
		{/if}
	</Card>
</div>

<Card title={t('console.demo.reset.title')}>
	<div class="row">
		<label class="field">
			<span class="label">{t('console.demo.seed')}</span>
			<input
				class="input"
				type="number"
				bind:value={seed}
				disabled={!admin}
				title={admin ? '' : t('console.needs_super_admin')}
			/>
		</label>
		{#if !confirmReset}
			<button
				class="btn danger"
				type="button"
				disabled={!admin}
				title={admin ? '' : t('console.needs_super_admin')}
				onclick={() => (confirmReset = true)}
			>
				{t('console.demo.reset_button')}
			</button>
		{:else}
			<span>{t('console.demo.reset_confirm')}</span>
			<button
				class="btn danger"
				type="button"
				onclick={() =>
					guard(() => api().demoReset(seed), t('console.demo.reset_done', { seed })).then((ok) => {
						if (!ok) return;
						confirmReset = false;
						faults.refresh();
					})}
			>
				{t('console.demo.yes_reset')}
			</button>
			<button class="btn" type="button" onclick={() => (confirmReset = false)}>
				{t('common.cancel')}
			</button>
		{/if}
	</div>
</Card>

<style>
	.dm-tile {
		display: grid;
		gap: 4px;
		padding: 14px 16px;
		text-decoration: none;
		color: inherit;
	}
	.dm-tile:hover {
		border-color: var(--accent);
	}
</style>
