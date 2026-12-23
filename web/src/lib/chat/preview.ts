import type { ChatEvent } from '$lib/api/types';

/** The conversation-log role of a streamed preview chunk (`carebus::chat::AGENT_DELTA`). */
export const AGENT_DELTA = 'agent_delta';

type Row = { ev: ChatEvent; dropped?: boolean };

/**
 * The conversation as the web surfaces should draw it. Streamed preview chunks (`agent_delta`) for
 * one case collapse into a single preview bubble, and that bubble is dropped once the case's final
 * `agent` reply arrives: the composed reply is authoritative. A case's first `agent` event is the
 * published acknowledgement; the next one (or the one after any preview) is final. Non-streamed
 * replies and all other roles pass through unchanged.
 */
export function visibleChat(chat: ChatEvent[]): ChatEvent[] {
	const rows: Row[] = [];
	const previews = new Map<string, Row>();
	const seenAgent = new Set<string>();
	const finalized = new Set<string>();
	for (const m of chat) {
		if (m.role === AGENT_DELTA) {
			const c = m.case_id;
			if (!c) {
				rows.push({ ev: m });
				continue;
			}
			if (finalized.has(c)) continue;
			const existing = previews.get(c);
			if (existing) existing.ev = { ...existing.ev, text: existing.ev.text + m.text };
			else {
				const row: Row = { ev: { ...m } };
				previews.set(c, row);
				rows.push(row);
			}
			continue;
		}
		if (m.role === 'agent' && m.case_id) {
			const c = m.case_id;
			const preview = previews.get(c);
			const final = preview !== undefined || seenAgent.has(c);
			if (preview) {
				preview.dropped = true;
				previews.delete(c);
			}
			if (final) finalized.add(c);
			seenAgent.add(c);
		}
		rows.push({ ev: m });
	}
	return rows.filter((r) => !r.dropped).map((r) => r.ev);
}
