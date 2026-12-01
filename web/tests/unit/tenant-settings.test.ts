// The tenant settings page: one tenant-wide language default, English when unset; every job without its own
// language inherits it.
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Api } from '../../src/lib/api/client';
import type { TenantSettings } from '../../src/lib/api/types';
import { app } from '../../src/lib/app.svelte';
import { session } from '../../src/lib/auth/session.svelte';
import { setLocale, i18n } from '../../src/lib/i18n/locale.svelte';
import { meAs } from './me';
import TenantSettingsPage from '../../src/routes/admin/tenant/+page.svelte';

const stored = (language: string | null): TenantSettings => ({ language });

afterEach(() => {
	cleanup();
	app.api = null;
	// A save applies the tenant language to the UI; reset it so the next test renders English.
	setLocale('en');
});

async function flush() {
	for (let i = 0; i < 5; i++) await Promise.resolve();
}

describe('tenant settings: the default answer language', () => {
	it('offers no default and saves Polish as the tenant language', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		const saveTenantSettings = vi.fn(async (input: { language: string | null }) => stored(input.language));
		app.api = {
			tenantSettings: vi.fn(async () => stored(null)),
			saveTenantSettings,
		} as unknown as Api;
		render(TenantSettingsPage);

		const select = (await screen.findByLabelText('Tenant language')) as HTMLSelectElement;
		expect(select.value).toBe('');
		expect(screen.getByRole('option', { name: 'No default (English)' })).toBeTruthy();
		// Nothing stored reads as English, the effective default.
		expect(screen.getByTestId('tenant-language-current').textContent).toContain('English');

		select.value = 'pl';
		await fireEvent.change(select);
		await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
		await flush();
		expect(saveTenantSettings).toHaveBeenCalledWith({ language: 'pl' });
		// The save applies the stored language to the admin UI immediately.
		expect(i18n.lang).toBe('pl');
	});

	it('is read-only without tenant_admin', async () => {
		session.set({ sub: 'u2', name: 'B' }, meAs('tenant_user'));
		app.api = { tenantSettings: vi.fn(async () => stored(null)) } as unknown as Api;
		render(TenantSettingsPage);
		const select = (await screen.findByLabelText('Tenant language')) as HTMLSelectElement;
		expect(select.disabled).toBe(true);
	});
});
