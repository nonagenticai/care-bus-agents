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

	it('the_preamble_is_a_textarea_and_a_save_keeps_its_line_breaks', async () => {
		const stored = '  You are the website host.\n\nRefund policy: 5 business days.\n';
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		const saveJobSettings = vi.fn(async () => view());
		app.api = {
			jobSettings: vi.fn(async () => ({
				base: {},
				override: { preamble: { value: stored } },
				effective: { preamble: stored },
			})),
			saveJobSettings,
			revertJobSetting: vi.fn(async () => {}),
		} as unknown as Api;
		render(SettingsTable);

		const field = (await screen.findByLabelText('Your preamble')) as HTMLTextAreaElement;
		expect(field.tagName).toBe('TEXTAREA');
		expect(field.value).toBe(stored);

		const edited = stored + 'One more line.';
		field.value = edited;
		await fireEvent.input(field);
		await fireEvent.click(within(rowOf('preamble')).getByRole('button', { name: 'Save' }));
		await flush();
		expect(saveJobSettings).toHaveBeenLastCalledWith({ preamble: edited });
	});

	it('a_preamble_ending_in_whitespace_is_saved_byte_exactly', async () => {
		const stored = 'Host instructions.\n';
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		const saveJobSettings = vi.fn(async () => view());
		app.api = {
			jobSettings: vi.fn(async () => ({
				base: {},
				override: { preamble: { value: stored } },
				effective: { preamble: stored },
			})),
			saveJobSettings,
			revertJobSetting: vi.fn(async () => {}),
		} as unknown as Api;
		render(SettingsTable);

		const field = (await screen.findByLabelText('Your preamble')) as HTMLTextAreaElement;
		expect(field.value).toBe(stored);
		const edited = `${stored}\n  keep this whitespace.\n`;
		field.value = edited;
		await fireEvent.input(field);
		await fireEvent.click(within(rowOf('preamble')).getByRole('button', { name: 'Save' }));
		await flush();
		expect(saveJobSettings).toHaveBeenLastCalledWith({ preamble: edited });
	});

	it('only_long_text_settings_use_a_textarea', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		app.api = {
			jobSettings: vi.fn(async () => view()),
			saveJobSettings: vi.fn(async () => view()),
			revertJobSetting: vi.fn(async () => {}),
		} as unknown as Api;
		render(SettingsTable);
		await screen.findByLabelText('Your preamble');

		for (const k of ['preamble', 'starters']) {
			expect(screen.getByLabelText(`Your ${k}`).tagName).toBe('TEXTAREA');
		}
		for (const k of ['actor', 'stance', 'demo_customer']) {
			const el = screen.getByLabelText(`Your ${k}`) as HTMLInputElement;
			expect(el.tagName).toBe('INPUT');
			expect(el.type).toBe('text');
		}
		const tokens = screen.getByLabelText('Your max_tokens') as HTMLInputElement;
		expect(tokens.tagName).toBe('INPUT');
		expect(tokens.type).toBe('number');
		expect(screen.getByLabelText('Your language').tagName).toBe('SELECT');
	});
});
