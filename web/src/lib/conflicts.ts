import type { RefinementOp, ReleaseConflict } from './api/types';
import { keyTextOf, type SideObject, type Translate, KEY_COLUMNS } from './refinements';
import { tIn, type StringKey } from '$lib/i18n/messages';

/** The English catalog, for callers that do not pass the locale's translator. */
const english: Translate = (key, vars) => tIn('en', key, vars);

/** What a release conflict means for the tenant (release/conflicts.rs kinds). */
export function conflictText(c: Pick<ReleaseConflict, 'kind'>, tr: Translate = english): string {
	switch (c.kind) {
		case 'base_changed':
			return tr('jobs_content.release.conflict.base_changed');
		case 'base_removed':
			return tr('jobs_content.release.conflict.base_removed');
		case 'base_added':
			return tr('jobs_content.release.conflict.base_added');
		case 'parent_missing':
			return tr('jobs_content.release.conflict.parent_missing');
		case 'base_shadowed':
			return tr('jobs_content.release.conflict.base_shadowed');
	}
}

/**
 * The resolutions of an open conflict: revert ("Accept base", drops the tenant row) always; rebase ("Keep mine",
 * accepts the current base under it) only where a base row still exists. A resolved conflict offers nothing.
 */
export function conflictActions(
	c: Pick<ReleaseConflict, 'kind' | 'resolved_at'>,
	canWrite: boolean,
): RefinementOp[] {
	if (!canWrite || c.resolved_at) return [];
	return c.kind === 'base_removed' || c.kind === 'parent_missing' ? ['revert'] : ['revert', 'rebase'];
}

/** The catalog keys of the resolutions; the release page translates them with `t` at render. */
export const CONFLICT_ACTION_LABEL: Partial<Record<RefinementOp, StringKey>> = {
	revert: 'jobs_content.release.action.accept_base',
	rebase: 'jobs_content.release.action.keep_mine',
};

/** A conflict's key for people: the natural key values in column order, else the raw key. */
export function conflictKeyText(c: Pick<ReleaseConflict, 'object' | 'key'>): string {
	if (c.object in KEY_COLUMNS) return keyTextOf(c.object as SideObject, c.key);
	return Object.values(c.key).join(' · ');
}

/** The catalog keys of the conflict kinds; unknown kinds read as their code. */
export const CONFLICT_KIND_LABEL: Record<string, StringKey> = {
	base_changed: 'jobs_content.release.kind.base_changed',
	base_removed: 'jobs_content.release.kind.base_removed',
	base_added: 'jobs_content.release.kind.base_added',
	parent_missing: 'jobs_content.release.kind.parent_missing',
	base_shadowed: 'jobs_content.release.kind.base_shadowed',
};

/** The catalog keys of the release objects; an unknown object reads as its code. */
export const OBJECT_LABEL: Record<string, StringKey> = {
	context_space: 'jobs_content.release.object.context_space',
	ontology_entity: 'jobs_content.release.object.ontology_entity',
	ontology_attribute: 'jobs_content.release.object.ontology_attribute',
	ontology_relation: 'jobs_content.release.object.ontology_relation',
	procedure: 'jobs_content.release.object.procedure',
	connector: 'jobs_content.release.object.connector',
	connector_field_mapping: 'jobs_content.release.object.connector_field_mapping',
	knowledge_store: 'jobs_content.release.object.knowledge_store',
	job_setting: 'jobs_content.release.object.job_setting',
};
