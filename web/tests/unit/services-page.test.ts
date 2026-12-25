// The /admin/services page: four catalogue groups, contract source states, provider/format selects,
// destination URL, model, closed settings, write-only token state, Test probe states, Save and Clear.
import { readFileSync } from 'node:fs';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '../../src/lib/api/client';
import type { Api } from '../../src/lib/api/client';
import type { ServiceProbeOut, ServiceView } from '../../src/lib/api/services';
import { app } from '../../src/lib/app.svelte';
import { session } from '../../src/lib/auth/session.svelte';
import { meAs } from './me';
import ServicesPage from '../../src/routes/admin/services/+page.svelte';

const fixture = (): ServiceView[] =>
	JSON.parse(readFileSync('src/lib/api/fixtures/services/services.json', 'utf8')).services;

afterEach(() => {
	cleanup();
	app.api = null;
});

async function flush() {
	for (let i = 0; i < 8; i++) await Promise.resolve();
	await new Promise((r) => setTimeout(r, 0));
}

const cleared = (key: string, source: 'unconfigured' | 'standard_dependency'): ServiceView => ({
	service: key as ServiceView['service'],
	source,
	destination_url: null,
	provider: null,
	api_format: null,
	model: null,
	token_present: false,
	settings: {},
});

function fakeApi() {
	const items = fixture();
	const api = {
		services: vi.fn(async () => ({ services: items.map((s) => ({ ...s })) })),
		saveService: vi.fn(async (key: string, input: Record<string, unknown>) => {
			const i = items.findIndex((s) => s.service === key);
			const prev = items[i]!;
			const next: ServiceView = {
				...prev,
				source: 'tenant',
				destination_url:
					input.destination_url !== undefined ? String(input.destination_url) : prev.destination_url,
				provider: input.provider !== undefined ? String(input.provider) : prev.provider,
				api_format: input.api_format !== undefined ? String(input.api_format) : prev.api_format,
				model: input.model !== undefined ? String(input.model) : prev.model,
				token_present:
					input.clear_token === true
						? false
						: typeof input.token === 'string' && input.token !== ''
							? true
							: prev.token_present,
				settings: (input.settings as Record<string, unknown> | undefined) ?? prev.settings,
			};
			items[i] = next;
			return { ...next };
		}),
		deleteService: vi.fn(async (key: string) => {
			const i = items.findIndex((s) => s.service === key);
			const next = cleared(key, key.startsWith('strata_') ? 'standard_dependency' : 'unconfigured');
			items[i] = next;
			return { ...next };
		}),
		testService: vi.fn(async (key: string) => {
			const states: Record<string, ServiceProbeOut['state']> = {
				llm_small: 'unconfigured',
				llm_medium: 'reachable',
				decision_model: 'unauthorized',
				embedding: 'destination_not_allowed',
				reranker: 'unreachable',
				vlm: 'unexpected_status',
			};
			return {
				service: key,
				source: 'draft',
				destination_url: 'https://llm.example.eu/v1',
				state: states[key] ?? 'reachable',
				http_status: 200,
				status_class: '2xx',
				latency_ms: 42,
				detail: null,
			};
		}),
	};
	app.api = api as unknown as Api;
	return api;
}

beforeEach(() => session.set({ sub: 'u1', name: 'A' }, meAs('tenant_admin')));

describe('services page structure', () => {
	it('renders four groups in catalogue order with strata rows last', async () => {
		fakeApi();
		render(ServicesPage);
		await screen.findByRole('heading', { name: 'LLM tiers' });

		expect(screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)).toEqual([
			'LLM tiers',
			'Decision model',
			'Models',
			'Data plane',
		]);

		const expected: [string, string[]][] = [
			['LLM tiers', ['Small LLM', 'Medium LLM', 'Large LLM']],
			['Decision model', ['Decision model']],
			[
				'Models',
				[
					'Embeddings',
					'Reranker',
					'Vision model',
					'OCR',
					'Speech to text',
					'Text to speech',
					'Image generation',
					'Video generation',
					'SVG generation',
					'Jeveration',
					'Docling conversion',
					'Media discovery',
				],
			],
			['Data plane', ['Strata RAG', 'Strata ingest']],
		];
		for (const [group, labels] of expected) {
			const table = screen.getByRole('table', { name: group });
			const rows = within(table)
				.getAllByRole('row')
				.slice(1)
				.map((r) => within(r).getAllByRole('cell')[0]!.textContent ?? '');
			expect(
				rows.map((t) => t.replace(/\s*[a-z_]+\s*$/u, '').trim()),
				group,
			).toEqual(labels);
		}
	});

	it('shows the contract source states, fields and closed settings per service', async () => {
		fakeApi();
		render(ServicesPage);
		await screen.findByRole('heading', { name: 'LLM tiers' });

		const small = screen.getByRole('row', { name: /Small LLM/ });
		expect(small.textContent).toContain('unconfigured');

		const medium = screen.getByRole('row', { name: /Medium LLM/ });
		expect(medium.textContent).toContain('tenant');
		expect((within(medium).getByLabelText('Provider') as HTMLInputElement).value).toBe('acme');
		expect((within(medium).getByLabelText('Format') as HTMLSelectElement).value).toBe('openai_chat');
		expect((within(medium).getByLabelText('Destination URL') as HTMLInputElement).value).toBe(
			'https://llm.example.eu/v1',
		);
		expect((within(medium).getByLabelText('Model') as HTMLInputElement).value).toBe('model-name');
		const token = within(medium).getByLabelText('Token') as HTMLInputElement;
		expect(token.value).toBe('');
		expect(within(medium).getByText('Token stored')).toBeTruthy();

		const emb = screen.getByRole('row', { name: /Embeddings/ });
		expect(within(emb).queryByLabelText('Provider')).toBeNull();
		expect((within(emb).getByLabelText('Format') as HTMLSelectElement).value).toBe('openai_embeddings');
		expect((within(emb).getByLabelText('dimensions') as HTMLInputElement).value).toBe('1024');
		expect(within(emb).getByText('Token stored')).toBeTruthy();

		const tts = screen.getByRole('row', { name: /Text to speech/ });
		expect((within(tts).getByLabelText('voice') as HTMLInputElement).value).toBe('alloy');
		expect((within(tts).getByLabelText('language') as HTMLInputElement).value).toBe('en');

		const video = screen.getByRole('row', { name: /Video generation/ });
		const dialect = within(video).getByLabelText('Provider') as HTMLSelectElement;
		expect(dialect.tagName).toBe('SELECT');
		expect([...dialect.options].map((o) => o.value)).toEqual([
			'',
			'kling',
			'runway',
			'veo',
			'sora',
			'seedance',
		]);

		const svg = screen.getByRole('row', { name: /SVG generation/ });
		expect(within(svg).queryByLabelText('Model')).toBeNull();
		expect(within(svg).getByText('No token stored')).toBeTruthy();
	});

	it('strata rows are optional overrides: no model/provider, standard dependency source, optional copy', async () => {
		fakeApi();
		render(ServicesPage);
		await screen.findByRole('heading', { name: 'Data plane' });

		expect(
			screen.getByText(/Optional override\. When unset, the standard dependency is used\./),
		).toBeTruthy();
		const rag = screen.getByRole('row', { name: /Strata RAG/ });
		expect(rag.textContent).toContain('standard_dependency');
		expect(within(rag).getByLabelText('Destination URL')).toBeTruthy();
		expect(within(rag).getByLabelText('Token')).toBeTruthy();
		expect(within(rag).queryByLabelText('Model')).toBeNull();
		expect(within(rag).queryByLabelText('Provider')).toBeNull();
		expect((within(rag).getByRole('button', { name: 'Clear' }) as HTMLButtonElement).disabled).toBe(true);

		const ingest = screen.getByRole('row', { name: /Strata ingest/ });
		expect(ingest.textContent).toContain('tenant');
		expect((within(ingest).getByRole('button', { name: 'Clear' }) as HTMLButtonElement).disabled).toBe(false);
	});

	it('never shows platform-default/fallback copy for model services and never renders a token', async () => {
		const api = fakeApi();
		// Even if a buggy fixture carried a token field, the page must not render it.
		(api.services as unknown as { mockResolvedValueOnce: (v: unknown) => void }).mockResolvedValueOnce({
			services: fixture().map((s) => (s.service === 'llm_medium' ? { ...s, token: 'leak-me-not' } : s)),
		});
		const { container } = render(ServicesPage);
		await screen.findByRole('heading', { name: 'LLM tiers' });
		const text = container.textContent ?? '';
		expect(text).not.toMatch(/platform default/i);
		expect(text).not.toMatch(/fallback/i);
		expect(text).not.toContain('leak-me-not');
		// Secret inputs are blank and never carry a value from the API.
		for (const input of container.querySelectorAll('input[type="password"]'))
			expect((input as HTMLInputElement).value).toBe('');
	});
});

describe('services page actions', () => {
	it('Test shows every probe state from the contract', async () => {
		fakeApi();
		render(ServicesPage);
		await screen.findByRole('heading', { name: 'LLM tiers' });
		const cases: [RegExp, string][] = [
			[/Small LLM/, 'unconfigured'],
			[/Medium LLM/, 'reachable'],
			[/Decision model/, 'unauthorized'],
			[/Embeddings/, 'destination_not_allowed'],
			[/Reranker/, 'unreachable'],
			[/Vision model/, 'unexpected_status'],
		];
		for (const [rowName, state] of cases) {
			const row = screen.getByRole('row', { name: rowName });
			await fireEvent.click(within(row).getByRole('button', { name: 'Test' }));
			await flush();
			const status = within(row).getByRole('status', { name: /Probe result for/ });
			expect(status.textContent).toContain(state);
		}
	});

	it('Save sends the write body; a blank token preserves the stored one', async () => {
		const api = fakeApi();
		render(ServicesPage);
		await screen.findByRole('heading', { name: 'LLM tiers' });
		const row = screen.getByRole('row', { name: /Medium LLM/ });
		await fireEvent.click(within(row).getByRole('button', { name: 'Save' }));
		await flush();
		expect(api.saveService).toHaveBeenCalledTimes(1);
		const [key, body] = api.saveService.mock.calls[0]!;
		expect(key).toBe('llm_medium');
		expect(body).toEqual({
			destination_url: 'https://llm.example.eu/v1',
			provider: 'acme',
			api_format: 'openai_chat',
			model: 'model-name',
			settings: {},
		});
		expect(body).not.toHaveProperty('token');
		expect(body).not.toHaveProperty('clear_token');
	});

	it('a typed token is sent; Clear stored token sends clear_token: true without the token', async () => {
		const api = fakeApi();
		render(ServicesPage);
		await screen.findByRole('heading', { name: 'LLM tiers' });
		let row = screen.getByRole('row', { name: /Medium LLM/ });

		await fireEvent.input(within(row).getByLabelText('Token'), { target: { value: '  new-secret  ' } });
		await fireEvent.click(within(row).getByRole('button', { name: 'Save' }));
		await flush();
		expect(api.saveService.mock.calls[0]![1]).toMatchObject({ token: 'new-secret' });

		row = screen.getByRole('row', { name: /Medium LLM/ });
		const clearToken = within(row).getByRole('checkbox', { name: 'Clear stored token' });
		await fireEvent.click(clearToken);
		expect((within(row).getByLabelText('Token') as HTMLInputElement).disabled).toBe(true);
		await fireEvent.click(within(row).getByRole('button', { name: 'Save' }));
		await flush();
		const body = api.saveService.mock.calls[1]![1] as Record<string, unknown>;
		expect(body.clear_token).toBe(true);
		expect(body).not.toHaveProperty('token');
	});

	it('Clear deletes the registration and disables once unconfigured', async () => {
		const api = fakeApi();
		render(ServicesPage);
		await screen.findByRole('heading', { name: 'LLM tiers' });
		let row = screen.getByRole('row', { name: /Medium LLM/ });
		await fireEvent.click(within(row).getByRole('button', { name: 'Clear' }));
		await flush();
		expect(api.deleteService).toHaveBeenCalledWith('llm_medium');
		row = screen.getByRole('row', { name: /Medium LLM/ });
		expect(row.textContent).toContain('unconfigured');
		expect((within(row).getByRole('button', { name: 'Clear' }) as HTMLButtonElement).disabled).toBe(true);
	});

	it('validates required fields and the first-save token before sending', async () => {
		const api = fakeApi();
		render(ServicesPage);
		await screen.findByRole('heading', { name: 'LLM tiers' });
		const row = screen.getByRole('row', { name: /Small LLM/ });
		await fireEvent.click(within(row).getByRole('button', { name: 'Save' }));
		await flush();
		expect(api.saveService).not.toHaveBeenCalled();
		expect(within(row).getByRole('alert').textContent).toMatch(/Enter Destination URL\./);

		await fireEvent.input(within(row).getByLabelText('Destination URL'), {
			target: { value: 'https://llm.example.eu/v1' },
		});
		await fireEvent.input(within(row).getByLabelText('Provider'), { target: { value: 'acme' } });
		await fireEvent.input(within(row).getByLabelText('Model'), { target: { value: 'm' } });
		await fireEvent.click(within(row).getByRole('button', { name: 'Save' }));
		await flush();
		expect(api.saveService).not.toHaveBeenCalled();
		expect(within(row).getByRole('alert').textContent).toBe('Enter a token for the first save.');
	});

	it('shows the problem errors[] field issues on a refused save', async () => {
		const api = fakeApi();
		(api.saveService as unknown as { mockRejectedValueOnce: (v: unknown) => void }).mockRejectedValueOnce(
			new ApiError(422, 'invalid_field', 'unknown field bogus', {
				type: 'invalid_field',
				title: 'Unprocessable Entity',
				status: 422,
				detail: 'unknown field bogus',
				instance: '/api/services/llm_medium',
				request_id: 'req-1',
				errors: [{ field: 'bogus', code: 'invalid_field', detail: 'unknown field bogus' }],
			}),
		);
		render(ServicesPage);
		await screen.findByRole('heading', { name: 'LLM tiers' });
		const row = screen.getByRole('row', { name: /Medium LLM/ });
		await fireEvent.click(within(row).getByRole('button', { name: 'Save' }));
		await flush();
		expect(within(row).getByRole('alert').textContent).toContain('bogus: unknown field bogus');
	});

	it('a tenant_user sees read-only controls with the role hint', async () => {
		session.set({ sub: 'u2', name: 'B' }, meAs('tenant_user'));
		fakeApi();
		render(ServicesPage);
		await screen.findByRole('heading', { name: 'LLM tiers' });
		expect(screen.getByText('Changing services needs the tenant_admin role.')).toBeTruthy();
		const row = screen.getByRole('row', { name: /Medium LLM/ });
		const save = within(row).getByRole('button', { name: 'Save' }) as HTMLButtonElement;
		expect(save.disabled).toBe(true);
		expect(save.getAttribute('title')).toBe('Needs the tenant_admin role');
		expect((within(row).getByRole('button', { name: 'Test' }) as HTMLButtonElement).disabled).toBe(true);
		expect((within(row).getByLabelText('Destination URL') as HTMLInputElement).disabled).toBe(true);
		expect((within(row).getByLabelText('Token') as HTMLInputElement).disabled).toBe(true);
	});
});
