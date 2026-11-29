// web/tests/unit/starters.test.ts
import { describe, expect, it } from 'vitest';
import { MAX_STARTERS, MAX_STARTER_CHARS, parseStarters } from '../../src/lib/console/starters';

describe('parseStarters', () => {
	it('reads one prompt per line, trimming blanks and duplicates', () => {
		expect(parseStarters('Where is my airfryer?\n\n  I want a refund  \r\nWhere is my airfryer?\n')).toEqual([
			'Where is my airfryer?',
			'I want a refund',
		]);
	});

	it('offers nothing when the job configures nothing', () => {
		expect(parseStarters('')).toEqual([]);
		expect(parseStarters('   \n\n')).toEqual([]);
		expect(parseStarters(null)).toEqual([]);
		expect(parseStarters(undefined)).toEqual([]);
	});

	it('bounds the list and each prompt', () => {
		const many = Array.from({ length: MAX_STARTERS + 3 }, (_, i) => `prompt ${i}`).join('\n');
		expect(parseStarters(many)).toHaveLength(MAX_STARTERS);
		const long = 'x'.repeat(MAX_STARTER_CHARS + 50);
		expect(parseStarters(long)).toEqual(['x'.repeat(MAX_STARTER_CHARS)]);
	});
});
