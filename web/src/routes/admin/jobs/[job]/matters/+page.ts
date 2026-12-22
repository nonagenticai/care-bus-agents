import { guardFeature, MATTERS_ENABLED } from '$lib/features';

export const load = ({ params }: { params: { job: string } }) => {
	guardFeature(MATTERS_ENABLED, params.job);
};
