/** The console shows at most this many starter buttons; the job setting is free text. */
export const MAX_STARTERS = 8;
/** One starter is cut at this many characters (a chat chip, not a paragraph). */
export const MAX_STARTER_CHARS = 200;

/**
 * A job's `starters` setting → the console's prompt buttons. One per line, trimmed, blanks dropped,
 * duplicates removed (a duplicate key would break the `{#each}` keyed block), bounded in count and length.
 * Absent/empty means the job offers no starters: it is the job's configuration, never code.
 */
export function parseStarters(value: string | null | undefined): string[] {
	if (!value) return [];
	const out: string[] = [];
	for (const raw of value.split(/\r?\n/)) {
		const line = raw.trim();
		if (!line) continue;
		const bounded = [...line].slice(0, MAX_STARTER_CHARS).join('').trim();
		if (bounded && !out.includes(bounded)) out.push(bounded);
		if (out.length === MAX_STARTERS) break;
	}
	return out;
}
