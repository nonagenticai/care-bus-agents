import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Api } from '../../src/lib/api/client';
import type { KnowledgeStoreItem, StoreNode } from '../../src/lib/api/types';
import { app } from '../../src/lib/app.svelte';
import { session } from '../../src/lib/auth/session.svelte';
import KnowledgeStoreEditor from '../../src/routes/admin/jobs/[job]/refinements/KnowledgeStoreEditor.svelte';
import { meAs } from './me';

afterEach(() => {
	cleanup();
	app.api = null;
});

const node = (id: string, name: string, kind: StoreNode['kind'] = 'leaf'): StoreNode => ({
	id,
	parent_id: null,
	kind,
	name,
	description: '',
	token_count: 0,
	chunk_count: 0,
	children: [],
});
const ROUTER = node('router-1', 'Help centre', 'router');
const RETURNS = node('leaf-returns', 'Returns');
const SHIPPING = node('leaf-shipping', 'Shipping');
const store = (over: Partial<KnowledgeStoreItem> = {}): KnowledgeStoreItem => ({
	key: 'returns',
	label: 'Returns',
	parent: null,
	kind: 'leaf',
	areas: [],
	description: null,
	strata_store_id: null,
	origin: 'base',
	overridden: false,
	hidden: false,
	...over,
});

function setup(opts: { base?: Partial<KnowledgeStoreItem>; tenant?: Partial<KnowledgeStoreItem> } = {}) {
	const save = vi.fn(async () => store({ strata_store_id: RETURNS.id }));
	const onsaved = vi.fn();
	const oncancel = vi.fn();
	app.api = {
		stores: async () => ({ items: [ROUTER, SHIPPING, RETURNS], next: null }),
		saveKnowledgeStore: save,
	} as unknown as Api;
	render(KnowledgeStoreEditor, {
		base: store(opts.base),
		tenant: opts.tenant ? store(opts.tenant) : null,
		onsaved,
		oncancel,
	});
	return { save, onsaved, oncancel };
}

describe('knowledge-store binding editor', () => {
	it('lists_leaf_strata_stores_and_saves_the_binding', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		const { save, onsaved } = setup();
		expect(await screen.findByRole('option', { name: 'Returns' })).toBeTruthy();
		expect(screen.getByRole('option', { name: 'Shipping' })).toBeTruthy();
		// Only leaves are bindable: a router holds stores, not documents.
		expect(screen.queryByRole('option', { name: 'Help centre' })).toBeNull();
		const select = screen.getByLabelText('Strata store') as HTMLSelectElement;
		await fireEvent.change(select, { target: { value: RETURNS.id } });
		const btn = screen.getByRole('button', { name: 'Save my version' }) as HTMLButtonElement;
		expect(btn.disabled).toBe(false);
		await fireEvent.click(btn);
		await waitFor(() => expect(save).toHaveBeenCalledWith('returns', { strata_store_id: RETURNS.id }));
		await waitFor(() => expect(onsaved).toHaveBeenCalled());
	});

	it('clearing_the_binding_sends_null', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		const { save } = setup({ tenant: { strata_store_id: RETURNS.id } });
		expect(await screen.findByRole('option', { name: 'Returns' })).toBeTruthy();
		const select = screen.getByLabelText('Strata store') as HTMLSelectElement;
		expect(select.value).toBe(RETURNS.id);
		await fireEvent.change(select, { target: { value: '' } });
		await fireEvent.click(screen.getByRole('button', { name: 'Save my version' }));
		await waitFor(() => expect(save).toHaveBeenCalledWith('returns', { strata_store_id: null }));
	});

	it('save_is_disabled_until_something_changes', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin'));
		setup();
		await screen.findByRole('option', { name: 'Returns' });
		const btn = () => screen.getByRole('button', { name: 'Save my version' }) as HTMLButtonElement;
		expect(btn().disabled).toBe(true);
		const label = screen.getByLabelText('Label') as HTMLInputElement;
		await fireEvent.input(label, { target: { value: 'Returns NL' } });
		await waitFor(() => expect(btn().disabled).toBe(false));
		await fireEvent.input(label, { target: { value: 'Returns' } });
		await waitFor(() => expect(btn().disabled).toBe(true));
	});
});
