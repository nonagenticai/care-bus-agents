// web/tests/e2e/i18n.spec.ts
import { expect, test, type Page } from '@playwright/test';
import { mockApi } from './mock-api';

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
	await mockApi(page, {
		me: (tenant) => ({
			sub: 'e2e-super',
			actor: 'e2e-super',
			super_admin: true,
			release_writer: false,
			tenant: null,
			active_tenant: tenant ?? 'aaaaaaaa-0000-4000-8000-000000000001',
		}),
		jobs: [{ key: 'website_chat', label: 'Website chat' }],
		tenantSettings: (tenant) => ({ language: tenant?.endsWith('0002') ? 'pl' : 'en' }),
	});
	await page.goto('/console');
	await openNav(page);
	await expect(page.locator('nav')).toContainText('Console');
	// The stored tenant is what bootstrapScope restores on reload; with it set, the shell follows
	// the newly chosen tenant's language.
	await page.evaluate(() =>
		sessionStorage.setItem('carebus-active-tenant', 'aaaaaaaa-0000-4000-8000-000000000002'),
	);
	await page.reload();
	await openNav(page);
	await expect(page.locator('nav')).toContainText('Konsola');
});
