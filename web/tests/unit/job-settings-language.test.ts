// The job settings table's language row: English is the effective default, and the tenant's choice is written
// through the same overlay as every other job setting.
import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Api } from '../../src/lib/api/client';
import type { JobSettingsView } from '../../src/lib/api/types';
import { app } from '../../src/lib/app.svelte';
import { session } from '../../src/lib/auth/session.svelte';
import { meAs } from './me';
import SettingsTable from '../../src/routes/admin/jobs/[job]/refinements/SettingsTable.svelte';

const view = (): JobSettingsView => ({ base: {}, override: {}, effective: {} });

afterEach(() => {
	cleanup();
	app.api = null;
});

async function flush() {
	for (let i = 0; i < 5; i++) await Promise.resolve();
}

describe('job settings: the answer language', () => {
	it('defaults to English and saves the choice through PUT settings', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		const saveJobSettings = vi.fn(async () => view());
		app.api = {
			jobSettings: vi.fn(async () => view()),
			saveJobSettings,
			revertJobSetting: vi.fn(async () => {}),
		} as unknown as Api;
		render(SettingsTable);

		const select = (await screen.findByLabelText('Your language')) as HTMLSelectElement;
		expect(select.value).toBe('en');
		expect(screen.getByText('English (default)')).toBeTruthy();

		const row = select.closest('tr');
		expect(row).toBeTruthy();
		select.value = 'pl';
		await fireEvent.change(select);
		await fireEvent.click(within(row as HTMLElement).getByRole('button', { name: 'Save' }));
		await flush();
		expect(saveJobSettings).toHaveBeenCalledWith({ language: 'pl' });
	});

	it('is read-only without tenant_admin', async () => {
		session.set({ sub: 'u2', name: 'B' }, meAs('tenant_user'));
		app.api = { jobSettings: vi.fn(async () => view()) } as unknown as Api;
		render(SettingsTable);
		const select = (await screen.findByLabelText('Your language')) as HTMLSelectElement;
		expect(select.disabled).toBe(true);
	});

	it('shows the tenant default when the server reports one', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		app.api = {
			jobSettings: vi.fn(async () => ({ ...view(), tenant: { language: 'pl' } })),
		} as unknown as Api;
		render(SettingsTable);
		const link = await screen.findByRole('link', { name: 'tenant default: Polish' });
		expect(link.getAttribute('href')).toBe('/admin/tenant');
	});

	it('reads a stored override entry instead of rendering the raw object', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		app.api = {
			jobSettings: vi.fn(async () => ({
				base: {},
				override: { language: { value: 'pl', base_hash: null } },
				effective: { language: 'pl' },
			})),
		} as unknown as Api;
		render(SettingsTable);
		const select = (await screen.findByLabelText('Your language')) as HTMLSelectElement;
		// The stored override is `{value, base_hash}`; the select must read the value, not the object
		// (which used to fall back to the first option, Arabic).
		expect(select.value).toBe('pl');
	});
});
