// The delivery-item contract for the admin i18n unit: every acceptance scenario carries a
// @verify tag and a Verify line naming an existing test, so the Gherkin and the suite cannot
// drift apart silently.
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const WEB = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const FEATURE = join(WEB, 'tests', 'features', 'admin-i18n.feature');

/** The scenarios of the feature file: their @verify tag, Verify comment and Given/When/Then lines. */
function scenarios(text: string): { tag?: string; verify?: string; steps: string[] }[] {
	const out: { tag?: string; verify?: string; steps: string[] }[] = [];
	let cur: { tag?: string; verify?: string; steps: string[] } | null = null;
	for (const raw of text.split('\n')) {
		const line = raw.trim();
		if (line.startsWith('@verify=')) cur = { tag: line.slice('@verify='.length), steps: [] };
		else if (cur && line.startsWith('# Verify:')) cur.verify = line.slice('# Verify:'.length).trim();
		else if (cur && /^(Given|When|Then|And|But) /.test(line)) cur.steps.push(line);
		else if (cur && line.startsWith('Scenario:')) out.push(cur);
	}
	return out;
}

describe('admin-i18n delivery item', () => {
	const text = readFileSync(FEATURE, 'utf8');

	it('parses as a feature with one @verify tag per scenario', () => {
		expect(text).toMatch(/^Feature: The Admin and operator UI follows the tenant's language$/m);
		const list = scenarios(text);
		expect(list.map((s) => s.tag).sort()).toEqual([
			'i18n::catalog-complete',
			'i18n::english-default',
			'i18n::live-tenant-switch',
			'i18n::no-unwrapped-literals',
			'i18n::polish-tenant',
			'i18n::rtl-arabic',
		]);
		for (const s of list) expect(s.steps[0]).toMatch(/^Given /);
		for (const s of list) expect(s.steps.some((x) => /^Then /.test(x))).toBe(true);
	});

	it('names an existing test file in every Verify line', () => {
		for (const s of scenarios(text)) {
			expect(s.verify, `${s.tag} has a Verify line`).toBeTruthy();
			// "web/tests/unit/i18n.test.ts + node web/scripts/i18n-keys.mjs" -> the first path.
			const path = s.verify!.split(/[\s(]+/)[0]!;
			expect(existsSync(join(WEB, '..', path)), `${s.tag}: ${path} exists`).toBe(true);
		}
	});
});
