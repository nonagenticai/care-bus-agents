import type { ChatEvent } from '$lib/api/types';

/** The conversation-log role of a streamed preview chunk (`carebus::chat::AGENT_DELTA`). */
export const AGENT_DELTA = 'agent_delta';

type Row = { ev: ChatEvent; dropped?: boolean };

/**
 * The conversation as the web surfaces should draw it.
 *
 * Streamed preview chunks (`agent_delta`) for one case collapse into a single preview bubble.
 * A chunk from a new tool call (`call_id` differs from the preview's call) replaces the
 * preview text, so a retried attempt never concatenates with the failed attempt. The preview
 * is dropped only when the case's final `agent` reply arrives: the published acknowledgement
 * (`ack: true`) that races ahead of a preview, an empty-text event, and every other role
 * leave live preview text intact. The final reply is the agent event marked `ack: false`; for
 * logs written before the marker existed, a non-empty non-ack agent event after the case's
 * first agent event or after a preview is final. Non-streamed replies and all other roles pass
 * through unchanged.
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
			if (existing) {
				if (
					m.call_id !== undefined &&
					existing.ev.call_id !== undefined &&
					m.call_id !== existing.ev.call_id
				) {
					existing.ev = { ...m };
				} else {
					existing.ev = { ...existing.ev, text: existing.ev.text + m.text };
				}
			} else {
				const row: Row = { ev: { ...m } };
				previews.set(c, row);
				rows.push(row);
			}
			continue;
		}
		if (m.role === 'agent' && m.case_id) {
			const c = m.case_id;
			const preview = previews.get(c);
			const isAck = m.ack === true;
			const hasText = m.text.trim().length > 0;
			const final = !isAck && hasText && (m.ack === false || preview !== undefined || seenAgent.has(c));
			if (final) {
				if (preview) {
					preview.dropped = true;
					previews.delete(c);
				}
				finalized.add(c);
			}
			seenAgent.add(c);
		}
		rows.push({ ev: m });
	}
	return rows.filter((r) => !r.dropped).map((r) => r.ev);
}
