import { guardedJobLoad, MATTERS_ENABLED } from '$lib/features';

export const load = guardedJobLoad(MATTERS_ENABLED);
