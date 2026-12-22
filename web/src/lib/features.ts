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

/** Redirects a disabled feature page (e.g. matters) to the job dashboard with 307; a no-op once `enabled`. */
export function guardFeature(enabled: boolean, job: string): void {
	if (!enabled) redirect(307, jobPath(job));
}

/** SvelteKit page load that redirects to the job dashboard while `enabled` is false (see `guardFeature`). */
export function guardedJobLoad(enabled: boolean) {
	return ({ params }: { params: { job: string } }) => guardFeature(enabled, params.job);
}
