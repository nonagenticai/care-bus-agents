// web/tests/unit/i18n.test.ts
import { describe, expect, it } from 'vitest';
import { en } from '../../src/lib/i18n/en';
import { LOCALES } from '../../src/lib/i18n/locales';
import { adminLanguage, tIn, tpIn } from '../../src/lib/i18n/messages';
import { dir, languageNameOf, setLocale } from '../../src/lib/i18n/locale.svelte';

/** The `{name}` placeholders in a template, as a sorted list. */
const placeholders = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]!).sort();

type EnValue = (typeof en)[keyof typeof en];
const isFamily = (v: EnValue | unknown): v is Record<string, string> => typeof v === 'object' && v !== null;

const PLURAL_CATEGORIES = ['zero', 'one', 'two', 'few', 'many', 'other'];
const pluralKeys = (Object.keys(en) as (keyof typeof en)[]).filter((k) => isFamily(en[k]));

/**
 * The placeholders that carry a runtime count the UI displays. A plain string in which one of
 * these is followed by a word must be a plural family — the rule is not limited to `{count}`,
 * which is how the console trace note (`{shown}`/`{hidden}`), the deleted-source messages
 * (`{documents}`), the JSON viewer / eval progress (`{total}`) and the store size chips
 * (`{chunks}`/`{tokens}`) escaped it.
 *
 * `{max}`/`{min}` are validation bounds, not display counts. The only bounds that govern a noun
 * in the catalog are the "at most {max} characters / stores" messages, and every one of those is
 * >= 20 (SPACE_LABEL_MAX/STORE_LABEL_MAX 120, MAX_PRECHECK 500, QUESTION_MAX 8000, STORES_MAX 20,
 * MATTER_NAME_MAX 200, MATTER_REFERENCE_MAX 100), so no reachable value falls in a one/few band.
 * The provider temperature and gate-score bounds govern no noun.
 */
const COUNT_PLACEHOLDERS = [
	'count',
	'shown',
	'hidden',
	'total',
	'documents',
	'chunks',
	'tokens',
	'rows',
	'remaining',
	'steps',
	'seconds',
] as const;
const COUNT_WORD = new RegExp(`\\{(${COUNT_PLACEHOLDERS.join('|')})\\}\\s+[A-Za-z]`);

/** Plain English strings where a count is followed by a word but does NOT govern it: a label
 * ("N of M"), an adverb ("(N now)"). Each entry states why it is not a governed noun; an entry
 * whose key no longer matches the rule is stale and fails the test. */
const COUNT_LABEL_ALLOW = new Map([
	['knowledge.eval.questions_sub', '"{count} of {max}" is a label; "of" is not a noun'],
	['jobs_content.research.err.question_long', '"{count} now" is an adverb (a parenthetical)'],
	['admin.onboarding.step_summary', '"{done}/{total} done" is a progress label; "done" is a participle'],
	['knowledge.stores.result_summary', '"{total} total" is a modifier, not a governed noun'],
	['admin.onboarding.steps_failed', '"{steps} failed" is a participle, not a governed noun'],
	['jobs_content.research.detail.updating_every', '"{seconds} s" is a unit symbol, not a noun'],
	['knowledge.eval.run_detail_took', '"{seconds} s" is a unit symbol, not a noun'],
]);

const LANGUAGES = ['ar', 'de', 'en', 'es', 'fr', 'he', 'nl', 'pl'] as const;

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

	it('has no placeholder mismatch in any translated plain value', () => {
		for (const [lang, messages] of Object.entries(LOCALES)) {
			for (const [key, value] of Object.entries(messages)) {
				const english = en[key as keyof typeof en];
				if (typeof english !== 'string') continue;
				expect(typeof value, `${lang}:${key}`).toBe('string');
				expect(placeholders(value as string), `${lang}:${key}`).toEqual(placeholders(english));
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

	it('every plural family carries exactly its locale categories with matching placeholders', () => {
		for (const lang of LANGUAGES) {
			const required = new Intl.PluralRules(lang).resolvedOptions().pluralCategories;
			const messages = LOCALES[lang];
			for (const key of pluralKeys) {
				const english = en[key] as unknown as Record<string, string>;
				const forms = messages[key];
				expect(isFamily(forms), `${lang}:${key} is a plural family`).toBe(true);
				const got = forms as Record<string, string>;
				for (const category of required) {
					expect(typeof got[category], `${lang}:${key} has ${category}`).toBe('string');
				}
				for (const [category, form] of Object.entries(got)) {
					expect(PLURAL_CATEGORIES, `${lang}:${key}.${category} is a CLDR category`).toContain(category);
					expect(form.trim(), `${lang}:${key}.${category} is not empty`).not.toBe('');
					expect(placeholders(form), `${lang}:${key}.${category}`).toEqual(placeholders(english.other!));
				}
			}
		}
	});

	it('selects the form by the locale CLDR rules', () => {
		const key = 'knowledge.source.deleted_with';
		const forms = (lang: (typeof LANGUAGES)[number]) => LOCALES[lang][key] as Record<string, string>;
		/** The catalog form `count` selects, with `{count}` filled: what the UI should show. */
		const form = (lang: (typeof LANGUAGES)[number], count: number) => {
			const category = new Intl.PluralRules(lang).select(count);
			return (forms(lang)[category] ?? forms(lang).other!).replace('{count}', String(count));
		};

		expect(tpIn('en', key, 1)).toBe('Source deleted with its 1 document.');
		expect(tpIn('en', key, 2)).toBe('Source deleted with its 2 documents.');
		// Unknown or missing language reads as English.
		expect(tpIn('xx', key, 2)).toBe('Source deleted with its 2 documents.');

		// Polish: 1 = one, 2 = few, 5 = many, 22 = few, 25 = many.
		expect(tpIn('pl', key, 1)).toBe(form('pl', 1));
		expect(tpIn('pl', key, 2)).toBe(form('pl', 2));
		expect(tpIn('pl', key, 5)).toBe(form('pl', 5));
		expect(tpIn('pl', key, 22)).toBe(form('pl', 22));
		expect(tpIn('pl', key, 25)).toBe(form('pl', 25));

		// Arabic: 0 = zero, 1 = one, 2 = two, 3 = few, 11 = many, 100 = other.
		expect(tpIn('ar', key, 0)).toBe(form('ar', 0));
		expect(tpIn('ar', key, 1)).toBe(form('ar', 1));
		expect(tpIn('ar', key, 2)).toBe(form('ar', 2));
		expect(tpIn('ar', key, 3)).toBe(form('ar', 3));
		expect(tpIn('ar', key, 11)).toBe(form('ar', 11));
		expect(tpIn('ar', key, 100)).toBe(form('ar', 100));

		// Hebrew: 1 = one, 2 = two, 3 = other.
		expect(tpIn('he', key, 1)).toBe(form('he', 1));
		expect(tpIn('he', key, 2)).toBe(form('he', 2));
		expect(tpIn('he', key, 3)).toBe(form('he', 3));

		// The console note carries two counts in two families: each selects on its own number, and
		// the pair is not one form reused (the defect the split exists to fix).
		const trace = (lang: (typeof LANGUAGES)[number], traceKey: string, count: number) => {
			const f = LOCALES[lang][traceKey as keyof (typeof LOCALES)[typeof lang]] as Record<string, string>;
			const category = new Intl.PluralRules(lang).select(count);
			return (f[category] ?? f.other!).replace('{count}', String(count));
		};
		for (const lang of LANGUAGES) {
			for (const n of [1, 2, 3, 5, 11, 22, 300]) {
				expect(tpIn(lang, 'console.trace.trimmed_shown', n)).toBe(
					trace(lang, 'console.trace.trimmed_shown', n),
				);
				expect(tpIn(lang, 'console.trace.trimmed_hidden', n)).toBe(
					trace(lang, 'console.trace.trimmed_hidden', n),
				);
			}
		}
		expect(tpIn('en', 'console.trace.trimmed_shown', 1)).toBe('Showing the last 1 event per bus');
		expect(tpIn('en', 'console.trace.trimmed_hidden', 1)).toBe('1 older not shown (');
		expect(tpIn('pl', 'console.trace.trimmed_shown', 2)).not.toBe(
			tpIn('pl', 'console.trace.trimmed_shown', 5),
		);
	});

	it('composes the trace note into the sentence the UI shows', () => {
		// The template joins these keys and the link text; the " (" that opens the parenthetical is
		// the hidden family's tail, so this composes the same string without a browser. (The e2e
		// canary runs locally only, so this is the CI-side guard for the whole sentence.)
		const sentence = (lang: (typeof LANGUAGES)[number], shown: number, hidden: number) =>
			`${tpIn(lang, 'console.trace.trimmed_shown', shown)}; ${tpIn(lang, 'console.trace.trimmed_hidden', hidden)}${tIn(lang, 'console.trace.open_case')}${tIn(lang, 'console.trace.trimmed_tail')}`;
		expect(sentence('en', 300, 50)).toBe(
			'Showing the last 300 events per bus; 50 older not shown (open the case for its full trace).',
		);
		expect(sentence('en', 1, 1)).toBe(
			'Showing the last 1 event per bus; 1 older not shown (open the case for its full trace).',
		);
		for (const lang of LANGUAGES) {
			expect(
				tpIn(lang, 'console.trace.trimmed_hidden', 5).endsWith('('),
				`${lang}: the hidden form opens the parenthetical`,
			).toBe(true);
		}
	});

	it('fills {count} and the caller placeholders in the selected form', () => {
		expect(tpIn('en', 'jobs.buses.claim_result', 1, { agent: 'Ada' })).toBe(
			'Took over 1 stuck entry for Ada.',
		);
		expect(tpIn('en', 'jobs.buses.claim_result', 3, { agent: 'Ada' })).toBe(
			'Took over 3 stuck entries for Ada.',
		);
	});

	it('has no manual plural hack and no ungoverned count-word string', () => {
		// The hack ban covers every locale, not just English: a translated "(s)" is the same defect.
		for (const [lang, messages] of Object.entries(LOCALES)) {
			for (const [key, value] of Object.entries(messages)) {
				const forms = typeof value === 'string' ? [value] : Object.values(value);
				for (const form of forms) {
					// "(s)"/"(es)" attached to a word is the plural hack; " (s)" after a space is a unit (seconds).
					// \p{L} with /u so a non-ASCII word (e.g. "créé(s)") cannot slip through.
					expect(form, `${lang}:${key} has an "(s)" hack`).not.toMatch(/[\p{L}]\((?:s|es)\)/u);
				}
			}
		}
		for (const [key, value] of Object.entries(en)) {
			if (typeof value === 'string' && COUNT_WORD.test(value)) {
				expect(
					COUNT_LABEL_ALLOW.has(key),
					`${key} must be a plural family (or allowlisted with a reason)`,
				).toBe(true);
			}
		}
		// Every allowlist entry must name a real key, carry a reason, and still match the rule: an
		// entry for a key that no longer trips it is stale and hides the next real violation.
		for (const [key, reason] of COUNT_LABEL_ALLOW) {
			const value = en[key as keyof typeof en];
			expect(typeof value, `${key} exists`).toBe('string');
			expect(reason.length, `${key} states a reason`).toBeGreaterThan(10);
			expect(COUNT_WORD.test(value as string), `${key} still matches the rule (drop a stale entry)`).toBe(
				true,
			);
		}
	});

	it('names every supported language in every locale', () => {
		for (const code of LANGUAGES) {
			for (const lang of LANGUAGES) {
				const name = LOCALES[lang][`ui.language.name.${code}` as keyof (typeof LOCALES)[typeof lang]];
				expect(typeof name, `${lang}: ui.language.name.${code}`).toBe('string');
				expect((name as string).trim(), `${lang}: ui.language.name.${code}`).not.toBe('');
			}
		}
	});

	it('renders a language name in the current UI language', () => {
		setLocale('en');
		expect(languageNameOf('pl')).toBe('Polish');
		expect(languageNameOf('xx')).toBe('English');
		setLocale('pl');
		expect(languageNameOf('en')).not.toBe('English');
		setLocale('en');
	});

	it('has an object for every supported language', () => {
		expect(Object.keys(LOCALES).sort()).toEqual(['ar', 'de', 'en', 'es', 'fr', 'he', 'nl', 'pl']);
	});
});
