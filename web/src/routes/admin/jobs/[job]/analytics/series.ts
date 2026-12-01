import type { Analytics, DayStats, Overview } from '$lib/api/types';
import { tIn, type StringKey } from '$lib/i18n/messages';

/**
 * A translator: the locale's `t`, or the English catalog. Every display helper takes one and defaults
 * to English, so a caller that does not care about the locale (tests, non-UI code) gets today's text.
 */
export type Translate = (key: StringKey, vars?: Record<string, string | number>) => string;
const english: Translate = (key, vars) => tIn('en', key, vars);

/** UI-only tile model; the API returns raw DayStats (plan 05 routes::overview). */
export type KpiView = {
	label: string;
	/** The tile's own key where a page needs to tell tiles apart (e.g. the retries note); absent on overview tiles. */
	key?: string;
	value: number | null;
	previous: number | null;
	unit: 'n' | 'pct' | 'ms';
	unavailable: string;
	/** Which direction is good; a rise in a failure count or a latency is bad (F24). */
	good?: 'up' | 'down';
};

const rate = (d: DayStats, n: number) => (d.cases === 0 ? null : n / d.cases);

export function overviewKpis(o: Overview, tr: Translate = english): KpiView[] {
	const t = o.today,
		w = o.week_ago;
	const noCases = t.cases === 0 ? tr('jobs.analytics.unavailable.no_cases_yet') : '';
	return [
		{
			label: tr('jobs_content.dashboard.kpi.cases_today'),
			value: t.cases,
			previous: w.cases,
			unit: 'n',
			unavailable: '',
		},
		{
			label: tr('jobs.analytics.outcome.resolved'),
			value: rate(t, t.completed),
			previous: rate(w, w.completed),
			unit: 'pct',
			unavailable: noCases,
		},
		{
			label: tr('jobs.analytics.outcome.not_eligible'),
			value: rate(t, t.not_eligible),
			previous: rate(w, w.not_eligible),
			unit: 'pct',
			unavailable: noCases,
		},
		{
			label: tr('jobs.analytics.outcome.handed'),
			value: t.failed,
			previous: w.failed,
			unit: 'n',
			unavailable: '',
			good: 'down',
		},
		{
			label: tr('jobs_content.dashboard.kpi.median_answer'),
			value: t.median_ms,
			previous: w.median_ms,
			unit: 'ms',
			unavailable: t.median_ms == null ? tr('jobs.analytics.unavailable.no_resolved') : '',
			good: 'down',
		},
	];
}

export function kpiDelta(k: KpiView): number | null {
	if (k.value == null || k.previous == null || k.previous === 0) return null;
	return (k.value - k.previous) / k.previous;
}

export function toSeries(a: Analytics, tr: Translate = english) {
	return [
		{
			key: 'completed',
			label: tr('jobs.analytics.outcome.resolved'),
			cls: 's-ok',
			values: a.days.map((d) => d.completed),
		},
		{
			key: 'not_eligible',
			label: tr('jobs.analytics.outcome.not_eligible'),
			cls: 's-warn',
			values: a.days.map((d) => d.not_eligible),
		},
		{
			key: 'failed',
			label: tr('jobs.analytics.outcome.handed'),
			cls: 's-err',
			values: a.days.map((d) => d.failed),
		},
	];
}

/**
 * Tiles for the analytics range: totals over `days` against `previous` (the same number of days before it,
 * routes/analytics.rs). Open cases count towards Cases, as they do in `previous.cases`.
 */
export function analyticsKpis(a: Analytics, tr: Translate = english): KpiView[] {
	const sum = (k: 'completed' | 'not_eligible' | 'failed' | 'open') => a.days.reduce((n, d) => n + d[k], 0);
	const completed = sum('completed'),
		notEligible = sum('not_eligible'),
		failed = sum('failed');
	const cases = completed + notEligible + failed + sum('open');
	const p = a.previous;
	const share = (n: number, of: number) => (of === 0 ? null : n / of);
	const noCases = cases === 0 ? tr('jobs.analytics.unavailable.no_cases_period') : '';
	return [
		{ label: tr('jobs.analytics.cases'), value: cases, previous: p.cases, unit: 'n', unavailable: '' },
		{
			label: tr('jobs.analytics.outcome.resolved'),
			value: share(completed, cases),
			previous: share(p.completed, p.cases),
			unit: 'pct',
			unavailable: noCases,
		},
		{
			label: tr('jobs.analytics.outcome.not_eligible'),
			value: share(notEligible, cases),
			previous: share(p.not_eligible, p.cases),
			unit: 'pct',
			unavailable: noCases,
		},
		{
			label: tr('jobs.analytics.outcome.handed'),
			value: failed,
			previous: p.failed,
			unit: 'n',
			unavailable: '',
			good: 'down',
		},
		{
			key: 'retries',
			label: tr('jobs.analytics.retries'),
			value: a.by_type.reduce((n, t) => n + t.retries, 0),
			previous: null,
			unit: 'n',
			unavailable: '',
			good: 'down',
		},
	];
}

/**
 * Default tool-call timeout (crates/carebus/src/executor.rs tool_timeout): 20 s for the FAQ tool, whose answers
 * come from a model, 3 s for every other tool. Latency rows name MCP tools (`faq_ask`, `order_get_order`), so
 * the FAQ budget applies to every `faq_` tool. Deployments can override both with TOOL_TIMEOUT_MS(_FAQ).
 */
export const toolBudgetMs = (tool: string) => (tool === 'faq' || tool.startsWith('faq_') ? 20_000 : 3_000);
