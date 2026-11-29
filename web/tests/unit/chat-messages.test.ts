// web/tests/unit/chat-messages.test.ts
import { describe, expect, it } from 'vitest';
import { LANGUAGES } from '../../src/lib/languages';
import { CHAT_LANGUAGES, CHAT_MESSAGES, chatLanguage, t, type ChatKey } from '../../src/lib/chat/messages';

/** Each distinct `{placeholder}` in a template, sorted so word order does not matter. */
function placeholders(text: string): string[] {
	return [...new Set(text.match(/\{[a-z_]+}/gi) ?? [])].sort();
}

describe('Customer chat chrome', () => {
	it('the_chat_chrome_is_complete_in_every_language', () => {
		const english = CHAT_MESSAGES.en;
		const keys = Object.keys(english).sort();

		expect([...CHAT_LANGUAGES].sort()).toEqual([...LANGUAGES].sort());

		for (const language of CHAT_LANGUAGES) {
			const catalog = CHAT_MESSAGES[language];
			expect(Object.keys(catalog).sort(), language).toEqual(keys);

			for (const key of keys as ChatKey[]) {
				expect(catalog[key].trim(), `${language}/${key}`).not.toBe('');
				expect(placeholders(catalog[key]), `${language}/${key}`).toEqual(placeholders(english[key]));
			}
		}

		expect(chatLanguage('de-DE')).toBe('de');
		expect(chatLanguage('xx')).toBe('en');
		expect(CHAT_MESSAGES.pl.title).not.toBe(english.title);
	});

	it('t substitutes in one pass and never re-expands the inserted text', () => {
		expect(t('en', 'subtitle', { name: '{status}', look: 'Teams-style', status: 'connected' })).toBe(
			'Chat as a customer{status} in a Teams-style look. Live feed: connected',
		);
		expect(t('de-DE', 'name_suffix', { name: 'Anna' })).toBe(' (Anna)');
		expect(t('pl', 'notice_not_sent', { error: 'timeout' })).toBe('Nie wysłano: timeout');
	});
});
