/**
 * Live, login-gated check that the Admin/console UI follows the tenant language:
 * the demo tenant (fr-test e2e) is switched to pl, then ar (RTL), then back to
 * the English default. Host-run like admin-case.spec.ts: the super-admin
 * password never enters a pod that executes LLM-generated test code.
 *
 * The super admin has no tenant of their own, so the active tenant is seeded in
 * sessionStorage before bootstrap — the same mechanism admin-case.spec.ts uses.
 * Without it the app shows the tenant chooser and there is no admin shell to check.
 *
 * Skips (not fails) without CAREBUS_FRTEST_PASSWORD, so CI never needs it.
 */
import { test, expect, type Page } from '@playwright/test';

const DEMO_TENANT = '5ab04bdf-cfb6-4b85-a161-06089ef4dc05';
const JOB = 'customer_care_agent';
const PASSWORD = process.env.CAREBUS_FRTEST_PASSWORD ?? '';

test.skip(!PASSWORD, 'set CAREBUS_FRTEST_PASSWORD from the gitops fr-test SOPS secret');

async function login(page: Page) {
	await page.goto('/');
	const auth = page.getByLabel(/Username or email/i);
	await auth.waitFor({ state: 'visible', timeout: 90_000 }).catch(() => {});
	if (await auth.isVisible().catch(() => false)) {
		await auth.fill('fr-test');
		await page.getByLabel(/^Password$/i).fill(PASSWORD);
		await page.getByRole('button', { name: /^Sign in$/i }).click();
	}
	await expect(page.locator('a[href*="/admin/"]').first()).toBeVisible({ timeout: 90_000 });
}

/** The tenant settings page's one select + its primary Save (labels translate with the UI). */
async function setTenantLanguage(page: Page, value: string) {
	await page.goto('/admin/tenant');
	const select = page.locator('main select.input').first();
	await expect(select).toBeVisible({ timeout: 60_000 });
	await select.selectOption(value);
	await page.locator('main button.btn.primary').first().click();
	await expect(page.locator('main select.input').first()).toHaveValue(value, { timeout: 60_000 });
}

test('the demo tenant admin UI follows pl and ar and returns to English', async ({ page }) => {
	// The super admin has no tenant; seed the demo tenant so bootstrapScope does not stop at the chooser.
	await page.addInitScript((tenant) => {
		sessionStorage.setItem('carebus-active-tenant', tenant);
	}, DEMO_TENANT);

	await login(page);
	await expect(page.locator('.who button.btn.sm').first()).toContainText(/fr-test e2e/i, {
		timeout: 60_000,
	});

	try {
		await setTenantLanguage(page, 'pl');
		await expect(page.locator('html')).toHaveAttribute('lang', 'pl');
		await expect(page.locator('nav')).toContainText('Konsola', { timeout: 60_000 });
		await page.goto(`/admin/jobs/${JOB}`);
		await expect(page.locator('main')).toContainText('Pulpit', { timeout: 60_000 });

		// The picker names languages in the UI language once the tenant is Polish.
		await page.goto('/admin/tenant');
		await expect(page.locator('main select.input option[value="en"]')).toHaveText('Angielski', {
			timeout: 60_000,
		});

		// A counting surface renders the Polish form of the family (and no English "(s)" hack): the
		// agents page shows "{count} consumer" through tp.
		await page.goto(`/admin/jobs/${JOB}/agents`);
		await expect(page.getByText(/konsument/).first()).toBeVisible({ timeout: 60_000 });
		await expect(page.locator('main')).not.toContainText('(s)');

		await setTenantLanguage(page, 'ar');
		await expect(page.locator('html')).toHaveAttribute('lang', 'ar');
		await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
		await expect(page.locator('nav')).toContainText('وحدة التحكم', { timeout: 60_000 });
		await page.setViewportSize({ width: 390, height: 844 });
		await page.goto(`/admin/jobs/${JOB}`);
		// A keycloak-js token refresh can do a full IdP round-trip and land back on this URL while the
		// measurement runs, destroying the execution context mid-evaluate. Retry once the page settles;
		// a genuine overflow still fails after the attempts (the loop cannot hide it).
		const measure = () =>
			page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
		let overflow = Number.POSITIVE_INFINITY;
		for (let attempt = 0; attempt < 6 && overflow > 1; attempt++) {
			try {
				overflow = await measure();
			} catch {
				await page.waitForLoadState('load').catch(() => {});
			}
		}
		expect(overflow, 'horizontal overflow at 390px in RTL').toBeLessThanOrEqual(1);
	} finally {
		// The tenant's default language is cleared (No default = English), whatever happened above.
		await page.setViewportSize({ width: 1440, height: 900 });
		await setTenantLanguage(page, '');
	}
	await expect(page.locator('html')).toHaveAttribute('lang', 'en');
	await expect(page.locator('nav')).toContainText('Console');
});
