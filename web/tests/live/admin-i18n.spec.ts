/**
 * Live, login-gated check that the Admin/console UI follows the tenant language:
 * the demo tenant (fr-test e2e) is switched to pl, then ar (RTL), then back to
 * the English default. Host-run like admin-case.spec.ts: the super-admin
 * password never enters a pod that executes LLM-generated test code.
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

/** Act in the demo tenant through the shipped picker (the tenant button opens it). */
async function actInDemoTenant(page: Page) {
	const tenantButton = page.locator('.who button.btn.sm').first();
	await tenantButton.click();
	const id = page.getByPlaceholder(/tenant uuid/i);
	await id.fill(DEMO_TENANT);
	await page.getByRole('button', { name: /^Act in tenant$/i }).click();
	await expect(page.locator('.who button.btn.sm').first()).toContainText(/fr-test e2e/i, {
		timeout: 60_000,
	});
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
	await login(page);
	await actInDemoTenant(page);

	try {
		await setTenantLanguage(page, 'pl');
		await expect(page.locator('html')).toHaveAttribute('lang', 'pl');
		await expect(page.locator('nav')).toContainText('Konsola', { timeout: 60_000 });
		await page.goto(`/admin/jobs/${JOB}`);
		await expect(page.locator('main')).toContainText('Pulpit', { timeout: 60_000 });

		await setTenantLanguage(page, 'ar');
		await expect(page.locator('html')).toHaveAttribute('lang', 'ar');
		await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
		await expect(page.locator('nav')).toContainText('وحدة التحكم', { timeout: 60_000 });
		await page.setViewportSize({ width: 390, height: 844 });
		await page.goto(`/admin/jobs/${JOB}`);
		const overflow = await page.evaluate(
			() => document.documentElement.scrollWidth - document.documentElement.clientWidth,
		);
		expect(overflow, 'horizontal overflow at 390px in RTL').toBeLessThanOrEqual(1);
	} finally {
		// The tenant's default language is cleared (No default = English), whatever happened above.
		await page.setViewportSize({ width: 1440, height: 900 });
		await setTenantLanguage(page, '');
	}
	await expect(page.locator('html')).toHaveAttribute('lang', 'en');
	await expect(page.locator('nav')).toContainText('Console');
});
