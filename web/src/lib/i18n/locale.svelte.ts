/**
 * The live Admin/console locale. `setLocale` is called once per tenant scope (bootstrap and a
 * super_admin's tenant switch) and after the tenant-settings save; `t`/`tp` read it, so templates
 * that call them re-render when the language changes.
 */
import type { PluralKey, StringKey } from './en';
import { adminLanguage, tIn, tpIn, type AdminLanguage } from './messages';
import { languageCode, type Language } from '$lib/languages';

export const i18n = $state<{ lang: AdminLanguage }>({ lang: 'en' });

/** Apply a stored/tenant language; null, unknown or a failed read means English. */
export function setLocale(value: string | null | undefined): void {
	i18n.lang = adminLanguage(value);
}

/** The writing direction of the current language. */
export function dir(): 'ltr' | 'rtl' {
	return i18n.lang === 'ar' || i18n.lang === 'he' ? 'rtl' : 'ltr';
}

/** The text of `key` in the current language, with `{placeholders}` filled from `vars`. */
export function t(key: StringKey, vars?: Record<string, string | number>): string {
	return tIn(i18n.lang, key, vars);
}

/** The plural form of `key` that `count` selects in the current language. */
export function tp(key: PluralKey, count: number, vars?: Record<string, string | number>): string {
	return tpIn(i18n.lang, key, count, vars);
}

/** The catalog key naming a language in the UI's language (the pickers, the tenant default line). */
const LANGUAGE_NAME_KEY: Record<Language, StringKey> = {
	ar: 'ui.language.name.ar',
	de: 'ui.language.name.de',
	en: 'ui.language.name.en',
	es: 'ui.language.name.es',
	fr: 'ui.language.name.fr',
	he: 'ui.language.name.he',
	nl: 'ui.language.name.nl',
	pl: 'ui.language.name.pl',
};

/** The name of `code` in the current UI language; unknown codes read as English. */
export function languageNameOf(code: string | null | undefined): string {
	return t(LANGUAGE_NAME_KEY[languageCode(code)]);
}
