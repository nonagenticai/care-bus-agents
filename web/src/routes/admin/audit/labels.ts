import type { AuditRow } from '$lib/api/types';
import { tIn, type StringKey } from '$lib/i18n/messages';

/** A translator: `t` from the locale, or the English catalog for tests and non-UI callers. */
export type Translate = (key: StringKey, vars?: Record<string, string | number>) => string;

const english: Translate = (key, vars) => tIn('en', key, vars);

/** Known actor types: the API value and the catalog key of its label. */
export const ACTOR_TYPES: [string, StringKey][] = [
	['human', 'admin.audit.actor.human'],
	['ai_agent', 'admin.audit.actor.ai_agent'],
	['system', 'admin.audit.actor.system'],
];
/** Known resource types: the API value and the catalog key of its label. */
export const RESOURCE_TYPES: [string, StringKey][] = [
	['procedure', 'admin.audit.resource.procedure'],
	['tool', 'admin.audit.resource.tool'],
	['connector', 'admin.audit.resource.connector'],
	['model_route', 'admin.audit.resource.model_route'],
	['stream', 'admin.audit.resource.stream'],
	['dead_letter', 'admin.audit.resource.dead_letter'],
	['ontology_entity', 'admin.audit.resource.ontology_entity'],
	['demo', 'admin.audit.resource.demo'],
];
const find = (list: [string, StringKey][], k: string) => list.find(([x]) => x === k)?.[1] ?? null;
/** The label of `k`: the catalog's, else the raw value with underscores as spaces (as it always was). */
const labelOf = (list: [string, StringKey][], k: string, tr: Translate) => {
	const key = find(list, k);
	return key ? tr(key) : k.replaceAll('_', ' ');
};
/** The catalog key of an actor type, or null for a value the catalog does not name. */
export const actorTypeKey = (t: string) => find(ACTOR_TYPES, t);
/** The catalog key of a resource type, or null for a value the catalog does not name. */
export const resourceTypeKey = (t: string) => find(RESOURCE_TYPES, t);
/** English text, kept for callers that render without the locale (tests read these). */
export const actorTypeLabel = (t: string) => labelOf(ACTOR_TYPES, t, english);
export const resourceTypeLabel = (t: string) => labelOf(RESOURCE_TYPES, t, english);

/** Summary rows for the drawer: every audit_logs column except `details`, which renders as JSON below. */
export function auditSummary(r: AuditRow, tr: Translate = english): [string, string][] {
	return [
		[
			tr('admin.audit.col.when'),
			r.timestamp.replace('T', ' ').slice(0, 19) + (r.timestamp.endsWith('Z') ? ' UTC' : ''),
		],
		[tr('admin.audit.col.actor'), `${labelOf(ACTOR_TYPES, r.actor_type, tr)} · ${r.actor_id}`],
		[tr('admin.audit.col.action'), r.action_type],
		[tr('admin.audit.col.resource'), `${labelOf(RESOURCE_TYPES, r.resource_type, tr)} · ${r.resource_id}`],
		[
			tr('admin.audit.col.status'),
			r.status === 'success' ? tr('admin.audit.status.success') : tr('admin.audit.status.failure'),
		],
		[tr('admin.audit.summary.request_id'), r.request_id ?? '—'],
		[tr('admin.audit.summary.ip'), r.ip_address ?? '—'],
	];
}
