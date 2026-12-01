// web/tests/unit/i18n.test.ts
import { describe, expect, it } from 'vitest';
import { en } from '../../src/lib/i18n/en';
import { LOCALES } from '../../src/lib/i18n/locales';
import { adminLanguage, tIn } from '../../src/lib/i18n/messages';
import { dir, setLocale } from '../../src/lib/i18n/locale.svelte';

/** The `{name}` placeholders in a template, as a sorted list. */
const placeholders = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]!).sort();

describe('admin i18n', () => {
	it('normalizes a language tag to a supported code, unknown values to English', () => {
		expect(adminLanguage('pl-PL')).toBe('pl');
		expect(adminLanguage(' ar ')).toBe('ar');
		expect(adminLanguage('xx')).toBe('en');
		expect(adminLanguage(null)).toBe('en');
	});

	it('normalizes an unknown language to English and uses the locale value when present', () => {
		expect(tIn('xx', 'common.save')).toBe('Save');
		expect(tIn(null, 'common.save')).toBe('Save');
		expect(tIn('pl', 'common.save')).toBe('Zapisz');
		expect(tIn('pl', 'nav.console')).toBe('Konsola');
	});

	it('fills placeholders once and leaves a brace with no variable intact', () => {
		expect(tIn('en', 'shell.page_title', { page: 'Dashboard' })).toBe('Dashboard · Care Bus');
		expect(tIn('en', 'shell.page_title', { page: '{other}' })).toBe('{other} · Care Bus');
	});

	it('sets dir rtl for Arabic and Hebrew and ltr otherwise', () => {
		setLocale('ar');
		expect(dir()).toBe('rtl');
		setLocale('he');
		expect(dir()).toBe('rtl');
		setLocale('pl');
		expect(dir()).toBe('ltr');
		setLocale('en');
	});

	it('has no placeholder mismatch in any translated value', () => {
		for (const [lang, messages] of Object.entries(LOCALES)) {
			for (const [key, value] of Object.entries(messages)) {
				expect(placeholders(value), `${lang}:${key}`).toEqual(placeholders(en[key as keyof typeof en] ?? ''));
			}
		}
	});

	it('every locale translates every key', () => {
		for (const [lang, messages] of Object.entries(LOCALES)) {
			const missing = Object.keys(en).filter((k) => messages[k as keyof typeof en] === undefined);
			expect(
				missing,
				`${lang} is missing ${missing.length} key(s): ${missing.slice(0, 10).join(', ')}`,
			).toEqual([]);
		}
	});

	it('has an object for every supported language', () => {
		expect(Object.keys(LOCALES).sort()).toEqual(['ar', 'de', 'en', 'es', 'fr', 'he', 'nl', 'pl']);
	});
});
