// web/tests/unit/chat-looks.test.ts
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import LookSwitcher from '../../src/lib/chat/LookSwitcher.svelte';
import ChatShell from '../../src/lib/chat/shells/ChatShell.svelte';
import {
	DEFAULT_LOOK,
	LOOK_KEY,
	LOOKS,
	chatLines,
	formatTime,
	initials,
	loadLook,
	saveLook,
} from '../../src/lib/chat/looks';
import type { ChatEvent } from '../../src/lib/api/types';

const throwing = {
	getItem: () => {
		throw new Error('SecurityError');
	},
	setItem: () => {
		throw new Error('QuotaExceededError');
	},
};

beforeEach(() => localStorage.clear());
afterEach(cleanup);

describe('look storage', () => {
	it('defaults when nothing or junk is stored, and round-trips a saved look', () => {
		expect(loadLook()).toBe(DEFAULT_LOOK);
		localStorage.setItem(LOOK_KEY, 'msn');
		expect(loadLook()).toBe(DEFAULT_LOOK);
		saveLook('whatsapp');
		expect(localStorage.getItem(LOOK_KEY)).toBe('whatsapp');
		expect(loadLook()).toBe('whatsapp');
	});
	it('survives storage that throws on read and write', () => {
		expect(loadLook(throwing)).toBe(DEFAULT_LOOK);
		expect(() => saveLook('slack', throwing)).not.toThrow();
		expect(loadLook(null)).toBe(DEFAULT_LOOK);
	});
	it('names the looks generically', () => {
		expect(LOOKS.map(([, l]) => l)).toEqual(['Teams-style', 'Slack-style', 'WhatsApp-style']);
	});
});

describe('LookSwitcher', () => {
	it('marks the current look and persists a new pick', async () => {
		render(LookSwitcher, { look: 'teams' });
		const slack = screen.getByRole('button', { name: 'Slack-style' });
		expect(screen.getByRole('button', { name: 'Teams-style' }).getAttribute('aria-pressed')).toBe('true');
		expect(slack.getAttribute('aria-pressed')).toBe('false');
		await fireEvent.click(slack);
		expect(slack.getAttribute('aria-pressed')).toBe('true');
		expect(localStorage.getItem(LOOK_KEY)).toBe('slack');
		expect(loadLook()).toBe('slack');
	});
});

describe('chat helpers', () => {
	it('initials', () => {
		expect(initials('Anna de Vries')).toBe('AV');
		expect(initials('agent')).toBe('AG');
		expect(initials('  ')).toBe('?');
	});
	it('formatTime is empty for an unsent message', () => {
		expect(formatTime(null)).toBe('');
		expect(formatTime(Date.UTC(2026, 9, 18, 14, 37), 'en-US', 'UTC')).toBe('2:37 PM');
	});
	it('chatLines: stored customer messages are read once the agent answers; pending ones follow with their status', () => {
		const m = (role: ChatEvent['role'], text: string, at_ms: number): ChatEvent => ({
			conversation_id: 'c',
			role,
			text,
			at_ms,
		});
		const lines = chatLines(
			[m('customer', 'hi', 1), m('agent', 'hello', 2), m('customer', 'order?', 3)],
			[{ id: 1, text: 'urgent', status: 'queued', batch: null, after: 2 }],
		);
		expect(lines.map((l) => [l.role, l.status, l.at])).toEqual([
			['customer', 'read', 1],
			['agent', 'sent', 2],
			['customer', 'sent', 3],
			['customer', 'queued', null],
		]);
	});
	it('chatLines: streamed preview chunks coalesce into one preview, then give way to the final reply', () => {
		const m = (role: ChatEvent['role'], text: string, at_ms: number, case_id?: string): ChatEvent => ({
			conversation_id: 'c',
			role,
			text,
			at_ms,
			...(case_id ? { case_id } : {}),
		});
		const ack = m('agent', 'Checking this for you now.', 2, 'CASE-1');
		const deltas = [
			m('agent_delta', 'Conveyor ', 3, 'CASE-1'),
			m('agent_delta', 'is a game [1] ', 3, 'CASE-1'),
			m('agent_delta', 'of life.', 4, 'CASE-1'),
		];
		const streaming = chatLines([m('customer', 'What?', 1), ack, ...deltas], []);
		expect(streaming.map((l) => [l.role, l.text])).toEqual([
			['customer', 'What?'],
			['agent', 'Checking this for you now.'],
			['agent_delta', 'Conveyor is a game [1] of life.'],
		]);
		const final = m('agent', 'Conveyor is a game of life (https://example.test).', 5, 'CASE-1');
		const lines = chatLines([m('customer', 'What?', 1), ack, ...deltas, final], []);
		expect(lines.map((l) => [l.role, l.text])).toEqual([
			['customer', 'What?'],
			['agent', 'Checking this for you now.'],
			['agent', 'Conveyor is a game of life (https://example.test).'],
		]);
	});
	it('chatLines: message keys include case_id so same-text events for different cases stay distinct', () => {
		const m = (role: ChatEvent['role'], text: string, at_ms: number, case_id?: string): ChatEvent => ({
			conversation_id: 'c',
			role,
			text,
			at_ms,
			...(case_id ? { case_id } : {}),
		});
		const lines = chatLines(
			[m('agent', 'Checking this now.', 2, 'CASE-1'), m('agent', 'Checking this now.', 2, 'CASE-2')],
			[],
		);
		expect(lines).toHaveLength(2);
		expect(new Set(lines.map((l) => l.key)).size).toBe(2);
	});
});

describe('chat rendering with streamed previews', () => {
	it('shows the final composed answer once, not the raw preview chunks', () => {
		const m = (role: ChatEvent['role'], text: string, at_ms: number, case_id?: string): ChatEvent => ({
			conversation_id: 'c',
			role,
			text,
			at_ms,
			...(case_id ? { case_id } : {}),
		});
		const raw = [
			m('customer', 'What is Conveyor?', 1),
			m('agent', 'Checking this for you now.', 2, 'CASE-1'),
			m('agent_delta', 'Conveyor is a game [1].', 3, 'CASE-1'),
			m('agent', 'Conveyor is a game of life (https://example.test).', 4, 'CASE-1'),
		];
		const { container } = render(ChatShell, {
			look: 'teams',
			lines: chatLines(raw, []),
			typing: false,
			agentName: 'Care agent',
			lang: 'en',
			customerName: 'You',
			text: '',
			locked: false,
			onsend: () => {},
		});
		const texts = [...container.querySelectorAll('.tm-bubble .tm-txt')].map((el) => el.textContent);
		expect(texts).toEqual([
			'What is Conveyor?',
			'Checking this for you now.',
			'Conveyor is a game of life (https://example.test).',
		]);
		expect(container.textContent).not.toContain('game [1]');
	});
});
