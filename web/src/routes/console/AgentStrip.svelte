<script lang="ts">
	import { agentName, type AgentCard } from '$lib/console/bus';
	import { t } from '$lib/i18n/locale.svelte';
	let {
		cards,
		selected,
		onselect,
	}: { cards: AgentCard[]; selected: string | null; onselect: (id: string) => void } = $props();
	const GROUPS = [
		{ kind: 'front', label: 'console.agents.front', cls: '' },
		{ kind: 'coordination', label: 'console.agents.coordination', cls: '' },
		{ kind: 'worker', label: 'console.agents.workers', cls: 'wk' },
		{ kind: 'bridge', label: 'console.agents.bridge', cls: '' },
	] as const;
	const STATUS = {
		working: 'console.agent.working',
		waiting: 'console.agent.waiting',
		holding: 'console.agent.holding',
		ready: 'console.agent.ready',
		backlog: 'console.agent.backlog',
		offline: 'console.agent.offline',
		unknown: 'console.agent.unknown',
	} as const satisfies Record<AgentCard['status'], string>;
</script>

<section class="panel agents" aria-label={t('console.agents.aria')}>
	{#each GROUPS as g (g.kind)}
		<div class="group {g.cls}">
			<span class="label">{t(g.label)}</span>
			<div class:workers={g.kind === 'worker'}>
				{#each cards.filter((c) => c.kind === g.kind) as a (a.id)}
					<button
						type="button"
						class="agent"
						class:small={g.kind === 'worker'}
						class:sel={selected === a.id}
						data-s={a.status}
						data-agent={a.id}
						title={a.line}
						onclick={() => onselect(a.id)}
					>
						<span class="dot"></span>
						<span class="aname" dir="auto">{agentName(a.id, a.name)}</span>
						<span class="pill">{t(STATUS[a.status])}</span>
						<span class="aline">{a.line}</span>
					</button>
				{/each}
			</div>
		</div>
	{/each}
</section>
