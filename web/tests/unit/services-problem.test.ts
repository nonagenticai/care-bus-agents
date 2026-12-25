// @verify=TSC2.1.2 — the web services client parses RFC 9457 problems from /api/services.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { ApiError, createClient } from '../../src/lib/api/client';
import type { ServiceProblem } from '../../src/lib/api/services';

const read = (name: string): ServiceProblem =>
	JSON.parse(readFileSync(`src/lib/api/fixtures/services/${name}.json`, 'utf8'));

describe('services RFC 9457 problems', () => {
	it('parses RFC 9457 problems for /api/services', async () => {
		const problem = read('service_error');
		const fetch = (async () =>
			new Response(JSON.stringify(problem), {
				status: 422,
				headers: { 'content-type': 'application/problem+json' },
			})) as unknown as typeof globalThis.fetch;
		const c = createClient({ baseUrl: 'http://api', token: async () => 't', fetch });
		const err = (await c
			.saveService('llm_medium', { destination_url: 'https://169.254.169.254/v1' })
			.catch((e: unknown) => e)) as ApiError;
		expect(err).toBeInstanceOf(ApiError);
		expect(err.status).toBe(422);
		expect(err.code).toBe(problem.type);
		expect(err.code).toBe('destination_not_allowed');
		expect(err.message).toBe(problem.detail);
		const details = err.details as unknown as ServiceProblem;
		expect(details.type).toBe('destination_not_allowed');
		expect(details.instance).toBe('/api/services/llm_medium');
		expect(details.request_id).toBe(problem.request_id);
		expect(details.errors?.[0]).toMatchObject({
			field: 'destination_url',
			code: 'destination_not_allowed',
		});
	});

	it('accepts a problem without instance or request_id (both optional)', async () => {
		const problem = {
			type: 'not_found',
			title: 'Not Found',
			status: 404,
			detail: 'route not found',
		};
		const fetch = (async () =>
			new Response(JSON.stringify(problem), {
				status: 404,
				headers: { 'content-type': 'application/problem+json' },
			})) as unknown as typeof globalThis.fetch;
		const c = createClient({ baseUrl: 'http://api', token: async () => 't', fetch });
		await expect(c.service('llm_medium')).rejects.toMatchObject({
			status: 404,
			code: 'not_found',
			message: 'route not found',
		});
	});
});
