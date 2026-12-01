// The delivery-item contract for the plural/language-name unit: every acceptance scenario carries a
// @verify tag and a Verify line naming an existing test, so the Gherkin and the suite cannot drift
// apart silently. Mirrors i18n-feature.test.ts for the previous unit.
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const WEB = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const FEATURE = join(WEB, 'tests', 'features', 'i18n-plurals.feature');

/** The scenarios of the feature file: their @verify tag, Verify comment and Given/When/Then lines. */
function scenarios(text: string): { tag?: string; verify?: string; steps: string[] }[] {
	const out: { tag?: string; verify?: string; steps: string[] }[] = [];
	let cur: { tag?: string; verify?: string; steps: string[] } | null = null;
	for (const raw of text.split('\n')) {
		const line = raw.trim();
		if (line.startsWith('@verify=')) cur = { tag: line.slice('@verify='.length), steps: [] };
		else if (cur && line.startsWith('# Verify:')) cur.verify = line.slice('# Verify:'.length).trim();
		else if (cur && /^(Given|When|Then|And) /.test(line)) cur.steps.push(line);
		else if (cur && line.startsWith('Scenario:')) out.push(cur);
	}
	return out;
}

describe('i18n plurals delivery item', () => {
	const text = readFileSync(FEATURE, 'utf8');

	it('parses as a feature with one @verify tag per scenario', () => {
		expect(text).toMatch(/^Feature: Counts and language names follow the tenant's language$/m);
		const list = scenarios(text);
		expect(list.map((s) => s.tag).sort()).toEqual([
			'i18n-plurals::all-locales',
			'i18n-plurals::catalog',
			'i18n-plurals::embedded-count',
			'i18n-plurals::english-default',
			'i18n-plurals::language-names',
			'i18n-plurals::live',
			'i18n-plurals::no-hacks',
			'i18n-plurals::rule-general',
			'i18n-plurals::selection',
			'i18n-plurals::two-counts',
		]);
		for (const s of list) expect(s.steps[0]).toMatch(/^Given /);
		for (const s of list) expect(s.steps.some((x) => /^Then /.test(x))).toBe(true);
	});

	it('names an existing test file in every Verify line', () => {
		for (const s of scenarios(text)) {
			expect(s.verify, `${s.tag} has a Verify line`).toBeTruthy();
			// "web/tests/unit/i18n.test.ts + web/tests/e2e/i18n.spec.ts" -> the first path.
			const path = s.verify!.split(/[\s(]+/)[0]!;
			expect(existsSync(join(WEB, '..', path)), `${s.tag}: ${path} exists`).toBe(true);
		}
	});
});
