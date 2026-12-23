// The console chat log renders a speaker label inside each bubble: agent messages and streamed previews show
// the interaction-agent name, a person's handover shows the human label, and a customer message is unlabeled.
import { cleanup, render } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { ChatEvent } from '../../src/lib/api/types';
import { t } from '../../src/lib/i18n/locale.svelte';
import ChatBubbles from '../../src/routes/console/ChatBubbles.svelte';

afterEach(cleanup);

const msg = (role: ChatEvent['role'], text: string, at_ms: number, case_id?: string): ChatEvent => ({
	conversation_id: 'c1',
	role,
	text,
	at_ms,
	...(case_id ? { case_id } : {}),
});

describe('console chat bubbles', () => {
	it('labels agent messages and previews with the agent name, humans with the human label, customers unlabeled', () => {
		const { container } = render(ChatBubbles, {
			messages: [
				msg('customer', 'Where is my order?', 1),
				msg('agent', 'Checking this for you now.', 2, 'CASE-1'),
				msg('agent_delta', 'It ships today.', 3, 'CASE-1'),
				msg('human', 'Hi, George here.', 4),
				msg('system', 'case closed', 5),
			],
		});

		const bubbles = [...container.querySelectorAll('.bub')];
		expect(bubbles).toHaveLength(4);
		const who = bubbles.map((b) => b.querySelector('.bwho')?.textContent ?? null);
		expect(who).toEqual([
			null, // customer: no speaker label
			t('console.chat.agent_name'),
			t('console.chat.agent_name'),
			t('admin.audit.actor.human'),
		]);
		const classes = bubbles.map((b) => [...b.classList]);
		expect(classes).toEqual([
			['bub', 'user'],
			['bub', 'agent'],
			['bub', 'agent'],
			['bub', 'agent'],
		]);

		// A system note renders outside the bubbles, and a published case note follows its bubble.
		expect(container.querySelector('.bub .txt')?.textContent?.trim()).toBe('Where is my order?');
		expect(container.querySelector('.note:not(.cust)')?.textContent?.trim()).toBe('case closed');
		expect(container.querySelectorAll('.note.cust')).toHaveLength(2);
	});
});
