/**
 * A Web Storage object for the chosen backend, or null during SSR or when the browser blocks storage access.
 */
export function safeStorage(kind: 'local' | 'session'): Storage | null {
	try {
		if (kind === 'local') {
			return typeof localStorage === 'undefined' ? null : localStorage;
		}
		return typeof sessionStorage === 'undefined' ? null : sessionStorage;
	} catch {
		return null;
	}
}
