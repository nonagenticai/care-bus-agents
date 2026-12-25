// Tenant services contract v1: catalogue mirror, DTO types/fixtures, destination policy vectors,
// form validation and the /api/services client routes.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { describe, expect, it, vi } from 'vitest';
import {
	CATALOGUE_ORDER,
	PROBE_STATES,
	SERVICE_DEFINITIONS,
	SERVICE_GROUPS,
	SERVICE_KEYS,
	SERVICE_SHAPES,
	destinationUrlProblem,
	emptyServiceView,
	probeWord,
	serviceDraftFor,
	settingsValue,
	sourceWord,
	toServiceTestInput,
	toServiceWrite,
	validateServiceDraft,
	type ServiceProbeOut,
	type ServiceView,
	type ServiceWrite,
} from '../../src/lib/api/services';
import { createClient } from '../../src/lib/api/client';

const read = (name: string) => JSON.parse(readFileSync(`src/lib/api/fixtures/services/${name}.json`, 'utf8'));
const keys = (o: unknown) => Object.keys(o as object).sort();
const mapKeys = (m: object) => Object.keys(m).sort();
const contract = () =>
	JSON.parse(readFileSync('../docs/contracts/tenant-services/v1/catalogue.json', 'utf8'));
const policy = () =>
	JSON.parse(readFileSync('../docs/contracts/tenant-services/v1/destination-policy.json', 'utf8'));
const sha256 = (path: string) => createHash('sha256').update(readFileSync(path)).digest('hex');

describe('contract v2 files are pinned', () => {
	it('catalogue.json, destination-policy.json and contract.md match the v2 SHA-256 pins', () => {
		expect(sha256('../docs/contracts/tenant-services/v1/catalogue.json')).toBe(
			'2693128a1813a4e67dbeae6c94f044424b2e96984b03ccca041296c9415db909',
		);
		expect(sha256('../docs/contracts/tenant-services/v1/destination-policy.json')).toBe(
			'dbc6f095fb67fb3c70e08a050d7e4c97c9e8642db2d876ebc7ccc4ffcaa14f0f',
		);
		expect(sha256('../docs/contracts/tenant-services/v1/contract.md')).toBe(
			'1bdab2519c8321ebea5f265fb0dab355e2ff661851607fcf30849b5ef072c9a6',
		);
	});
});

const viewOf = (key: string, over: Partial<ServiceView> = {}): ServiceView => {
	const fixture = read('services').services.find((s: ServiceView) => s.service === key);
	const def = SERVICE_DEFINITIONS[key as keyof typeof SERVICE_DEFINITIONS];
	return { ...emptyServiceView(def), ...fixture, ...over };
};

describe('services catalogue matches contract catalogue.json', () => {
	const cat = contract();
	const byKey = (key: string) =>
		cat.services.find((s: { key: string }) => s.key === key) as Record<string, unknown>;

	it('has every canonical key in catalogue order and four groups in order', () => {
		expect(SERVICE_KEYS).toEqual(cat.services.map((s: { key: string }) => s.key));
		expect(CATALOGUE_ORDER).toEqual([...SERVICE_KEYS]);
		expect(SERVICE_GROUPS.map((g) => g.key)).toEqual(['llm', 'decision', 'models', 'strata']);
		expect(SERVICE_GROUPS.flatMap((g) => g.services)).toEqual([...SERVICE_KEYS]);
	});

	it('mirrors label, provider, formats, required/optional fields, closed values and settings', () => {
		for (const key of SERVICE_KEYS) {
			const def = SERVICE_DEFINITIONS[key];
			const c = byKey(key);
			expect(def.key, key).toBe(c.key);
			expect(def.label, key).toBe(c.label);
			expect(def.providerLabel, key).toBe(c.provider_label);
			expect(def.formats, key).toEqual(c.formats);
			expect(def.requiredFields, key).toEqual(c.required_fields);
			expect(def.optionalFields, key).toEqual(c.optional_fields);
			expect(def.requiredAnyOf, key).toEqual(c.required_any_of);
			expect(def.closedFieldValues, key).toEqual(c.closed_field_values);
			expect(def.defaultModel, key).toBe(c.default_model);
			expect(def.defaultModelFormat, key).toBe(c.default_model_format);
			expect(def.strataStandardDependency, key).toBe(c.strata_standard_dependency);

			const schema = (c.settings_schema as { properties: Record<string, object> }).properties;
			expect(Object.keys(def.settings).sort(), key).toEqual(Object.keys(schema).sort());
			for (const [prop, raw] of Object.entries(schema)) {
				const s = raw as Record<string, number | string>;
				const mine = def.settings[prop]!;
				expect(mine.type, `${key}.${prop}`).toBe(s.type);
				if (s.minimum !== undefined) expect(mine.minimum, `${key}.${prop}`).toBe(s.minimum);
				if (s.maximum !== undefined) expect(mine.maximum, `${key}.${prop}`).toBe(s.maximum);
				if (s.minLength !== undefined) expect(mine.minLength, `${key}.${prop}`).toBe(s.minLength);
				if (s.maxLength !== undefined) expect(mine.maxLength, `${key}.${prop}`).toBe(s.maxLength);
			}
		}
	});

	it('places services in the four UI groups with strata rows last', () => {
		const groupOf = (key: string) =>
			key.startsWith('strata_')
				? 'strata'
				: key.startsWith('llm_')
					? 'llm'
					: key === 'decision_model'
						? 'decision'
						: 'models';
		const actual: string[] = [];
		for (const group of SERVICE_GROUPS)
			for (const key of group.services) {
				expect(SERVICE_DEFINITIONS[key].group, key).toBe(group.key);
				expect(group.key, key).toBe(groupOf(key));
				actual.push(key);
			}
		expect(actual).toEqual([...SERVICE_KEYS]);
		expect(['strata_rag', 'strata_ingest']).toEqual([...SERVICE_GROUPS.at(-1)!.services]);
	});
});

describe('services fixtures match services.ts', () => {
	it('lists all 18 services in catalogue order with exact ServiceView keys and no token', () => {
		const body = read('services');
		expect(keys(body)).toEqual(mapKeys(SERVICE_SHAPES.LIST));
		expect(body.services.map((s: ServiceView) => s.service)).toEqual([...SERVICE_KEYS]);
		for (const s of body.services as ServiceView[]) {
			expect(keys(s), s.service).toEqual(mapKeys(SERVICE_SHAPES.VIEW));
			expect(['tenant', 'standard_dependency', 'unconfigured']).toContain(s.source);
			for (const prop of Object.keys(s.settings))
				expect(Object.keys(SERVICE_DEFINITIONS[s.service].settings), `${s.service}.${prop}`).toContain(prop);
		}
		expect(JSON.stringify(body)).not.toMatch(/"token"\s*:/u);
		expect(body.services.some((s: ServiceView) => s.source === 'tenant')).toBe(true);
		expect(body.services.some((s: ServiceView) => s.source === 'unconfigured')).toBe(true);
		expect(body.services.some((s: ServiceView) => s.source === 'standard_dependency')).toBe(true);
	});

	it('single view, probe and error fixtures match their shapes and values', () => {
		const view = read('service');
		expect(keys(view)).toEqual(mapKeys(SERVICE_SHAPES.VIEW));
		expect(JSON.stringify(view)).not.toMatch(/"token"\s*:/u);

		const probe: ServiceProbeOut = read('service_probe');
		expect(keys(probe)).toEqual(mapKeys(SERVICE_SHAPES.PROBE));
		expect(PROBE_STATES).toContain(probe.state);
		expect(probe.state).toBe('reachable');
		expect(probe.http_status).toBe(200);
		expect(probe.status_class).toBe('2xx');

		const err = read('service_error');
		expect(keys(err)).toEqual(mapKeys(SERVICE_SHAPES.PROBLEM));
		expect(err.title).toBeTruthy();
		expect(err.status).toBe(422);
		expect(err.type).toBe('destination_not_allowed');
		expect(err.detail).toBeTruthy();
		expect(err.instance).toBe('/api/services/llm_medium');
		expect(typeof err.request_id).toBe('string');
		expect(keys(err.errors[0])).toEqual(mapKeys(SERVICE_SHAPES.ERROR_FIELD));
		expect(err.errors[0].code).toBe('destination_not_allowed');
		expect(err.errors[0].field).toBe('destination_url');
	});

	it('includes media_discovery in catalogue order and the Models group', () => {
		expect(SERVICE_KEYS).toContain('media_discovery');
		expect(SERVICE_KEYS.indexOf('media_discovery')).toBe(SERVICE_KEYS.indexOf('docling') + 1);
		expect(SERVICE_GROUPS.find((g) => g.key === 'models')!.services).toContain('media_discovery');
		expect(SERVICE_DEFINITIONS.media_discovery.label).toBe('Media discovery');
		expect(SERVICE_DEFINITIONS.media_discovery.formats).toEqual(['native']);
		expect(SERVICE_DEFINITIONS.media_discovery.requiredFields).toEqual(['destination_url', 'token']);
		const body = read('services');
		const row = body.services.find((s: ServiceView) => s.service === 'media_discovery');
		expect(row).toBeTruthy();
		expect(SERVICE_KEYS).toContain(row.service);
	});
});

describe('destination policy vectors', () => {
	const tr = (k: string) => k;
	it('allows https public/private/tailscale/internal/ULA and refuses the policy refusals', () => {
		for (const vector of policy().vectors as {
			id: string;
			url: string;
			expected: 'allow' | 'refuse';
			reason_code: string;
		}[]) {
			// DNS rebinding and redirects need the server's resolved connection; the browser checks literals.
			if (vector.reason_code === 'dns_rebinding' || vector.reason_code === 'redirect_not_allowed') continue;
			const problem = destinationUrlProblem(vector.url, tr as never);
			expect(problem === '', vector.id).toBe(vector.expected === 'allow');
		}
	});

	it('rejects empty, spaces, non-URLs, credentials and fragments; allows a query', () => {
		expect(destinationUrlProblem('', tr as never)).toBeTruthy();
		expect(destinationUrlProblem('https://api.example.com/a b', tr as never)).toBeTruthy();
		expect(destinationUrlProblem('not-a-url', tr as never)).toBeTruthy();
		expect(destinationUrlProblem('http://api.example.com/v1', tr as never)).toBeTruthy();
		expect(destinationUrlProblem('https://u:p@api.example.com/v1', tr as never)).toBeTruthy();
		expect(destinationUrlProblem('https://api.example.com/v1#frag', tr as never)).toBeTruthy();
		expect(destinationUrlProblem('https://api.example.com/v1?x=1', tr as never)).toBe('');
	});

	it('mirrors the contract reserved ranges and refuses bare host internal', () => {
		for (const url of [
			'https://192.0.2.10/v1',
			'https://198.18.0.1/v1',
			'https://240.0.0.1/v1',
			'https://255.255.255.255/v1',
			'https://[2001:db8::1]/v1',
			'https://[::127.0.0.1]/v1',
			'https://[100::1]/v1',
			'https://[fec0::1]/v1',
			'https://internal/v1',
			'https://internal./v1',
		])
			expect(destinationUrlProblem(url, tr as never), url).toBeTruthy();
		for (const url of [
			'https://10.0.0.5/v1',
			'https://172.16.5.4/v1',
			'https://192.168.1.10/v1',
			'https://93.184.216.34/v1',
			'https://[fd12:3456::10]/v1',
			'https://model.internal/v1',
			'https://api.nonagentic.ai/v1',
			'https://api.example.com/v1?api-version=2024-02-01',
		])
			expect(destinationUrlProblem(url, tr as never), url).toBe('');
	});
});

describe('service drafts, validation and request bodies', () => {
	it('starts with the catalogue format/default model and never fills the token', () => {
		const llm = serviceDraftFor(SERVICE_DEFINITIONS.llm_small, viewOf('llm_small'));
		expect(llm.api_format).toBe('openai_chat');
		expect(llm.model).toBe('');
		expect(llm.token).toBe('');

		const decision = serviceDraftFor(
			SERVICE_DEFINITIONS.decision_model,
			viewOf('llm_small', { service: 'decision_model' }),
		);
		expect(decision.api_format).toBe('systemone_jev');
		expect(decision.model).toBe('jev-latest');

		const stored = serviceDraftFor(SERVICE_DEFINITIONS.llm_medium, viewOf('llm_medium'));
		expect(stored.destination_url).toBe('https://llm.example.eu/v1');
		expect(stored.provider).toBe('acme');
		expect(stored.model).toBe('model-name');
		expect(stored.token).toBe('');
		expect(stored.clearToken).toBe(false);
	});

	it('blank token is omitted (preserves), typed token is sent, clear_token deletes it', () => {
		const def = SERVICE_DEFINITIONS.llm_medium;
		const base = serviceDraftFor(def, viewOf('llm_medium'));
		expect(toServiceWrite(def, base)).not.toHaveProperty('token');
		expect(toServiceWrite(def, base)).not.toHaveProperty('clear_token');
		expect(toServiceWrite(def, { ...base, token: '  secret-value  ' }).token).toBe('secret-value');
		const cleared = toServiceWrite(def, { ...base, clearToken: true });
		expect(cleared.clear_token).toBe(true);
		expect(cleared).not.toHaveProperty('token');
		// A blank token on an existing row validates and preserves the stored token.
		expect(validateServiceDraft(def, base, viewOf('llm_medium'))).toEqual({});
	});

	it('refuses clear_token combined with a typed token', () => {
		const def = SERVICE_DEFINITIONS.llm_medium;
		const draft = { ...serviceDraftFor(def, viewOf('llm_medium')), clearToken: true, token: 'new' };
		expect(Object.keys(validateServiceDraft(def, draft, viewOf('llm_medium')))).toContain('token');
	});

	it('first save requires the token when token is in required_fields', () => {
		const def = SERVICE_DEFINITIONS.llm_medium;
		const view = viewOf('llm_medium', { source: 'unconfigured', token_present: false });
		const draft = {
			...serviceDraftFor(def, view),
			provider: 'acme',
			destination_url: 'https://llm.example.eu/v1',
			model: 'm',
		};
		const errors = validateServiceDraft(def, draft, view);
		expect(errors.token).toBeTruthy();
		expect(validateServiceDraft(def, { ...draft, token: 'k' }, view)).toEqual({});
		// An optional-token service does not require one.
		const image = SERVICE_DEFINITIONS.image_gen;
		const imageDraft = {
			...serviceDraftFor(image, viewOf('image_gen', { source: 'unconfigured', token_present: false })),
			destination_url: 'https://image.example.eu/v1',
			model: 'img',
		};
		expect(
			validateServiceDraft(
				image,
				imageDraft,
				viewOf('image_gen', { source: 'unconfigured', token_present: false }),
			),
		).toEqual({});
	});

	it('validates required fields, formats, providers and closed settings', () => {
		const llmDef = SERVICE_DEFINITIONS.llm_small;
		const empty = serviceDraftFor(llmDef, viewOf('llm_small'));
		const errors = validateServiceDraft(llmDef, empty, viewOf('llm_small'));
		expect(Object.keys(errors).sort()).toEqual(['destination_url', 'model', 'provider', 'token']);

		const vid = SERVICE_DEFINITIONS.video_gen;
		const vidView = viewOf('video_gen');
		const vidDraft = {
			...serviceDraftFor(vid, vidView),
			destination_url: 'https://video.example.eu/v1',
			provider: 'unknown',
			model: 'v',
			token: 'k',
		};
		expect(validateServiceDraft(vid, vidDraft, vidView).provider).toBeTruthy();
		expect(validateServiceDraft(vid, { ...vidDraft, provider: 'kling' }, vidView)).toEqual({});

		const emb = SERVICE_DEFINITIONS.embedding;
		const embView = viewOf('embedding');
		const embDraft = serviceDraftFor(emb, embView);
		expect(
			validateServiceDraft(emb, { ...embDraft, settings: { dimensions: '0' } }, embView)[
				'settings.dimensions'
			],
		).toBeTruthy();
		expect(
			validateServiceDraft(emb, { ...embDraft, settings: { dimensions: 'abc' } }, embView)[
				'settings.dimensions'
			],
		).toBeTruthy();
		expect(validateServiceDraft(emb, { ...embDraft, settings: { dimensions: '768' } }, embView)).toEqual({});
		expect(settingsValue(emb, { dimensions: '768', ignored: 'x' })).toEqual({ dimensions: 768 });
		expect(settingsValue(emb, { dimensions: '' })).toEqual({});

		const tts = SERVICE_DEFINITIONS.tts;
		const ttsView = viewOf('tts');
		const ttsDraft = serviceDraftFor(tts, ttsView);
		expect(
			validateServiceDraft(tts, { ...ttsDraft, settings: { voice: 'v'.repeat(201) } }, ttsView)[
				'settings.voice'
			],
		).toBeTruthy();
		expect(settingsValue(tts, { voice: 'alloy', language: 'en' })).toEqual({
			voice: 'alloy',
			language: 'en',
		});
	});

	it('strata rows are optional overrides: URL or token required on PUT, not both present', () => {
		const def = SERVICE_DEFINITIONS.strata_rag;
		const view = viewOf('strata_rag');
		const draft = serviceDraftFor(def, view);
		expect(validateServiceDraft(def, draft, view).destination_url).toBeTruthy();
		expect(toServiceWrite(def, draft).destination_url).toBe('');
		const tokenOnly = { ...draft, token: 'tok' };
		expect(validateServiceDraft(def, tokenOnly, view)).toEqual({});
		expect(toServiceWrite(def, tokenOnly)).toMatchObject({
			token: 'tok',
			api_format: 'native',
			destination_url: '',
		});
		const urlOnly = { ...draft, destination_url: 'https://model.internal/v1' };
		expect(validateServiceDraft(def, urlOnly, view)).toEqual({});
		expect(toServiceWrite(def, urlOnly)).toMatchObject({ destination_url: 'https://model.internal/v1' });
	});

	it('clearing a strata URL requires a typed token and sends a token-only override', () => {
		const def = SERVICE_DEFINITIONS.strata_ingest;
		const view = viewOf('strata_ingest');
		const draft = { ...serviceDraftFor(def, view), destination_url: '' };
		// A blank destination alone is not a carrier (the server refuses it missing_required_field).
		expect(validateServiceDraft(def, draft, view).destination_url).toBeTruthy();
		const tokenOnly = { ...draft, token: 'tok' };
		expect(validateServiceDraft(def, tokenOnly, view)).toEqual({});
		const write = toServiceWrite(def, tokenOnly);
		expect(write.destination_url).toBe('');
		expect(write.token).toBe('tok');
	});

	it('decision_model systemone_jev allows a blank model and omits it so jev-latest applies', () => {
		const def = SERVICE_DEFINITIONS.decision_model;
		const view = viewOf('decision_model');
		const draft = {
			...serviceDraftFor(def, view),
			api_format: 'systemone_jev',
			model: '',
		};
		expect(validateServiceDraft(def, draft, view)).toEqual({});
		const write = toServiceWrite(def, draft);
		expect(write).not.toHaveProperty('model');
	});

	it('Test body uses draft overrides and omits a blank/cleared token', () => {
		const def = SERVICE_DEFINITIONS.llm_medium;
		const view = viewOf('llm_medium');
		const base = {
			...serviceDraftFor(def, view),
			destination_url: 'https://draft.example/v1',
		};
		const blank = toServiceTestInput(def, base, view);
		expect(blank).toEqual({ destination_url: 'https://draft.example/v1' });
		expect(blank).not.toHaveProperty('token');
		expect(blank).not.toHaveProperty('settings');
		expect(toServiceTestInput(def, { ...base, token: 'draft-secret' }, view).token).toBe('draft-secret');
		expect(toServiceTestInput(def, { ...base, token: 'x', clearToken: true }, view)).not.toHaveProperty(
			'token',
		);
	});

	it('words source and probe states from the contract', () => {
		expect(sourceWord('tenant')).toBe('ok');
		expect(sourceWord('standard_dependency')).toBe('idle');
		expect(sourceWord('unconfigured')).toBe('warn');
		expect(probeWord('reachable')).toBe('ok');
		expect(probeWord('unauthorized')).toBe('err');
		expect(probeWord('unconfigured')).toBe('warn');
	});
});

describe('services client', () => {
	it('calls the contract routes with the right method and body', async () => {
		const calls: { url: string; method: string; body: unknown }[] = [];
		const fetch = (async (url: string, init: RequestInit) => {
			calls.push({ url, method: init.method!, body: init.body ? JSON.parse(init.body as string) : null });
			return new Response(JSON.stringify({ services: [] }), { status: 200 });
		}) as unknown as typeof globalThis.fetch;
		const c = createClient({ baseUrl: 'http://api', token: async () => 't', job: () => 'j', fetch });
		const write: ServiceWrite = {
			destination_url: 'https://llm.example.eu/v1',
			provider: 'acme',
			api_format: 'openai_chat',
			model: 'model-name',
			settings: {},
		};
		await c.services();
		await c.service('llm_small');
		await c.saveService('llm_medium', write);
		await c.deleteService('strata_rag');
		await c.testService('video_gen', { provider: 'kling', token: 'draft-secret' });
		expect(calls.map((x) => `${x.method} ${x.url}`)).toEqual([
			'GET http://api/api/services',
			'GET http://api/api/services/llm_small',
			'PUT http://api/api/services/llm_medium',
			'DELETE http://api/api/services/strata_rag',
			'POST http://api/api/services/video_gen/test',
		]);
		expect(calls[2]!.body).toEqual(write);
		expect(calls[4]!.body).toEqual({ provider: 'kling', token: 'draft-secret' });
	});

	it('passes the RFC 9457 problem type and errors through', async () => {
		const fetch = (async () =>
			new Response(JSON.stringify(read('service_error')), {
				status: 422,
				headers: { 'content-type': 'application/problem+json' },
			})) as unknown as typeof globalThis.fetch;
		const c = createClient({ baseUrl: 'http://api', token: async () => 't', fetch });
		await expect(
			c.saveService('llm_medium', { destination_url: 'https://169.254.169.254/v1' }),
		).rejects.toMatchObject({
			status: 422,
			code: 'destination_not_allowed',
			details: {
				type: 'destination_not_allowed',
				status: 422,
				errors: expect.any(Array),
			},
		});
	});
});
