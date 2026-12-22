/**
 * Narrow an unknown JSON value to a plain object: non-null, non-array objects only, else null.
 */
export const asObject = (v: unknown): Record<string, unknown> | null =>
	v !== null && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : null;
