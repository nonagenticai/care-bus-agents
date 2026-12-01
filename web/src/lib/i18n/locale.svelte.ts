/**
 * The live Admin/console locale. `setLocale` is called once per tenant scope (bootstrap and a
 * super_admin's tenant switch) and after the tenant-settings save; `t` reads it, so templates
 * that call `t` re-render when the language changes.
 */
import { adminLanguage, tIn, type AdminKey, type AdminLanguage } from './messages';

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
export function t(key: AdminKey, vars?: Record<string, string | number>): string {
	return tIn(i18n.lang, key, vars);
}
