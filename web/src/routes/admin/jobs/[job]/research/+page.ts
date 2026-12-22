import { guardedJobLoad, RESEARCH_ENABLED } from '$lib/features';

export const load = guardedJobLoad(RESEARCH_ENABLED);
