import { expect, test } from '@playwright/test';
import { mockApi } from './mock-api';

test('services page lists the four catalogue groups with contract sources and write-only tokens', async ({
	page,
}) => {
	await mockApi(page);
	await page.goto('/admin/services');
	await expect(page.getByRole('heading', { name: 'Services', exact: true })).toBeVisible();
	await expect(page.getByRole('heading', { level: 2 })).toHaveText([
		'LLM tiers',
		'Decision model',
		'Models',
		'Data plane',
	]);
	await expect(page.getByRole('row', { name: /Small LLM/ })).toContainText('unconfigured');
	await expect(page.getByRole('row', { name: /Medium LLM/ })).toContainText('tenant');
	await expect(page.getByRole('row', { name: /Strata RAG/ })).toContainText('standard_dependency');
	await expect(page.getByRole('row', { name: /Medium LLM/ })).toContainText('Token stored');
	const medium = page.getByRole('row', { name: /Medium LLM/ });
	await expect(medium.getByLabel('Token')).toHaveValue('');
	await expect(medium.getByLabel('Destination URL')).toHaveValue('https://llm.example.eu/v1');
	await expect(medium.getByLabel('Provider')).toHaveValue('acme');
	await expect(page.locator('body')).not.toContainText(/platform default/i);
	await expect(page.locator('body')).not.toContainText(/fallback/i);
});

test('saving a first row sends the token once; blank token preserves it; Clear deletes the row', async ({
	page,
}) => {
	const sent = await mockApi(page);
	await page.goto('/admin/services');
	const small = page.getByRole('row', { name: /Small LLM/ });
	await small.getByLabel('Provider').fill('acme');
	await small.getByLabel('Destination URL').fill('https://llm.example.eu/v1');
	await small.getByLabel('Model').fill('model-a');
	await small.getByLabel('Token').fill('secret-a');
	await small.getByRole('button', { name: 'Save' }).click();
	await expect(small).toContainText('tenant');
	await expect(small).toContainText('Token stored');
	const put = sent.find((s) => s.method === 'PUT' && s.path === '/api/services/llm_small');
	expect(JSON.parse(put!.body!)).toMatchObject({
		destination_url: 'https://llm.example.eu/v1',
		provider: 'acme',
		api_format: 'openai_chat',
		model: 'model-a',
		token: 'secret-a',
	});

	const medium = page.getByRole('row', { name: /Medium LLM/ });
	await medium.getByLabel('Model').fill('model-b');
	await medium.getByRole('button', { name: 'Save' }).click();
	const kept = sent.filter((s) => s.method === 'PUT' && s.path === '/api/services/llm_medium');
	expect(JSON.parse(kept.at(-1)!.body!)).not.toHaveProperty('token');
	expect(JSON.parse(kept.at(-1)!.body!).model).toBe('model-b');

	await medium.getByRole('button', { name: 'Clear' }).click();
	await expect(medium).toContainText('unconfigured');
	expect(sent.some((s) => s.method === 'DELETE' && s.path === '/api/services/llm_medium')).toBe(true);
});

test('Test shows the probe state from the contract, and strata rows are optional overrides', async ({
	page,
}) => {
	const sent = await mockApi(page);
	await page.goto('/admin/services');
	const small = page.getByRole('row', { name: /Small LLM/ });
	await small.getByRole('button', { name: 'Test' }).click();
	await expect(small.getByRole('status', { name: 'Probe result for Small LLM' })).toContainText(
		'unconfigured',
	);
	await small.getByLabel('Destination URL').fill('https://llm.example.eu/v1');
	await small.getByRole('button', { name: 'Test' }).click();
	await expect(small.getByRole('status', { name: 'Probe result for Small LLM' })).toContainText('reachable');

	const rag = page.getByRole('row', { name: /Strata RAG/ });
	await expect(rag.getByRole('button', { name: 'Clear' })).toBeDisabled();
	await rag.getByLabel('Destination URL').fill('https://rag.example.eu');
	await rag.getByRole('button', { name: 'Save' }).click();
	await expect(rag).toContainText('tenant');
	const put = sent.find((s) => s.method === 'PUT' && s.path === '/api/services/strata_rag');
	expect(JSON.parse(put!.body!)).toMatchObject({ destination_url: 'https://rag.example.eu' });
	expect(JSON.parse(put!.body!)).not.toHaveProperty('model');
	await rag.getByRole('button', { name: 'Clear' }).click();
	await expect(rag).toContainText('standard_dependency');
});

test('a tenant_user sees the services page read-only', async ({ page }) => {
	await mockApi(page, { role: 'tenant_user' });
	await page.goto('/admin/services');
	await expect(page.getByText('Changing services needs the tenant_admin role.')).toBeVisible();
	const medium = page.getByRole('row', { name: /Medium LLM/ });
	await expect(medium.getByRole('button', { name: 'Save' })).toBeDisabled();
	await expect(medium.getByRole('button', { name: 'Save' })).toHaveAttribute(
		'title',
		'Needs the tenant_admin role',
	);
	await expect(medium.getByLabel('Destination URL')).toBeDisabled();
	await expect(medium.getByLabel('Token')).toBeDisabled();
});
