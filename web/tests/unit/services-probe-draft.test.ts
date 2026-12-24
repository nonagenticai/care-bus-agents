// @verify=TSC2.5.1 — a probe without edits sends no draft overrides and keeps the stored source.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import {
	SERVICE_DEFINITIONS,
	emptyServiceView,
	serviceDraftFor,
	toServiceTestInput,
	type ServiceKey,
	type ServiceView,
} from '../../src/lib/api/services';

const read = (name: string) => JSON.parse(readFileSync(`src/lib/api/fixtures/services/${name}.json`, 'utf8'));
const viewOf = (key: ServiceKey): ServiceView => {
	const fixture = read('services').services.find((s: ServiceView) => s.service === key);
	return { ...emptyServiceView(SERVICE_DEFINITIONS[key]), ...fixture };
};

describe('probe draft omission', () => {
	it('probe body omits unchanged fields', () => {
		const def = SERVICE_DEFINITIONS.llm_medium;
		const view = viewOf('llm_medium');
		const draft = serviceDraftFor(def, view);
		const body = toServiceTestInput(def, draft, view);
		expect(body).toEqual({});
		for (const key of ['destination_url', 'token', 'provider', 'api_format', 'model', 'settings']) {
			expect(body).not.toHaveProperty(key);
		}

		// Only a real edit is sent.
		expect(toServiceTestInput(def, { ...draft, model: 'other-model' }, view)).toEqual({
			model: 'other-model',
		});
		expect(toServiceTestInput(def, { ...draft, token: 'draft-secret' }, view)).toEqual({
			token: 'draft-secret',
		});

		// A standard-dependency view with its default form also sends no draft.
		const ragDef = SERVICE_DEFINITIONS.strata_rag;
		const ragView = viewOf('strata_rag');
		expect(toServiceTestInput(ragDef, serviceDraftFor(ragDef, ragView), ragView)).toEqual({});

		// An unconfigured decision_model sends neither the default format nor the default model.
		const decisionDef = SERVICE_DEFINITIONS.decision_model;
		const decisionView = viewOf('decision_model');
		const decisionEmpty = { ...emptyServiceView(decisionDef) };
		expect(
			toServiceTestInput(decisionDef, serviceDraftFor(decisionDef, decisionEmpty), decisionEmpty),
		).toEqual({});
		// A stored decision_model keeps its model unless edited.
		expect(toServiceTestInput(decisionDef, serviceDraftFor(decisionDef, decisionView), decisionView)).toEqual(
			{},
		);
	});
});
