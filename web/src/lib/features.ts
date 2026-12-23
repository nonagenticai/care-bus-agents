import { redirect } from '@sveltejs/kit';
import { jobPath } from './scope';

/**
 * Research runs (plan 18): the Research menu entry and page. Shown (owner, 2026-10-25). Set `false` to hide them:
 * the entry goes and the page redirects to the job dashboard. The API, the researcher and their data are unchanged
 * either way.
 */
export const RESEARCH_ENABLED = true;

/**
 * Legal matters (plan 18, migration 0026). Hidden (owner, 2026-10-25: no value for single-member tenants): no menu
 * entry, `/matters` redirects to the job dashboard, and the research page shows no matter anywhere. The API still
 * enforces the walls when a run names a matter; a legal-profile run no longer needs one. Set `true` to show them.
 */
export const MATTERS_ENABLED = false;

/** Redirects a disabled feature page (e.g. matters) to the job dashboard via SvelteKit's `redirect(307, ...)`; a
 * no-op once `enabled`. The app sets `ssr = false` (src/routes/+layout.ts), so this runs client-side during
 * navigation — a client redirect, not a server HTTP 307. */
export function guardFeature(enabled: boolean, job: string): void {
	if (!enabled) redirect(307, jobPath(job));
}

/** Job pages gated by a feature flag: the sub-path under `/admin/jobs/{job}` paired with its shown flag. */
const FEATURE_PAGES: readonly [string, boolean][] = [
	['/matters', MATTERS_ENABLED],
	['/research', RESEARCH_ENABLED],
];

/**
 * Percent-decoded path segments, decoding each segment once (so `%5F`/`%5f` is `_`). Mirrors SvelteKit routing
 * exactly: a path starts with `/`, allows at most one trailing slash, and has no internal empty segment
 * (`/admin/jobs/x//matters` and `/admin/jobs/x/matters//` match no route, so they are left untouched instead of
 * being redirected). Malformed encoding cannot match a route, so it returns null instead of throwing.
 */
function decodedSegments(pathname: string): string[] | null {
	if (!pathname.startsWith('/')) return null;
	const body = pathname.endsWith('/') ? pathname.slice(0, -1) : pathname;
	if (body === '') return [];
	const raw = body.slice(1).split('/');
	if (raw.some((segment) => segment === '')) return null;
	try {
		return raw.map((segment) => decodeURIComponent(segment));
	} catch {
		return null;
	}
}

/**
 * Guard for the `[job]` layout load. One check covers every feature-gated job page instead of a `+page.ts` load
 * module per route; a disabled page redirects to the job dashboard before it renders. Compare the decoded,
 * normalised segments: SvelteKit matches routes on the once-decoded pathname with optional trailing slash, so a
 * raw `pathname === jobPath(job, route)` would miss `/admin/jobs/customer%5Fcare_agent/matters/` and render the
 * page.
 */
export function guardJobFeaturePage(pathname: string, job: string): void {
	const actual = decodedSegments(pathname);
	if (!actual) return;
	for (const [route, enabled] of FEATURE_PAGES) {
		const expected = ['admin', 'jobs', job, ...route.split('/').filter((segment) => segment !== '')];
		if (actual.length === expected.length && actual.every((segment, i) => segment === expected[i])) {
			guardFeature(enabled, job);
		}
	}
}
