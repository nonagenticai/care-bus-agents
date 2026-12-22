import { guardJobFeaturePage } from '$lib/features';

/** Redirects hidden feature pages (matters; research if disabled) to the job dashboard. */
export function load({ params, url }: { params: { job: string }; url: URL }): void {
	guardJobFeaturePage(url.pathname, params.job);
}
