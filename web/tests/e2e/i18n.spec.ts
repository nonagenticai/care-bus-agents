// web/tests/e2e/i18n.spec.ts
import { expect, test, type Page } from '@playwright/test';
import { mockApi } from './mock-api';
import { LOCALES } from '../../src/lib/i18n/locales';

/** The catalog value of `key` in `lang`, with `{count}` filled. */
function counted(lang: 'pl' | 'ar', key: string, count: number): string {
	const forms = (LOCALES[lang] as unknown as Record<string, Record<string, string>>)[key]!;
	const category = new Intl.PluralRules(lang).select(count);
	return (forms[category] ?? forms.other!).replace('{count}', String(count));
}

/** The nav is in the sidebar on desktop; on phone it lives in the off-canvas drawer. */
async function openNav(page: Page) {
	if (test.info().project.name === 'phone') await page.locator('.menu-btn').click();
	await expect(page.locator('nav')).toBeVisible();
}

// The tenant's language drives the Admin/console shell. The page keeps its English default when
// the tenant has no language; the shell follows the tenant the request acts in.
test('a Polish tenant gets the Polish shell', async ({ page }) => {
	await mockApi(page, { tenantSettings: { language: 'pl' } });
	await page.goto('/console');
	await expect(page.locator('html')).toHaveAttribute('lang', 'pl');
	await expect(page.locator('html')).toHaveAttribute('dir', 'ltr');
	await openNav(page);
	await expect(page.locator('nav')).toContainText('Konsola');
	await expect(page.locator('nav')).toContainText('Wiedza');
});

test('an Arabic tenant gets a right-to-left shell', async ({ page }) => {
	await mockApi(page, { tenantSettings: { language: 'ar' } });
	await page.goto('/console');
	await expect(page.locator('html')).toHaveAttribute('lang', 'ar');
	await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
	await openNav(page);
	await expect(page.locator('nav')).toContainText('وحدة التحكم');
});

test('English stays the default when the tenant sets no language', async ({ page }) => {
	await mockApi(page);
	await page.goto('/console');
	await expect(page.locator('html')).toHaveAttribute('lang', 'en');
	await expect(page.locator('html')).toHaveAttribute('dir', 'ltr');
	await openNav(page);
	await expect(page.locator('nav')).toContainText('Console');
});

test('a super_admin tenant switch relabels the shell without a reload', async ({ page }) => {
	const A = 'aaaaaaaa-0000-4000-8000-000000000001';
	const B = 'aaaaaaaa-0000-4000-8000-000000000002';
	await mockApi(page, {
		me: (tenant) => ({
			sub: 'e2e-super',
			actor: 'e2e-super',
			super_admin: true,
			release_writer: false,
			tenant: null,
			active_tenant: tenant ?? A,
		}),
		tenants: [
			{ id: A, name: 'English tenant' },
			{ id: B, name: 'Polish tenant' },
		],
		jobs: [{ key: 'website_chat', label: 'Website chat' }],
		tenantSettings: (tenant) => ({ language: tenant === B ? 'pl' : 'en' }),
	});
	await page.goto('/console');
	await expect(page.locator('html')).toHaveAttribute('lang', 'en');
	// Pick the other tenant in the picker; switchTenant refetches the settings and relabels in place.
	await page.getByRole('button', { name: /^Tenant: / }).click();
	const picker = page.getByTestId('tenant-picker');
	await expect(picker).toBeVisible();
	await picker.getByRole('button', { name: /Polish tenant/ }).click();
	await expect(page.locator('html')).toHaveAttribute('lang', 'pl');
	await expect(page).toHaveTitle('Konsola · Care Bus');
	await openNav(page);
	await expect(page.locator('nav')).toContainText('Konsola');
	const stored = await page.evaluate(() => sessionStorage.getItem('carebus-active-tenant'));
	expect(stored).toBe(B);
});

test('language pickers name languages in the UI language', async ({ page }) => {
	await mockApi(page, { tenantSettings: { language: 'pl' } });

	// Admin → Tenant settings: the tenant-wide picker.
	await page.goto('/admin/tenant');
	const tenantSelect = page.locator('main select.input').first();
	await expect(tenantSelect).toBeVisible();
	await expect(tenantSelect.locator('option[value="en"]')).toHaveText('Angielski');
	await expect(tenantSelect.locator('option[value="pl"]')).toHaveText('Polski');

	// Admin → job settings: the per-job picker uses the same catalog. The settings tab is the last one.
	await page.goto('/admin/jobs/customer_care_agent/refinements');
	await page.getByRole('tab').last().click();
	const jobSelect = page.locator('select.input:has(option[value="pl"])');
	await expect(jobSelect).toBeVisible({ timeout: 30_000 });
	await expect(jobSelect.locator('option[value="en"]')).toHaveText('Angielski');
	await expect(jobSelect.locator('option[value="pl"]')).toHaveText('Polski');
});

// Each language naming itself. The unit test pins the full 8×8 table; this proves every catalog
// is reachable in the browser, that the document language and direction follow it, and that a
// non-English catalog is actually loaded (its "en" option is not the English word).
const ENDONYM = {
	ar: 'العربية',
	de: 'Deutsch',
	en: 'English',
	es: 'Español',
	fr: 'Français',
	he: 'עברית',
	nl: 'Nederlands',
	pl: 'Polski',
} as const;

for (const lang of Object.keys(ENDONYM) as (keyof typeof ENDONYM)[]) {
	test(`the tenant language picker renders in ${lang}`, async ({ page }) => {
		await mockApi(page, { tenantSettings: { language: lang } });
		await page.goto('/admin/tenant');
		await expect(page.locator('html')).toHaveAttribute('lang', lang);
		await expect(page.locator('html')).toHaveAttribute('dir', lang === 'ar' || lang === 'he' ? 'rtl' : 'ltr');
		const select = page.locator('main select.input').first();
		await expect(select).toBeVisible();
		for (const code of Object.keys(ENDONYM)) {
			await expect(select.locator(`option[value="${code}"]`)).not.toHaveText('');
		}
		await expect(select.locator(`option[value="${lang}"]`)).toHaveText(ENDONYM[lang]);
		if (lang !== 'en') await expect(select.locator('option[value="en"]')).not.toHaveText('English');
	});
}

test('plural forms follow the number in Polish and Arabic', async ({ page }) => {
	const agent = (id: string, consumers: number) => ({
		id,
		name: id,
		kind: 'worker',
		group: id,
		tool: null,
		consumers,
		pending: 0,
		lag: 0,
		streams: [],
		status: 'ok',
		model_routes: [],
	});

	// Polish: 1 = one, 2 = few, 5 = many, 22 = few, 25 = many.
	await mockApi(page, {
		tenantSettings: { language: 'pl' },
		override: {
			'/api/agents': {
				items: [agent('a1', 1), agent('a2', 2), agent('a5', 5), agent('a22', 22), agent('a25', 25)],
				next: null,
			},
		},
	});
	await page.goto('/admin/jobs/customer_care_agent/agents');
	for (const n of [1, 2, 5, 22, 25]) {
		await expect(page.getByText(counted('pl', 'jobs.agents.consumers', n)).first()).toBeVisible();
	}

	// Arabic: 0 = zero, 1 = one, 2 = two, 3 = few, 11 = many, 100 = other.
	await mockApi(page, {
		tenantSettings: { language: 'ar' },
		override: {
			'/api/agents': {
				items: [0, 1, 2, 3, 11, 100].map((n) => agent(`b${n}`, n)),
				next: null,
			},
		},
	});
	await page.goto('/admin/jobs/customer_care_agent/agents');
	for (const n of [0, 1, 2, 3, 11, 100]) {
		await expect(page.getByText(counted('ar', 'jobs.agents.consumers', n)).first()).toBeVisible();
	}
});
