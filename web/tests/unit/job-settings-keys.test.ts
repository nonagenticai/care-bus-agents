// The admin Settings table lists every accepted job setting (carebus-api refine::JOB_SETTINGS) and writes
// max_tokens and demo_customer through the same PUT settings overlay as the rest.
import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Api } from '../../src/lib/api/client';
import type { JobSettingsView } from '../../src/lib/api/types';
import { app } from '../../src/lib/app.svelte';
import { session } from '../../src/lib/auth/session.svelte';
import { meAs } from './me';
import SettingsTable from '../../src/routes/admin/jobs/[job]/refinements/SettingsTable.svelte';

/** carebus-api `refine::JOB_SETTINGS`, in the backend's order. */
const KEYS = ['preamble', 'actor', 'stance', 'max_tokens', 'starters', 'demo_customer', 'language'];

const view = (): JobSettingsView => ({ base: {}, override: {}, effective: {} });

afterEach(() => {
	cleanup();
	app.api = null;
});

async function flush() {
	for (let i = 0; i < 8; i++) await Promise.resolve();
}

function rowOf(key: string): HTMLElement {
	const row = document.querySelector(`tr[data-key="${key}"]`);
	expect(row).toBeTruthy();
	return row as HTMLElement;
}

describe('job settings: every accepted key', () => {
	it('the_table_lists_every_accepted_setting', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		const saveJobSettings = vi.fn(async () => view());
		app.api = {
			jobSettings: vi.fn(async () => view()),
			saveJobSettings,
			revertJobSetting: vi.fn(async () => {}),
		} as unknown as Api;
		render(SettingsTable);

		await screen.findByLabelText('Your max_tokens');
		for (const k of KEYS) rowOf(k);

		const tokens = screen.getByLabelText('Your max_tokens') as HTMLInputElement;
		expect(tokens.type).toBe('number');
		tokens.value = '512';
		await fireEvent.input(tokens);
		await fireEvent.click(within(rowOf('max_tokens')).getByRole('button', { name: 'Save' }));
		await flush();
		expect(saveJobSettings).toHaveBeenLastCalledWith({ max_tokens: '512' });

		const customer = screen.getByLabelText('Your demo_customer') as HTMLInputElement;
		customer.value = 'C-10482';
		await fireEvent.input(customer);
		await fireEvent.click(within(rowOf('demo_customer')).getByRole('button', { name: 'Save' }));
		await flush();
		expect(saveJobSettings).toHaveBeenLastCalledWith({ demo_customer: 'C-10482' });
	});
});
