/**
 * The Admin/console UI's language catalog. The tenant's language (GET /api/tenant/settings) is
 * the source; English is the default and the fallback for a key a locale has not translated.
 * Mirrors `chat/messages.ts`: one-pass `{placeholder}` substitution, nothing re-expanded.
 *
 * A count that governs a noun is a plural family (`PluralForms`): `tp`/`tpIn` select the form with
 * the locale's CLDR rules and inject `{count}`. A plain string is rendered by `t`/`tIn`.
 */
import { LANGUAGES, languageCode, type Language } from '$lib/languages';
import { en, type AdminKey, type LocaleCatalog, type Message, type PluralKey, type StringKey } from './en';
import { LOCALES } from './locales';

export { en };
export type { AdminKey, LocaleCatalog, Message, PluralKey, StringKey };
export type AdminLanguage = Language;
export const ADMIN_LANGUAGES = LANGUAGES;

/**
 * A translator: the locale's `t`, or the English catalog. Every display helper takes one and defaults
 * to English, so a caller that does not care about the locale (tests, non-UI code) gets today's text.
 */
export type Translate = (key: StringKey, vars?: Record<string, string | number>) => string;

/** The primary subtag of `value` when we write it; unknown values read as English. */
export function adminLanguage(value: string | null | undefined): AdminLanguage {
	return languageCode(value);
}

/** One `Intl.PluralRules` per language; construction is not free and locales do not change. */
const RULES = new Map<AdminLanguage, Intl.PluralRules>();

function pluralRules(language: AdminLanguage): Intl.PluralRules {
	let rules = RULES.get(language);
	if (!rules) {
		rules = new Intl.PluralRules(language);
		RULES.set(language, rules);
	}
	return rules;
}

/** One-pass `{placeholder}` substitution; an unknown placeholder stays literal. */
function fill(template: string, vars?: Record<string, string | number>): string {
	if (!vars) return template;
	return template.replace(/\{(\w+)\}/g, (match, name: string) => {
		const value = vars[name];
		return value === undefined ? match : String(value);
	});
}

/** The locale's value for `key`, falling back to English for a locale without it. */
function messageIn(language: AdminLanguage, key: AdminKey): Message {
	return LOCALES[language][key] ?? en[key];
}

/** The English `other` form of a plural family, the last-resort fallback. */
function englishOther(key: PluralKey): string {
	const value = en[key] as Message;
	return typeof value === 'string' ? value : (value.other ?? '');
}

/** The text of `key` in `language`, with `{placeholders}` filled from `vars`. */
export function tIn(
	language: string | null | undefined,
	key: StringKey,
	vars?: Record<string, string | number>,
): string {
	const value = messageIn(adminLanguage(language), key);
	// A plural family reached through `t` is a programmer error; render its `other` form rather
	// than an object. Typed callsites cannot get here.
	return typeof value === 'string' ? fill(value, vars) : fill(value.other ?? '', vars);
}

/** The English catalog translator, for callers that do not pass the locale's `t`. */
export const english: Translate = (key, vars) => tIn('en', key, vars);

/** The form of the plural family `key` that `count` selects, in `language`, placeholders filled. */
export function tpIn(
	language: string | null | undefined,
	key: PluralKey,
	count: number,
	vars?: Record<string, string | number>,
): string {
	const lang = adminLanguage(language);
	const value = messageIn(lang, key);
	let template: string;
	if (typeof value === 'string') {
		template = value;
	} else {
		template = value[pluralRules(lang).select(count)] ?? value.other ?? englishOther(key);
	}
	return fill(template, { ...vars, count });
}
