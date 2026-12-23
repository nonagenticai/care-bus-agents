// The console chat log renders a speaker label inside each bubble: agent messages and streamed previews show
// the interaction-agent name, a person's handover shows the human label, and a customer message is unlabeled.
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Api } from '../../src/lib/api/client';
import { app } from '../../src/lib/app.svelte';
import { session } from '../../src/lib/auth/session.svelte';
import { CONVERSATION_KEY } from '../../src/lib/console/outbox';
import { t } from '../../src/lib/i18n/locale.svelte';
import { meAs } from './me';
import ConsolePage from '../../src/routes/console/+page.svelte';

vi.mock('../../src/lib/api/sse', () => ({
	EventFeed: class {
		start() {}
		stop() {}
	},
}));

vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/console') } }));
vi.mock('$app/navigation', () => ({ goto: async () => {} }));

const messages = [
	{ conversation_id: 'c1', role: 'customer', text: 'Where is my order?', at_ms: 1 },
	{ conversation_id: 'c1', role: 'agent', text: 'Checking this for you now.', at_ms: 2, ack: true },
	{
		conversation_id: 'c1',
		role: 'agent_delta',
		text: 'It ships today.',
		at_ms: 3,
		case_id: 'CASE-1',
		call_id: 'CASE-1:0:faq:1',
	},
	{ conversation_id: 'c1', role: 'human', text: 'Hi, George here.', at_ms: 4, case_id: 'CASE-1' },
	{ conversation_id: 'c1', role: 'system', text: 'case closed', at_ms: 5 },
];

const api = {
	conversation: vi.fn(async () => ({
		conversation_id: 'c1',
		customer_id: 'C-1',
		language: 'en',
		messages,
		case_ids: [],
	})),
	startConversation: vi.fn(async () => ({
		conversation_id: 'c1',
		customer_id: 'C-1',
		customer_name: 'Cust',
		customer_tier: null,
		language: 'en',
	})),
	jobSettings: vi.fn(async () => ({ effective: { starters: '', demo_customer: null } })),
	agents: vi.fn(async () => ({ items: [] })),
	eventsUrl: vi.fn(() => '/api/events'),
	scopeHeaders: vi.fn(() => ({})),
	case: vi.fn(async () => ({})),
	demoRecord: vi.fn(async () => ({})),
};

beforeEach(() => {
	sessionStorage.clear();
	sessionStorage.setItem(CONVERSATION_KEY, 'c1');
	app.api = api as unknown as Api;
	session.set({ sub: 'u1', name: 'A' }, meAs('tenant_user'));
});

afterEach(() => {
	cleanup();
	app.api = null;
	session.set(null, null);
});

describe('console chat bubbles', () => {
	it('labels agent messages and previews with the agent name, humans with the human label, customers unlabeled', async () => {
		const { container } = render(ConsolePage);
		await screen.findByText('It ships today.');
		await screen.findByText('case closed');

		const bubbles = [...container.querySelectorAll('.bub')];
		expect(bubbles.map((b) => b.querySelector('.bwho')?.textContent ?? null)).toEqual([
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
		// The bubble text, the system note (outside the bubbles) and the published-case notes stay intact.
		expect(bubbles[0]?.querySelector('.txt')?.textContent?.trim()).toBe('Where is my order?');
		expect(container.querySelector('.note:not(.cust)')?.textContent?.trim()).toBe('case closed');
		expect(container.querySelectorAll('.note.cust')).toHaveLength(2);
	});
});
