/**
 * The Admin/console UI's language catalog. The tenant's language (GET /api/tenant/settings) is
 * the source; English is the default and the fallback for a key a locale has not translated.
 * Mirrors `chat/messages.ts`: one-pass `{placeholder}` substitution, nothing re-expanded.
 */
import { LANGUAGES, languageCode, type Language } from '$lib/languages';
import { en, type AdminKey } from './en';
import { LOCALES } from './locales';

export { en };
export type { AdminKey };
export type AdminLanguage = Language;
export const ADMIN_LANGUAGES = LANGUAGES;

/** The primary subtag of `value` when we write it; unknown values read as English. */
export function adminLanguage(value: string | null | undefined): AdminLanguage {
	return languageCode(value);
}

/** The text of `key` in `language`, with `{placeholders}` filled from `vars`. */
export function tIn(
	language: string | null | undefined,
	key: AdminKey,
	vars?: Record<string, string | number>,
): string {
	const template = LOCALES[adminLanguage(language)][key] ?? en[key];
	if (!vars) return template;
	return template.replace(/\{(\w+)\}/g, (match, name: string) => {
		const value = vars[name];
		return value === undefined ? match : String(value);
	});
}
