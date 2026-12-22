// Render coverage for the extracted shared UI primitives and chat-shell components: their markup, classes,
// accessible names, i18n text and callbacks stay pinned while the duplication cleanup reuses them.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Api } from '../../src/lib/api/client';
import type { BusEvent, Source } from '../../src/lib/api/types';
import { app } from '../../src/lib/app.svelte';
import { session } from '../../src/lib/auth/session.svelte';
import type { ChatLine } from '../../src/lib/chat/looks';
import ChatShell from '../../src/lib/chat/shells/ChatShell.svelte';
import MessageText from '../../src/lib/chat/shells/MessageText.svelte';
import ShellStatus from '../../src/lib/chat/shells/ShellStatus.svelte';
import EventLinks from '../../src/lib/console/EventLinks.svelte';
import EventSummary from '../../src/lib/console/EventSummary.svelte';
import ConfirmDeleteActions from '../../src/lib/ui/ConfirmDeleteActions.svelte';
import ConfirmDeleteCallout from '../../src/lib/ui/ConfirmDeleteCallout.svelte';
import KnowledgeSourcesLink from '../../src/lib/ui/KnowledgeSourcesLink.svelte';
import LoadMoreButton from '../../src/lib/ui/LoadMoreButton.svelte';
import Loading from '../../src/lib/ui/Loading.svelte';
import PageHead from '../../src/lib/ui/PageHead.svelte';
import TextButton from '../../src/lib/ui/TextButton.svelte';
import KnowledgePage from '../../src/routes/admin/jobs/[job]/knowledge/+page.svelte';
import FormFooter from '../../src/routes/admin/jobs/[job]/refinements/FormFooter.svelte';
import { meAs } from './me';

afterEach(() => {
	cleanup();
	app.api = null;
	session.set(null, null);
});

function busEvent(topic: string, payload: unknown, procedure?: string): BusEvent {
	return {
		stream: 'bus:worker:orders:demo',
		entry_id: '1700000000000-0',
		envelope: {
			id: 'ev-7',
			topic,
			from: 'orchestrator',
			correlation_id: 'CASE-77',
			published_at_ms: 1700000000000,
			tenant_id: 'aaaaaaaa-0000-4000-8000-000000000077',
			job: 'customer_care_agent',
			payload,
			procedure,
		},
		consumer_group: null,
		acked: null,
	};
}

const transcript: ChatLine[] = [
	{
		key: 'c1',
		role: 'customer',
		text: 'Where is my order?',
		at: Date.UTC(2026, 11, 22, 9, 30),
		status: 'read',
	},
	{
		key: 'a1',
		role: 'agent',
		text: 'Checking now.',
		at: Date.UTC(2026, 11, 22, 9, 31),
		status: 'sent',
	},
];

function shellProps(look: 'slack' | 'teams' | 'whatsapp', typing = false) {
	return {
		look,
		lines: transcript,
		typing,
		agentName: 'Ava',
		lang: 'en' as const,
		customerName: 'Anna',
		text: '',
		locked: false,
		onsend: vi.fn(),
	};
}

describe('shared UI primitives', () => {
	it('PageHead shows the title and directional subtitle', () => {
		const { container } = render(PageHead, {
			title: 'Refinements',
			sub: 'Edit overlays and settings',
			subDir: 'auto',
		});
		expect(container.querySelector('header.page-head h1')?.textContent).toBe('Refinements');
		const sub = screen.getByText('Edit overlays and settings');
		expect(sub.tagName).toBe('P');
		expect(sub.getAttribute('dir')).toBe('auto');
	});

	it('Loading defaults to muted and accepts a caller class', () => {
		const first = render(Loading);
		expect(screen.getByText('Loading…').className).toBe('muted');
		first.unmount();
		const second = render(Loading, { cls: 'muted pad-12' });
		expect(second.container.querySelector('p.muted.pad-12')?.textContent).toBe('Loading…');
	});

	it('ConfirmDeleteCallout labels the alertdialog and wires confirm and cancel', async () => {
		const onconfirm = vi.fn();
		const oncancel = vi.fn();
		render(ConfirmDeleteCallout, {
			ariaLabel: 'Delete knowledge store?',
			title: 'Delete store?',
			body: 'Sources stay attached to the job.',
			confirmLabel: 'Delete store',
			onconfirm,
			oncancel,
		});
		const dialog = screen.getByRole('alertdialog', { name: 'Delete knowledge store?' });
		expect(dialog.querySelector('strong')?.getAttribute('dir')).toBe('auto');
		expect(dialog.textContent).toContain('Sources stay attached to the job.');
		await fireEvent.click(screen.getByRole('button', { name: 'Delete store' }));
		await fireEvent.click(screen.getByRole('button', { name: 'Keep it' }));
		expect(onconfirm).toHaveBeenCalledTimes(1);
		expect(oncancel).toHaveBeenCalledTimes(1);
	});

	it('ConfirmDeleteActions honours a custom cancel label', async () => {
		const confirm = vi.fn();
		const cancel = vi.fn();
		render(ConfirmDeleteActions, {
			confirmLabel: 'Cancel run',
			cancelLabel: 'Keep running',
			onconfirm: confirm,
			oncancel: cancel,
		});
		const buttons = screen.getAllByRole('button');
		expect(buttons.map((b) => b.textContent?.trim())).toEqual(['Cancel run', 'Keep running']);
		for (const button of buttons) expect(button.className).toBe('btn sm');
		await fireEvent.click(buttons[0]!);
		await fireEvent.click(buttons[1]!);
		expect(confirm).toHaveBeenCalledOnce();
		expect(cancel).toHaveBeenCalledOnce();
	});

	it('FormFooter reports errors and disables save until they are fixed', () => {
		render(FormFooter, {
			saving: false,
			dirty: true,
			errors: ['Name is required'],
			oncancel: vi.fn(),
		});
		const alert = screen.getByRole('alert');
		expect(alert.classList.contains('callout')).toBe(true);
		expect(alert.classList.contains('err')).toBe(true);
		expect(alert.textContent).toContain('Fix these first');
		expect(alert.textContent).toContain('Name is required');
		const save = screen.getByRole('button', { name: 'Save my version' });
		expect(save.hasAttribute('disabled')).toBe(true);
	});

	it('FormFooter shows the saving label and calls oncancel from its cancel button', async () => {
		let cancelled = 0;
		render(FormFooter, {
			saving: true,
			dirty: false,
			errors: [],
			oncancel: () => {
				cancelled++;
			},
		});
		expect(screen.getByRole('button', { name: 'Saving…' }).hasAttribute('disabled')).toBe(true);
		const cancel = screen.getByRole('button', { name: 'Cancel' });
		expect(cancel.className).toBe('btn');
		expect(cancel.getAttribute('type')).toBe('button');
		await fireEvent.click(cancel);
		expect(cancelled).toBe(1);
	});

	it('LoadMoreButton calls onclick and shows its loading state at the right size', async () => {
		const load = vi.fn();
		const first = render(LoadMoreButton, {
			loading: false,
			onclick: load,
			label: 'Load more cases',
			small: true,
		});
		const button = screen.getByRole('button', { name: 'Load more cases' });
		expect(button.className).toBe('btn sm');
		expect(button.getAttribute('type')).toBe('button');
		await fireEvent.click(button);
		expect(load).toHaveBeenCalledOnce();
		first.unmount();

		const second = render(LoadMoreButton, { loading: true, onclick: load, label: 'Load more cases' });
		const busy = screen.getByRole('button', { name: 'Loading…' });
		expect(busy.className).toBe('btn');
		expect(busy.hasAttribute('disabled')).toBe(true);
		expect(second.container.querySelector('button.btn')?.textContent).toBe('Loading…');
	});

	it('KnowledgeSourcesLink points at the job knowledge page', () => {
		render(KnowledgeSourcesLink, { job: 'customer care' });
		const link = screen.getByRole('link', { name: 'Sources' });
		expect(link.getAttribute('href')).toBe('/admin/jobs/customer%20care/knowledge');
		expect(link.className).toBe('btn');
	});

	it('TextButton applies its class, type, label and click handler', async () => {
		const click = vi.fn();
		const first = render(TextButton, {
			label: 'Discard draft',
			onclick: click,
			cls: 'btn sm',
			type: 'button',
		});
		const button = screen.getByRole('button', { name: 'Discard draft' });
		expect(button.className).toBe('btn sm');
		expect(button.getAttribute('type')).toBe('button');
		await fireEvent.click(button);
		expect(click).toHaveBeenCalledOnce();
		first.unmount();

		render(TextButton, { label: 'Keep', onclick: click });
		const defaults = screen.getByRole('button', { name: 'Keep' });
		expect(defaults.className).toBe('btn');
		expect(defaults.getAttribute('type')).toBe('button');
	});
});

describe('knowledge sources clear-search TextButton', () => {
	it('renders the clear-search button as a TextButton and clears the filter', async () => {
		session.set({ sub: 'u1', name: 'A' }, meAs('tenant_user'));
		const source: Source = {
			id: 'src-1',
			name: 'Refunds FAQ',
			type: 'website',
			config: {},
			mapping: [],
			target_store_id: 'store-1',
			schedule: null,
			enabled: true,
			has_credentials: false,
			created_at: '2026-12-22T09:00:00Z',
			updated_at: '2026-12-22T09:00:00Z',
			updated_by: 'u1',
			last_run: null,
		};
		const sources = vi.fn(async (opts: { q?: string } = {}) => ({
			items: opts.q ? [] : [source],
			next: null,
		}));
		app.api = {
			sources,
			stores: vi.fn(async () => ({ items: [], next: null })),
			entities: vi.fn(async () => ({ items: [], next: null })),
		} as unknown as Api;
		render(KnowledgePage);
		expect(await screen.findByRole('button', { name: 'Refunds FAQ' })).toBeTruthy();
		await fireEvent.input(screen.getByLabelText('Search sources'), { target: { value: 'missing' } });
		const clear = await screen.findByRole('button', { name: 'Clear search' }, { timeout: 2000 });
		expect(clear.className).toBe('btn');
		expect(clear.getAttribute('type')).toBe('button');
		expect(screen.getByText('No sources match this filter.')).toBeTruthy();
		expect(sources).toHaveBeenCalledWith(expect.objectContaining({ q: 'missing' }));
		await fireEvent.click(clear);
		await waitFor(() => expect(sources.mock.calls.at(-1)?.[0]?.q).toBeUndefined());
		expect(await screen.findByRole('button', { name: 'Refunds FAQ' })).toBeTruthy();
	});
});

describe('console event primitives', () => {
	it('EventSummary shows the plain sentence above the technical summary', () => {
		const event = busEvent(
			'logistics.delivery-status.tool.call',
			{
				mcp_tool: 'orders_get',
				arguments: { order_id: 'ORD-7' },
				work: { action: 'get_order', case_id: 'CASE-77' },
			},
			'returns@2',
		);
		const { container } = render(EventSummary, {
			event,
			noSummaryKey: 'console.inspector.no_summary',
			dir: 'auto',
		});
		const plain = container.querySelector('p.plain');
		expect(plain?.getAttribute('dir')).toBe('auto');
		expect(plain?.textContent?.trim()).toBe('Calling enterprise tool orders_get.');
		expect(container.querySelectorAll('p')).toHaveLength(2);
		expect(container.textContent).toContain('orders_get(order_id=ORD-7)');
	});

	it('EventSummary falls back to the no-summary key for an unknown topic', () => {
		const event = busEvent('logistics.delivery-status.unmapped.event', {});
		const { container } = render(EventSummary, {
			event,
			noSummaryKey: 'console.inspector.no_summary',
		});
		expect(container.querySelector('p.plain')?.textContent?.trim()).toBe(
			'No plain-language summary for this topic.',
		);
		expect(container.querySelectorAll('p')).toHaveLength(1);
	});

	it('EventLinks lists each link with its kind prefix and direction', () => {
		const { container } = render(EventLinks, {
			found: [
				{ kind: 'case', label: 'CASE-77', href: '/admin/cases?case=CASE-77' },
				{ kind: 'tool', label: 'orders_get', href: '/admin/tools' },
			],
			emptyKey: 'console.inspector.no_links',
			cls: 'ilinks',
			dir: 'auto',
		});
		const box = container.querySelector('.ilinks');
		expect(box?.tagName).toBe('DIV');
		const anchors = [...(box?.querySelectorAll('a') ?? [])];
		expect(anchors.map((a) => [a.textContent, a.getAttribute('href'), a.getAttribute('dir')])).toEqual([
			['case: CASE-77', '/admin/cases?case=CASE-77', 'auto'],
			['tool: orders_get', '/admin/tools', 'auto'],
		]);
	});

	it('EventLinks renders the translated empty state with emptyCls', () => {
		const { container } = render(EventLinks, {
			found: [],
			emptyKey: 'console.inspector.no_links',
			cls: 'ilinks',
			emptyCls: 'muted',
		});
		expect(container.querySelector('.ilinks')).toBeNull();
		expect(container.querySelector('p.muted')?.textContent?.trim()).toBe(
			'This event names no case, tool or procedure.',
		);
	});
});

describe('chat shell primitives', () => {
	it('MessageText renders a dir=auto body with the caller class', () => {
		const { container } = render(MessageText, { text: 'Line one\nLine two', cls: 'sk-text' });
		const body = container.querySelector('div.sk-text');
		expect(body?.getAttribute('dir')).toBe('auto');
		expect(body?.textContent).toBe('Line one\nLine two');
	});

	it('ShellStatus announces typing text only while typing', () => {
		const typing = render(ShellStatus, { typing: true, agentName: 'Ava', lang: 'en', cls: 'sk-sr' });
		const bar = screen.getByRole('status');
		expect(bar.className).toBe('sk-sr');
		expect(bar.textContent).toBe('Ava is typing…');
		typing.unmount();
		render(ShellStatus, { typing: false, agentName: 'Ava', lang: 'en' });
		expect(screen.getByRole('status').textContent).toBe('');
	});

	it('ChatShell renders the slack look with message text, typing and send button', () => {
		const { container } = render(ChatShell, shellProps('slack', true));
		expect(container.querySelector('.sk-host')?.getAttribute('data-look')).toBe('slack');
		expect(screen.getByRole('log').getAttribute('aria-live')).toBe('polite');
		const messages = screen.getAllByTestId('chat-message');
		expect(messages.map((m) => m.getAttribute('data-role'))).toEqual(['customer', 'agent']);
		expect([...container.querySelectorAll('.sk-text')].map((el) => el.textContent)).toEqual([
			'Where is my order?',
			'Checking now.',
		]);
		expect(screen.getByTestId('chat-typing')).toBeTruthy();
		expect(container.querySelector('.sk-sr')?.textContent?.trim()).toBe('Ava is typing…');
		expect(screen.getByRole('button', { name: 'Send' }).className).toBe('sk-send');
	});

	it('ChatShell renders the teams look idle without a typing row', () => {
		const { container } = render(ChatShell, shellProps('teams', false));
		expect(container.querySelector('.tm-host')?.getAttribute('data-look')).toBe('teams');
		expect(container.querySelector('.tm-head-name')?.textContent?.trim()).toBe('Ava');
		expect(container.querySelector('.tm-head-sub')?.textContent?.trim()).toBe('Customer care · available');
		expect([...container.querySelectorAll('.tm-bubble .tm-txt')].map((el) => el.textContent)).toEqual([
			'Where is my order?',
			'Checking now.',
		]);
		expect(screen.queryByTestId('chat-typing')).toBeNull();
		expect(container.querySelector('.tm-sr')?.textContent).toBe('');
		expect(screen.getByRole('button', { name: 'Send' }).className).toBe('tm-send');
	});

	it('ChatShell renders the whatsapp look with banner, read ticks and message text', () => {
		const { container } = render(ChatShell, shellProps('whatsapp', true));
		expect(container.querySelector('.wa-host')?.getAttribute('data-look')).toBe('whatsapp');
		expect(container.querySelector('.wa-banner')?.textContent).toContain(
			"Replies come from the care team's agents",
		);
		const bodies = [...container.querySelectorAll('.wa-bubble .wa-txt')];
		expect(bodies.map((el) => el.getAttribute('dir'))).toEqual(['auto', 'auto']);
		expect(bodies.map((el) => el.textContent)).toEqual(['Where is my order?', 'Checking now.']);
		const ticks = screen.getByTestId('chat-ticks');
		expect(ticks.getAttribute('data-state')).toBe('read');
		expect(ticks.getAttribute('aria-label')).toBe('Read');
		expect(screen.getByTestId('chat-typing')).toBeTruthy();
		expect(screen.getByRole('button', { name: 'Send' }).className).toBe('wa-send');
	});
});
