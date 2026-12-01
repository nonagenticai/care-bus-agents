/**
 * The languages the assistant answers and writes in (`carebus::language::LANGUAGES` on the server). English is
 * the default; a tenant picks one in its job's settings. The same set is offered for the signup email.
 *
 * The display name of each language is a catalog key (`ui.language.name.<code>`), rendered by
 * `languageNameOf` so a picker names languages in the UI's own language.
 */
export const LANGUAGES = ['ar', 'de', 'en', 'es', 'fr', 'he', 'nl', 'pl'] as const;
export type Language = (typeof LANGUAGES)[number];
export const DEFAULT_LANGUAGE: Language = 'en';

/** The primary subtag of a language tag, when it is one we write; unknown values read as English. */
export function languageCode(value: string | null | undefined): Language {
	const primary = (value ?? '').trim().toLowerCase().split(/[-_]/)[0];
	return (LANGUAGES as readonly string[]).includes(primary ?? '') ? (primary as Language) : DEFAULT_LANGUAGE;
}
