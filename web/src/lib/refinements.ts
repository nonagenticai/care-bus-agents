import type {
	ContextSpaceInput,
	KnowledgeStoreInput,
	RefinableObject,
	RefinementOp,
	ReleaseConflict,
	StoreNode,
} from './api/types';
import { tIn, type StringKey } from '$lib/i18n/messages';

/**
 * A translator: the locale's `t`, or the English catalog. Every display helper takes one and defaults
 * to English, so a caller that does not care about the locale (tests, non-UI code) gets today's text.
 */
export type Translate = (key: StringKey, vars?: Record<string, string | number>) => string;
const english: Translate = (key, vars) => tIn('en', key, vars);

/**
 * Base vs tenant, side by side (W3 plan 14). Each overlay object is listed twice by carebus-api: `?layer=base` (the
 * job's current release) and `?layer=tenant` (this tenant's rows, tombstones included). A row pairs the two by
 * natural key (refine.rs `ObjectKind::key_columns`).
 */

/** The objects the side-by-side page shows, with their natural key columns. */
export const KEY_COLUMNS = {
	connector: ['id'],
	context_space: ['key'],
	knowledge_store: ['key'],
	ontology_entity: ['name'],
	ontology_relation: ['subject', 'predicate', 'object'],
} as const satisfies Partial<Record<RefinableObject, readonly string[]>>;
export type SideObject = keyof typeof KEY_COLUMNS;

/** `base` = release only; `override` = tenant row over a base row; `extension` = tenant only; `tombstone` = hidden. */
export type RowState = 'base' | 'override' | 'extension' | 'tombstone';
export type FieldDiff = { field: string; base: string; tenant: string };
type Item = Record<string, unknown>;
export type SideRow<T extends Item = Item> = {
	object: SideObject;
	key: Record<string, string>;
	keyText: string;
	base: T | null;
	tenant: T | null;
	state: RowState;
	diff: FieldDiff[];
	conflict: ReleaseConflict | null;
};

/** Not configuration: provenance flags, observations and bookkeeping columns. */
export const IGNORED_FIELDS = new Set([
	'origin',
	'overridden',
	'hidden',
	'shadowed',
	'health',
	'health_checked_at',
	'created_at',
	'updated_at',
	'updated_by',
	'release_id',
	'content_hash',
	'base_hash',
	'tenant_id',
	'job_id',
	'fk_origin',
]);

/** The natural key of `item` as the refinement routes take it. */
export function keyOf(object: SideObject, item: Item): Record<string, string> {
	const out: Record<string, string> = {};
	for (const c of KEY_COLUMNS[object]) out[c] = String(item[c] ?? '');
	return out;
}

export function keyTextOf(object: SideObject, key: Record<string, unknown>): string {
	return KEY_COLUMNS[object].map((c) => String(key[c] ?? '')).join(' · ');
}

/** A value as the page prints it; an unset value reads "not set", never "null". */
export function fmtValue(v: unknown, tr: Translate = english): string {
	if (v === null || v === undefined || v === '') return tr('jobs_content.refinements.value.not_set');
	if (typeof v === 'string') return v;
	if (Array.isArray(v))
		return v.length
			? v.map((x) => (typeof x === 'string' ? x : JSON.stringify(x))).join(', ')
			: tr('jobs_content.refinements.value.none');
	if (typeof v === 'object') return JSON.stringify(v);
	return String(v);
}

/** The configuration fields whose base and tenant values differ, in the base item's field order. */
export function diffFields(base: Item, tenant: Item, tr: Translate = english): FieldDiff[] {
	const fields = [...new Set([...Object.keys(base), ...Object.keys(tenant)])].filter(
		(f) => !IGNORED_FIELDS.has(f),
	);
	return fields
		.filter((f) => JSON.stringify(base[f] ?? null) !== JSON.stringify(tenant[f] ?? null))
		.map((f) => ({ field: f, base: fmtValue(base[f], tr), tenant: fmtValue(tenant[f], tr) }));
}

/** Pairs the base and tenant lists by natural key; rows sorted by key. Open conflicts attach to their row. */
export function sideBySide<T extends Item>(
	object: SideObject,
	base: T[],
	tenant: T[],
	openConflicts: ReleaseConflict[] = [],
	tr: Translate = english,
): SideRow<T>[] {
	const b = new Map(base.map((i) => [keyTextOf(object, i), i]));
	const t = new Map(tenant.map((i) => [keyTextOf(object, i), i]));
	const keys = [...new Set([...b.keys(), ...t.keys()])].sort((x, y) => x.localeCompare(y));
	return keys.map((k) => {
		const bi = b.get(k) ?? null;
		const ti = t.get(k) ?? null;
		const state: RowState = ti ? (ti.hidden === true ? 'tombstone' : bi ? 'override' : 'extension') : 'base';
		const conflict =
			openConflicts.find((c) => c.object === object && !c.resolved_at && keyTextOf(object, c.key) === k) ??
			null;
		return {
			object,
			key: keyOf(object, (ti ?? bi) as Item),
			keyText: k,
			base: bi,
			tenant: ti,
			state,
			diff: state === 'override' && bi && ti ? diffFields(bi, ti, tr) : [],
			conflict,
		};
	});
}

/**
 * What an admin may do with a row: revert an override (and rebase it when the release changed under it), unhide a
 * tombstone, hide a base row. An extension is removed on its own page. Nothing for a read-only caller.
 */
export function actionsFor(row: Pick<SideRow, 'state' | 'conflict'>, canWrite: boolean): RefinementOp[] {
	if (!canWrite) return [];
	switch (row.state) {
		case 'override':
			return row.conflict ? ['revert', 'rebase'] : ['revert'];
		case 'tombstone':
			return ['unhide'];
		case 'base':
			return ['hide'];
		case 'extension':
			return [];
	}
}

/** The catalog keys of the row actions; the table translates them with `t` at render. */
export const ACTION_LABEL: Record<RefinementOp, StringKey> = {
	revert: 'jobs_content.refinements.action.revert',
	rebase: 'jobs_content.refinements.action.rebase',
	hide: 'jobs_content.refinements.action.hide',
	unhide: 'jobs_content.refinements.action.unhide',
};

/** The catalog keys of the row states; the table translates them with `t` at render. */
export const STATE_LABEL: Record<RowState, StringKey> = {
	base: 'jobs_content.refinements.state.base',
	override: 'jobs_content.refinements.state.override',
	extension: 'jobs_content.refinements.state.extension',
	tombstone: 'jobs_content.refinements.state.tombstone',
};

/**
 * Context-space override (routes::ontology::put_space): what a tenant may change on a base space. `key`, `area`,
 * `request_type` and `procedure` route the space (stream names, the qualifier's classification, the plan) and come
 * with the release only.
 */
export const SPACE_EDITABLE = ['label', 'required', 'entities'] as const;
export const SPACE_ROUTING = ['key', 'area', 'request_type', 'procedure'] as const;
/** The catalog keys of the space fields; the editor translates them with `t` at render. */
export const SPACE_FIELD_LABEL: Record<
	(typeof SPACE_EDITABLE)[number] | (typeof SPACE_ROUTING)[number],
	StringKey
> = {
	label: 'jobs_content.refinements.space.field.label',
	required: 'jobs_content.refinements.space.field.required',
	entities: 'jobs_content.refinements.space.field.entities',
	key: 'jobs_content.refinements.space.field.key',
	area: 'jobs_content.refinements.space.field.area',
	request_type: 'jobs_content.refinements.space.field.request_type',
	procedure: 'jobs_content.refinements.space.field.procedure',
};
const SLOT_RE = /^[a-z][a-z0-9_]{0,63}$/;
export const SPACE_LABEL_MAX = 120;

/** The editor's form state: `required` as the comma-separated text the admin types. */
export type SpaceDraft = { label: string; required: string; entities: string[] };
type SpaceValues = { label: string; required: string[]; entities: string[] };

export function spaceDraft(s: SpaceValues): SpaceDraft {
	return { label: s.label, required: s.required.join(', '), entities: [...s.entities] };
}

/** `a, b ,, c` → `['a', 'b', 'c']`. */
export function parseList(text: string): string[] {
	return text
		.split(',')
		.map((x) => x.trim())
		.filter(Boolean);
}

/** Client-side checks mirroring the server's 400s (the server stays the authority). */
export function spaceFormErrors(d: SpaceDraft, tr: Translate = english): string[] {
	const e: string[] = [];
	const label = d.label.trim();
	if (!label) e.push(tr('jobs_content.refinements.err.label_required'));
	else if ([...label].length > SPACE_LABEL_MAX)
		e.push(tr('jobs_content.refinements.err.label_long', { max: SPACE_LABEL_MAX }));
	const req = parseList(d.required);
	const bad = req.filter((f) => !SLOT_RE.test(f));
	if (bad.length) e.push(tr('jobs_content.refinements.space.err.required_snake', { bad: bad.join(', ') }));
	if (new Set(req).size !== req.length) e.push(tr('jobs_content.refinements.space.err.required_dup'));
	return e;
}

/** Only the fields that differ from `current` (the values in force now); `{}` when nothing changed. */
export function spacePatch(current: SpaceValues, d: SpaceDraft): ContextSpaceInput {
	const out: ContextSpaceInput = {};
	const label = d.label.trim();
	if (label !== current.label) out.label = label;
	const req = parseList(d.required);
	if (JSON.stringify(req) !== JSON.stringify(current.required)) out.required = req;
	if (JSON.stringify(d.entities) !== JSON.stringify(current.entities)) out.entities = [...d.entities];
	return out;
}

/**
 * Knowledge-store binding (routes::knowledge_stores::put): a tenant may rename a store and bind it to a strata
 * store. `key`, `parent`, `kind` and `areas` come with the release only.
 */
export type StoreDraft = { label: string; strata_store_id: string | null };
type StoreValues = { label: string; strata_store_id: string | null };
export const STORE_LABEL_MAX = 120;

/** The strata stores an admin may bind to: the leaves, by name. */
export function leafStores(nodes: StoreNode[]): StoreNode[] {
	return nodes.filter((n) => n.kind === 'leaf').sort((a, b) => a.name.localeCompare(b.name));
}

export function storeDraft(s: StoreValues): StoreDraft {
	return { label: s.label, strata_store_id: s.strata_store_id };
}

/** Whether the draft changes the label (as trimmed) or the binding. */
export function storeDirty(current: StoreValues, d: StoreDraft): boolean {
	return d.label.trim() !== current.label.trim() || d.strata_store_id !== current.strata_store_id;
}

/**
 * The PUT body. `strata_store_id` is always carried: the server defaults the field, so omitting it on a
 * label-only edit would unbind the store. `label` is included only when the trimmed value changed.
 */
export function storePatch(current: StoreValues, d: StoreDraft): KnowledgeStoreInput {
	const out: KnowledgeStoreInput = { strata_store_id: d.strata_store_id };
	const label = d.label.trim();
	if (label !== current.label.trim()) out.label = label;
	return out;
}

/** Client-side checks mirroring the server's 400s (the server stays the authority). */
export function storeFormErrors(d: StoreDraft, tr: Translate = english): string[] {
	const e: string[] = [];
	const label = d.label.trim();
	if (!label) e.push(tr('jobs_content.refinements.err.label_required'));
	else if ([...label].length > STORE_LABEL_MAX)
		e.push(tr('jobs_content.refinements.err.label_long', { max: STORE_LABEL_MAX }));
	return e;
}
