// Legal matters are hidden by default (src/lib/features.ts, owner 2026-10-25): the matters page redirects to the job
// dashboard, the research page shows no matter anywhere, and research stays visible.
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Api } from '../../src/lib/api/client';
import { createProblem } from '../../src/lib/api/research';
import { app } from '../../src/lib/app.svelte';
import { session } from '../../src/lib/auth/session.svelte';
import { MATTERS_ENABLED, RESEARCH_ENABLED } from '../../src/lib/features';
import { meAs } from './me';
import ResearchPage from '../../src/routes/admin/jobs/[job]/research/+page.svelte';
import { load as jobLayoutLoad } from '../../src/routes/admin/jobs/[job]/+layout';

afterEach(() => {
	cleanup();
	app.api = null;
	session.set(null, null);
});

describe('legal matters hidden, research visible', () => {
	it('flags: research on, matters off', () => {
		expect(RESEARCH_ENABLED).toBe(true);
		expect(MATTERS_ENABLED).toBe(false);
	});

	const JOB = 'customer_care_agent';
	const at = (path: string, job = JOB) => ({
		params: { job },
		url: new URL(`http://localhost${path}`),
	});
	function redirectOf(path: string, job = JOB): unknown {
		try {
			jobLayoutLoad(at(path, job));
			return null;
		} catch (e) {
			return e;
		}
	}

	it('canonical, percent-encoded and trailing-slash matters URLs redirect to the job dashboard', () => {
		for (const path of [
			`/admin/jobs/${JOB}/matters`,
			'/admin/jobs/customer%5Fcare_agent/matters',
			'/admin/jobs/customer%5fcare_agent/matters',
			`/admin/jobs/${JOB}/matters/`,
			'/admin/jobs/customer%5Fcare_agent/matters/',
			'/admin/jobs/customer%5fcare_agent/matters/',
		]) {
			expect(redirectOf(path), path).toMatchObject({ status: 307, location: `/admin/jobs/${JOB}` });
		}
	});

	it('research stays visible for canonical, percent-encoded and trailing-slash URLs', () => {
		for (const path of [
			`/admin/jobs/${JOB}/research`,
			'/admin/jobs/customer%5Fcare_agent/research',
			'/admin/jobs/customer%5fcare_agent/research',
			`/admin/jobs/${JOB}/research/`,
			'/admin/jobs/customer%5Fcare_agent/research/',
		]) {
			expect(() => jobLayoutLoad(at(path)), path).not.toThrow();
		}
	});

	it('matches decoded page segments, query/hash ignored', () => {
		for (const path of [
			`/admin/jobs/${JOB}/%6Datters`,
			`/admin/jobs/${JOB}/m%61tters`,
			`/admin/jobs/${JOB}/matters?x=1#y`,
		]) {
			expect(redirectOf(path), path).toMatchObject({ status: 307, location: `/admin/jobs/${JOB}` });
		}
	});

	it('matches the decoded job param (SvelteKit decoding boundaries)', () => {
		// `%2F` in the job segment: SvelteKit decodes `[job]` to `x/matters`; the matters child still redirects.
		expect(redirectOf('/admin/jobs/x%2Fmatters/matters', 'x/matters')).toMatchObject({
			status: 307,
			location: '/admin/jobs/x%2Fmatters',
		});
		// `%20` in the job segment.
		expect(redirectOf('/admin/jobs/customer%20care_agent/matters', 'customer care_agent')).toMatchObject({
			status: 307,
			location: '/admin/jobs/customer%20care_agent',
		});
		// Job ids are case-sensitive.
		expect(redirectOf('/admin/jobs/CUSTOMER_CARE_AGENT/matters', 'CUSTOMER_CARE_AGENT')).toMatchObject({
			status: 307,
			location: '/admin/jobs/CUSTOMER_CARE_AGENT',
		});
		// Double encoding is decoded once: `%255F` is the literal job id `customer%5Fcare_agent`, not `_`.
		expect(redirectOf('/admin/jobs/customer%255Fcare_agent/matters', 'customer%5Fcare_agent')).toMatchObject({
			status: 307,
			location: '/admin/jobs/customer%255Fcare_agent',
		});
	});

	it('leaves URLs whose decoded job or page segment does not match untouched', () => {
		for (const [path, job] of [
			[`/admin/jobs/${JOB}/matters%20`, JOB],
			[`/admin/jobs/${JOB}/%6Datters%20`, JOB],
			['/admin/jobs/customer%255Fcare_agent/matters', JOB],
			['/admin/jobs/customer%20care_agent/matters', JOB],
			['/admin/jobs/CUSTOMER_CARE_AGENT/matters', JOB],
			['/admin/jobs/x%2Fmatters', 'x/matters'],
			// SvelteKit does not collapse internal slashes or accept a second trailing slash: these URLs match
			// no route and are left to 404, not redirected.
			[`/admin/jobs/${JOB}//matters`, JOB],
			[`/admin/jobs/${JOB}//matters/`, JOB],
			[`/admin/jobs/${JOB}/matters//`, JOB],
			[`//admin/jobs/${JOB}/matters`, JOB],
		] as const) {
			expect(() => jobLayoutLoad(at(path, job)), path).not.toThrow();
		}
	});

	it('leaves the dashboard and other [job] routes untouched', () => {
		for (const path of [
			`/admin/jobs/${JOB}`,
			`/admin/jobs/${JOB}/`,
			'/admin/jobs/customer%5Fcare_agent',
			`/admin/jobs/${JOB}/knowledge`,
			'/admin/jobs/customer%5Fcare_agent/knowledge/',
			`/admin/jobs/${JOB}/matters/extra`,
		]) {
			expect(() => jobLayoutLoad(at(path)), path).not.toThrow();
		}
	});

	it('tolerates malformed percent encoding without throwing', () => {
		expect(() => jobLayoutLoad(at('/admin/jobs/%E0%A4%A/matters'))).not.toThrow();
	});

	it('the research page shows no matter, asks for none, and does not read matters', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_user'));
		const created = vi.fn(async () => ({
			id: 'r2',
			profile: 'legal',
			matter_id: null,
			question: 'Czy?',
			status: 'queued',
			steps_used: 0,
			tokens_used: 0,
			created_at: '2026-10-23T09:00:00Z',
			finished_at: null,
			report: null,
		}));
		const api = {
			knowledgeStores: vi.fn(async () => ({ items: [], next: null })),
			researchRuns: vi.fn(async () => ({
				items: [
					{
						id: 'r1',
						profile: 'legal',
						matter_id: null,
						question: 'Czy?',
						status: 'done',
						steps_used: 1,
						tokens_used: 2,
						created_at: '2026-10-23T09:00:00Z',
						finished_at: '2026-10-23T09:03:00Z',
					},
				],
				next: null,
			})),
			legalMatters: vi.fn(),
			createResearchRun: created,
			researchRun: vi.fn(async () => new Promise(() => {})),
		};
		app.api = api as unknown as Api;
		const { container } = render(ResearchPage);
		await screen.findByRole('table', { name: 'Research runs' });
		await fireEvent.change(screen.getByLabelText('Profile'), { target: { value: 'legal' } });
		expect(container.textContent ?? '').not.toMatch(/matter/i);
		expect(container.querySelector('[aria-label="Matter filter"]')).toBeNull();
		expect(api.legalMatters).not.toHaveBeenCalled();
		// a legal run starts without a matter
		await fireEvent.input(screen.getByLabelText('Question'), { target: { value: 'Czy?' } });
		await fireEvent.click(screen.getByRole('button', { name: 'Start run' }));
		expect(created).toHaveBeenCalledWith({ profile: 'legal', question: 'Czy?' });
	});

	it('a walled-store refusal is worded without matters', () => {
		expect(createProblem('store_walled')).not.toMatch(/matter/i);
	});
});
