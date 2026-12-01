/**
 * The languages the assistant answers and writes in (`carebus::language::LANGUAGES` on the server). English is
 * the default; a tenant picks one in its job's settings. The same set is offered for the signup email.
 */
export const LANGUAGES = ['ar', 'de', 'en', 'es', 'fr', 'he', 'nl', 'pl'] as const;
export type Language = (typeof LANGUAGES)[number];
export const LANGUAGE_NAMES: Record<Language, string> = {
	ar: 'Arabic',
	de: 'German',
	en: 'English',
	es: 'Spanish',
	fr: 'French',
	he: 'Hebrew',
	nl: 'Dutch',
	pl: 'Polish',
};

/** The language's own name, used in selectors whatever the UI language is. */
export const LANGUAGE_ENDONYMS: Record<Language, string> = {
	ar: 'العربية',
	de: 'Deutsch',
	en: 'English',
	es: 'Español',
	fr: 'Français',
	he: 'עברית',
	nl: 'Nederlands',
	pl: 'Polski',
};
export const DEFAULT_LANGUAGE: Language = 'en';

/** The English name of a stored value; an unknown value reads as English, as it does on the server. */
export function languageName(code: string | null | undefined): string {
	if (!code) return LANGUAGE_NAMES[DEFAULT_LANGUAGE];
	return LANGUAGE_NAMES[code as Language] ?? LANGUAGE_NAMES[DEFAULT_LANGUAGE];
}

/** The primary subtag of a language tag, when it is one we write; unknown values read as English. */
export function languageCode(value: string | null | undefined): Language {
	const primary = (value ?? '').trim().toLowerCase().split(/[-_]/)[0];
	return (LANGUAGES as readonly string[]).includes(primary ?? '') ? (primary as Language) : DEFAULT_LANGUAGE;
}
