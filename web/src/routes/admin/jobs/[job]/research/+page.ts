import { guardFeature, RESEARCH_ENABLED } from '$lib/features';

export const load = ({ params }: { params: { job: string } }) => {
	guardFeature(RESEARCH_ENABLED, params.job);
};
