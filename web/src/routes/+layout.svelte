<script lang="ts">
	import '../app.css';
	import * as env from '$app/env/public';
	import { page } from '$app/state';
	import { missingConfig, readConfig } from '$lib/config';
	import { getToken, initAuth, logout } from '$lib/auth/keycloak';
	import { session } from '$lib/auth/session.svelte';
	import { createClient } from '$lib/api/client';
	import { app, bootstrapScope, selectJob } from '$lib/app.svelte';
	import { MATTERS_ENABLED, RESEARCH_ENABLED } from '$lib/features';
	import { goto } from '$app/navigation';
	import { jobPath, switchJobPath } from '$lib/scope';
	import Icon from '$lib/ui/Icon.svelte';
	import Drawer from '$lib/ui/Drawer.svelte';
	import Toast from '$lib/ui/Toast.svelte';
	import TenantPicker from '$lib/ui/TenantPicker.svelte';
	import { tenantName } from '$lib/tenants';
	import { dir, i18n, t } from '$lib/i18n/locale.svelte';

	let { children } = $props();
	const missing = missingConfig(env);
	let authError = $state('');
	let navOpen = $state(false);
	let collapsed = $state(false);
	// Deployment labels come from runtime PUBLIC_* settings; never hardcode a job or environment. An unset
	// environment is simply omitted — only a missing API/Keycloak setting is a configuration error.
	const environment = env.PUBLIC_CAREBUS_ENVIRONMENT;
	// The current job (the URL's on job pages, else the one last picked); its label, else the deployment's label.
	const job = $derived(
		app.jobs.find((j) => j.key === app.job)?.label || env.PUBLIC_CAREBUS_JOB_LABEL || app.job,
	);
	/** The job picker: on a job page the same page of the other job, elsewhere (console, chat, demo) just the job. */
	function chooseJob(key: string) {
		const target = switchJobPath(page.url.pathname, key);
		if (target) void goto(target);
		else selectJob(key);
	}
	/** Pages remount when the tenant or job they read changes. */
	const scopeKey = $derived(`${app.activeTenant ?? ''}|${app.job}`);
	let tenantOpen = $state(false);
	const tenantLabel = $derived(
		tenantName(app.tenants, app.activeTenant ?? session.me?.active_tenant ?? null),
	);
	const roleLabel = $derived(
		session.superAdmin
			? t('shell.role_super_admin')
			: session.can('tenant_admin')
				? t('shell.role_tenant_admin')
				: session.can('tenant_user')
					? t('shell.role_tenant_user')
					: t('shell.role_none'),
	);
	function navigationToggle() {
		if (narrow) navOpen = !navOpen;
		else collapsed = !collapsed;
	}

	/** Job pages carry the current job in their URL (plan 14); tenant pages do not. */
	const J = (sub = '') => jobPath(app.job, sub);
	const NAV: [string, [string, string, string][]][] = $derived([
		[
			t('nav.group.live'),
			[
				['/console', t('nav.console'), 'console'],
				['/chat', t('nav.chat'), 'chat'],
			],
		],
		[
			t('nav.group.overview'),
			[
				[J(), t('nav.dashboard'), 'dashboard'],
				[J('/analytics'), t('nav.analytics'), 'analytics'],
			],
		],
		[
			t('nav.group.runtime'),
			[
				[J('/agents'), t('nav.agents'), 'agents'],
				[J('/buses'), t('nav.buses'), 'buses'],
				[J('/cases'), t('nav.cases'), 'cases'],
				[J('/tasks'), t('nav.tasks'), 'jobs'],
				...(RESEARCH_ENABLED
					? ([[J('/research'), t('nav.research'), 'search']] as [string, string, string][])
					: []),
				...(MATTERS_ENABLED
					? ([[J('/matters'), t('nav.matters'), 'cases']] as [string, string, string][])
					: []),
			],
		],
		[
			t('nav.group.knowledge'),
			[
				[J('/ontology'), t('nav.ontology'), 'ontology'],
				[J('/procedures'), t('nav.procedures'), 'procedures'],
				[J('/knowledge'), t('nav.sources'), 'knowledge'],
				['/admin/knowledge/stores', t('nav.stores'), 'stores'],
				['/admin/knowledge/jobs', t('nav.ingest_jobs'), 'jobs'],
				['/admin/knowledge/eval', t('nav.rag_eval'), 'analytics'],
			],
		],
		[
			t('nav.group.integrations'),
			[
				[J('/tools'), t('nav.tools'), 'tools'],
				[J('/backends'), t('nav.backends'), 'backends'],
				[J('/gates'), t('nav.gates'), 'audit'],
				['/admin/services', t('nav.services'), 'models'],
			],
		],
		[
			t('nav.group.release'),
			[
				[J('/refinements'), t('nav.refinements'), 'procedures'],
				[J('/release'), t('nav.release'), 'audit'],
			],
		],
		[t('nav.group.demo'), [['/demo', t('nav.demo'), 'demo']]],
		[t('nav.group.governance'), [['/admin/audit', t('nav.audit'), 'audit']]],
		// Platform: Onboarding is super_admin only (routes::signups answers 403 to everyone else); Users was
		// reachable only by typing its URL and is the tenant_admin's own user list, so both roles see it.
		...(session.superAdmin || session.can('tenant_admin')
			? ([
					[
						t('nav.group.platform'),
						[
							...(session.superAdmin
								? ([['/admin/onboarding', t('nav.onboarding'), 'onboarding']] as [string, string, string][])
								: []),
							...(session.can('tenant_admin')
								? ([
										['/admin/users', t('nav.users'), 'agents'],
										['/admin/tenant', t('nav.tenant'), 'procedures'],
									] as [string, string, string][])
								: []),
						],
					],
				] as [string, [string, string, string][]][])
			: []),
	]);
	/** Exact match for section roots that have sub-pages listed beside them in the nav. */
	const EXACT = $derived([J(), J('/knowledge')]);
	const isOn = (href: string) => {
		const path: string = page.url.pathname;
		return EXACT.includes(href) ? path === href : path === href || path.startsWith(`${href}/`);
	};
	/** Document title from the nav label of the current page (longest matching href wins). */
	const pageLabel = $derived.by(() => {
		const path: string = page.url.pathname;
		let best: [string, string] | undefined;
		for (const [, items] of NAV)
			for (const [href, label] of items)
				if ((path === href || path.startsWith(`${href}/`)) && href.length > (best?.[0].length ?? -1))
					best = [href, label];
		return best?.[1];
	});

	/** Below this width the nav is an off-canvas drawer; keep in sync with app.css. */
	const PHONE = '(max-width: 860px)';
	let narrow = $state(false);
	let dark = $state(false);
	const THEME_KEY = 'carebus-theme';
	$effect(() => {
		const mq = matchMedia(PHONE);
		const onChange = () => {
			narrow = mq.matches;
			if (!narrow) navOpen = false;
		};
		onChange();
		mq.addEventListener('change', onChange);
		const scheme = matchMedia('(prefers-color-scheme: dark)');
		const syncDark = () =>
			(dark = document.documentElement.dataset.theme
				? document.documentElement.dataset.theme === 'dark'
				: scheme.matches);
		syncDark();
		scheme.addEventListener('change', syncDark);
		return () => {
			mq.removeEventListener('change', onChange);
			scheme.removeEventListener('change', syncDark);
		};
	});

	// The tenant's language sets the document language and writing direction (ar/he are RTL).
	$effect(() => {
		const root = document.documentElement;
		root.lang = i18n.lang;
		root.dir = dir();
	});

	if (!missing.length) {
		const cfg = readConfig(env);
		initAuth(cfg)
			.then(async (user) => {
				const client = createClient({
					baseUrl: cfg.apiUrl,
					token: getToken,
					job: () => app.job,
					activeTenant: () => app.activeTenant,
				});
				app.api = client;
				await bootstrapScope(client, user);
				app.ready = true;
			})
			.catch((e) => (authError = `Sign-in failed: ${(e as Error).message}`));
	}

	function toggleTheme() {
		const root = document.documentElement;
		const isDark = root.dataset.theme
			? root.dataset.theme === 'dark'
			: matchMedia('(prefers-color-scheme: dark)').matches;
		const next = isDark ? 'light' : 'dark';
		root.dataset.theme = next;
		dark = next === 'dark';
		try {
			localStorage.setItem(THEME_KEY, next);
		} catch {
			// Storage blocked (private mode, policy): the choice lasts for this page only.
		}
	}
</script>

<svelte:head>
	<title>{pageLabel ? t('shell.page_title', { page: pageLabel }) : t('shell.title')}</title>
</svelte:head>

{#snippet navigation()}
	<nav class="nav">
		{#each NAV as [group, items]}
			<div class="nav-group">
				<span>{group}</span>
				{#each items as [href, label, icon]}
					<a
						{href}
						class={{ on: isOn(href) }}
						aria-current={isOn(href) ? 'page' : undefined}
						onclick={() => (navOpen = false)}
					>
						<Icon name={icon} /><span>{label}</span>
					</a>
				{/each}
			</div>
		{/each}
	</nav>
{/snippet}

{#if missing.length}
	<main class="content">
		<div class="view">
			<div class="callout err">
				<strong>{t('shell.config_missing_title')}</strong>
				<span>{t('shell.config_missing_body', { missing: missing.join(', ') })}</span>
			</div>
		</div>
	</main>
{:else if authError}
	<main class="content">
		<div class="view">
			<div class="callout err"><strong>{t('shell.signin_failed')}</strong><span>{authError}</span></div>
		</div>
	</main>
{:else if !app.ready}
	<main class="content"><div class="view"><p class="muted">{t('shell.signing_in')}</p></div></main>
{:else if app.blocked === 'not_provisioned'}
	<main class="content">
		<div class="view">
			<div class="callout err" data-testid="not-provisioned">
				<strong>{t('shell.not_provisioned_title')}</strong>
				<span>
					{t('shell.not_provisioned_body', { actor: session.user?.name || session.me?.actor || '' })}
				</span>
			</div>
			<button class="btn" type="button" onclick={() => logout()}>{t('shell.sign_out')}</button>
		</div>
	</main>
{:else if app.blocked === 'tenant_suspended'}
	<main class="content">
		<div class="view">
			<div class="callout err">
				<strong>{t('shell.suspended_title')}</strong>
				<span>
					{t('shell.suspended_body', {
						tenant: session.me?.tenant?.name ?? t('shell.your_tenant'),
					})}
				</span>
			</div>
			<button class="btn" type="button" onclick={() => logout()}>{t('shell.sign_out')}</button>
		</div>
	</main>
{:else if app.blocked === 'pick_tenant'}
	<main class="content">
		<div class="view">
			<div class="callout info">
				<strong>{t('shell.pick_tenant_title')}</strong>
				<span>{t('shell.pick_tenant_body')}</span>
			</div>
			<TenantPicker />
			<button class="btn" type="button" onclick={() => logout()}>{t('shell.sign_out')}</button>
		</div>
	</main>
{:else}
	<div class={['shell', { 'nav-collapsed': collapsed && !narrow }]}>
		{#if !narrow}
			<aside class="side" id="main-navigation" aria-label={t('shell.main_navigation')}>
				<div class="brand">
					<span class="brand-mark" aria-hidden="true"><i></i><i></i><i></i></span>
					<div><b>Care Bus</b><span dir="auto">{job}</span></div>
				</div>
				{@render navigation()}
			</aside>
		{/if}
		<div class="main">
			<div class="topbar">
				<button
					class="icon-btn menu-btn"
					type="button"
					aria-label={narrow
						? t('shell.open_navigation')
						: collapsed
							? t('shell.show_navigation')
							: t('shell.hide_navigation')}
					aria-expanded={narrow ? navOpen : !collapsed}
					aria-controls={narrow ? 'mobile-navigation' : 'main-navigation'}
					onclick={navigationToggle}
				>
					<Icon name="menu" />
				</button>
				<span class="deployment" dir="auto">
					{#if environment}{environment} ·
					{/if}{job}
				</span>
				{#if app.jobs.length > 1}
					<select
						class="input job-pick"
						aria-label={t('shell.job')}
						value={app.job}
						onchange={(e) => chooseJob(e.currentTarget.value)}
					>
						{#each app.jobs as j (j.key)}<option value={j.key}>{j.label}</option>{/each}
					</select>
				{/if}
				<div class="who">
					<button
						class="icon-btn"
						type="button"
						aria-label={dark ? t('shell.theme_light') : t('shell.theme_dark')}
						onclick={toggleTheme}
					>
						<Icon name={dark ? 'sun' : 'moon'} />
					</button>
					{#if session.superAdmin}
						<button
							class="btn sm"
							type="button"
							dir="auto"
							title={t('shell.tenant_button_title')}
							onclick={() => (tenantOpen = true)}
						>
							{t('shell.tenant_button', { tenant: tenantLabel ?? '' })}
						</button>
					{/if}
					<span dir="auto">{session.user?.name} · {roleLabel}</span>
					<button class="btn sm" type="button" onclick={() => logout()}>{t('shell.sign_out')}</button>
				</div>
			</div>
			<main class="content">
				<div class="view">
					{#key scopeKey}{@render children()}{/key}
				</div>
			</main>
		</div>
	</div>
	{#if session.superAdmin}
		<Drawer bind:open={tenantOpen} title={t('shell.act_in_tenant')}>
			{#if tenantOpen}<TenantPicker onpicked={() => (tenantOpen = false)} />{/if}
		</Drawer>
	{/if}
	{#if narrow}
		<Drawer bind:open={navOpen} title={t('shell.navigation')}>
			<div id="mobile-navigation">{@render navigation()}</div>
		</Drawer>
	{/if}
{/if}
<Toast />

<style>
	.job-pick {
		width: auto;
		max-width: 24ch;
	}
</style>
