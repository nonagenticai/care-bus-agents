// `/api/providers`: the tenant's model providers, in two parts (spec 2026-10-18-demo-providers-laya-gates §2).
//
// 1. LLM providers (`GET/POST /api/providers`, `PUT/DELETE /api/providers/{id}`, `POST /api/providers/{id}/test`,
//    `PUT /api/providers/uses/{use}`): carebus-api's own registry of OpenAI-compatible and Laya endpoints, and which
//    one serves `qualify` (request qualification), `gates` (Laya System-1 gates), and plan 18's `research` (the
//    researcher's plan/read/act loop) and `research_write` (its memo writer). `token` is write-only: no response
//    carries it, only `has_token`.
// 2. Slots (`GET /api/providers/slots`, `PUT/DELETE /api/providers/slots/{capability}`): strata_rag (embed, rerank,
//    chat) and strata_ingest (ocr, vision, transcribe) registrations, proxied by carebus-api. `api_key` is
//    write-only, only `has_api_key` comes back.
//
// Types mirror crates/carebus-api src/routes/providers.rs; the fixtures in src/lib/api/fixtures/providers/ are
// checked against LLM_SHAPES and PROVIDER_SHAPES (tests/unit/providers.test.ts).
import { tIn } from '$lib/i18n/messages';
import type { StringKey } from '$lib/i18n/messages';
import { keyMap } from './shapes';

/**
 * A translator: the locale's `t`, or the English catalog. Every display helper takes one and defaults
 * to English, so a caller that does not care about the locale (tests, non-UI code) gets today's text.
 */
export type Translate = (key: StringKey, vars?: Record<string, string | number>) => string;
const english: Translate = (key, vars) => tIn('en', key, vars);

// ---- LLM providers ----------------------------------------------------------------------------------------------

export type LlmKind = 'openai' | 'laya';
export type LlmUse = 'qualify' | 'gates' | 'research' | 'research_write';
export const LLM_KINDS: readonly LlmKind[] = ['openai', 'laya'];
export const LLM_USES: readonly LlmUse[] = ['qualify', 'gates', 'research', 'research_write'];

export interface LlmProvider {
	id: string;
	name: string;
	kind: LlmKind;
	base_url: string;
	/** The declared catalogue a use may bind to (0031). A binding's model is free text. */
	models: string[];
	has_token: boolean;
	/** The stored secret's fingerprint (never the secret) and when it was last sealed. */
	secret_fpr: string | null;
	secret_updated_at: string | null;
	updated_at: string;
	updated_by: string | null;
}

/** A use's binding; `provider_id: null` = unbound (qualify falls back to the platform default, gates are off). */
export interface LlmUseBinding {
	use: LlmUse;
	provider_id: string | null;
	model: string | null;
}

/**
 * The deployment's own LLM (migration 0033's row), used for `qualify` when the tenant binds none.
 * Members read it; only a super_admin may change it (`PUT /api/providers/platform`).
 */
export interface PlatformDefault {
	base_url: string | null;
	model: string | null;
	configured: boolean;
	has_token: boolean;
	secret_fpr: string | null;
	secret_updated_at: string | null;
	updated_at: string | null;
	updated_by: string | null;
}

/** PUT /api/providers/platform (super_admin): `token` absent = keep, `""` = clear. */
export interface PlatformDefaultInput {
	base_url: string;
	model: string;
	token?: string;
}

export interface LlmProviders {
	providers: LlmProvider[];
	uses: LlmUseBinding[];
	platform_default: PlatformDefault;
	/**
	 * May a research run use a model other than the platform's own (migration 0023, default false)? Research runs
	 * only: qualify and gates ignore it. Off, a research run bound to an external provider fails, never falls back.
	 */
	external_llm_allowed: boolean;
}

/** PUT /api/providers/settings (tenant_admin); the answer echoes the stored value. */
export interface LlmSettings {
	external_llm_allowed: boolean;
}

/** POST /api/providers and PUT /api/providers/{id}: `token` absent = keep the stored one, `""` = clear it. */
export interface LlmProviderInput {
	name: string;
	kind: LlmKind;
	base_url: string;
	/** Required: at least one model, at most 100, no repeats. */
	models: string[];
	token?: string;
}

/** POST /api/providers/{id}/test: `GET {base_url}/models` (openai) or `{base_url}/v1/models` (laya). */
export interface LlmProviderTest {
	ok: boolean;
	status: number | null;
	latency_ms: number;
	models: string[];
}

/** PUT /api/providers/uses/{use}. */
export interface LlmUseInput {
	provider_id: string | null;
	model: string | null;
}

const LLM_PROVIDER = keyMap<LlmProvider>()({
	id: true,
	name: true,
	kind: true,
	base_url: true,
	models: true,
	has_token: true,
	secret_fpr: true,
	secret_updated_at: true,
	updated_at: true,
	updated_by: true,
});
const LLM_USE = keyMap<LlmUseBinding>()({ use: true, provider_id: true, model: true });
const PLATFORM_DEFAULT = keyMap<PlatformDefault>()({
	base_url: true,
	model: true,
	configured: true,
	has_token: true,
	secret_fpr: true,
	secret_updated_at: true,
	updated_at: true,
	updated_by: true,
});
const LLM_ROOT = keyMap<LlmProviders>()({
	providers: true,
	uses: true,
	platform_default: true,
	external_llm_allowed: true,
});
const LLM_TEST = keyMap<LlmProviderTest>()({ ok: true, status: true, latency_ms: true, models: true });

/** Key maps the LLM provider fixtures are held to (tests/unit/providers.test.ts). */
export const LLM_SHAPES = {
	ROOT: LLM_ROOT,
	PROVIDER: LLM_PROVIDER,
	USE: LLM_USE,
	PLATFORM_DEFAULT,
	TEST: LLM_TEST,
} as const;

/**
 * What runs when a use is unbound: `platform` = the deployment's platform default (`noDefault` says what happens
 * without one), `off` = nothing runs, `{ use }` = that other use's binding serves it.
 */
export type UseFallback =
	| {
			kind: 'platform';
			whoKey: StringKey;
			noDefault: { summaryKey: StringKey; noticeKey: StringKey };
	  }
	| { kind: 'off'; summaryKey: StringKey; noticeKey: StringKey }
	| { kind: 'use'; use: LlmUse };

export interface UseRule {
	/** English label, kept for callers that render without the locale (tests read these). */
	label: string;
	/** The catalog key of the label; the UI renders this. */
	labelKey: StringKey;
	/** The only provider kind it takes (carebus-api refuses any other). */
	kind: LlmKind;
	purposeKey: StringKey;
	/** The provider form's "Use for" checkbox. */
	useForKey: StringKey;
	/** The uses form's "no provider" option. */
	noneKey: StringKey;
	fallback: UseFallback;
}

/** What each use is for, the provider kind it needs, and what runs while it is unbound. */
export const USE_RULES: Record<LlmUse, UseRule> = {
	qualify: {
		label: english('admin.providers.use.qualify.label'),
		labelKey: 'admin.providers.use.qualify.label',
		kind: 'openai',
		purposeKey: 'admin.providers.use.qualify.purpose',
		useForKey: 'admin.providers.use.qualify.use_for',
		noneKey: 'admin.providers.use.qualify.none',
		fallback: {
			kind: 'platform',
			whoKey: 'admin.providers.use.qualify.who',
			noDefault: {
				summaryKey: 'admin.providers.use.qualify.no_default.summary',
				noticeKey: 'admin.providers.use.qualify.no_default.notice',
			},
		},
	},
	gates: {
		label: english('admin.providers.use.gates.label'),
		labelKey: 'admin.providers.use.gates.label',
		kind: 'laya',
		purposeKey: 'admin.providers.use.gates.purpose',
		useForKey: 'admin.providers.use.gates.use_for',
		noneKey: 'admin.providers.use.gates.none',
		fallback: {
			kind: 'off',
			summaryKey: 'admin.providers.use.gates.summary',
			noticeKey: 'admin.providers.use.gates.notice',
		},
	},
	research: {
		label: english('admin.providers.use.research.label'),
		labelKey: 'admin.providers.use.research.label',
		kind: 'openai',
		purposeKey: 'admin.providers.use.research.purpose',
		useForKey: 'admin.providers.use.research.use_for',
		noneKey: 'admin.providers.use.research.none',
		fallback: {
			kind: 'platform',
			whoKey: 'admin.providers.use.research.who',
			noDefault: {
				summaryKey: 'admin.providers.use.research.no_default.summary',
				noticeKey: 'admin.providers.use.research.no_default.notice',
			},
		},
	},
	research_write: {
		label: english('admin.providers.use.research_write.label'),
		labelKey: 'admin.providers.use.research_write.label',
		kind: 'openai',
		purposeKey: 'admin.providers.use.research_write.purpose',
		useForKey: 'admin.providers.use.research_write.use_for',
		noneKey: 'admin.providers.use.research_write.none',
		fallback: { kind: 'use', use: 'research' },
	},
};

/** The catalog key of each provider kind; the UI translates it at render. */
export const KIND_LABELS: Record<LlmKind, StringKey> = {
	openai: 'admin.providers.kind.openai',
	laya: 'admin.providers.kind.laya',
};

/** The binding for `use`; an absent row reads as unbound. */
export function bindingOf(d: LlmProviders, use: LlmUse): LlmUseBinding {
	return d.uses.find((u) => u.use === use) ?? { use, provider_id: null, model: null };
}

/** The providers a use can be bound to (its kind only). */
export function providersFor(d: LlmProviders, use: LlmUse): LlmProvider[] {
	return d.providers.filter((p) => p.kind === USE_RULES[use].kind);
}

/** Uses that name `id`: a provider in use cannot be deleted (409 provider_in_use). */
export function usesOf(d: LlmProviders, id: string): LlmUse[] {
	return d.uses.filter((u) => u.provider_id === id).map((u) => u.use);
}

const platformText = (pd: PlatformDefault, tr: Translate) =>
	`${pd.model ?? tr('admin.providers.platform.no_model')} @ ${pd.base_url ?? tr('admin.providers.platform.no_url')}`;

/**
 * One line on what serves a use right now. An unbound use says its fallback (USE_RULES): the platform default when
 * the deployment configures one, nothing (gates), or the use it falls back to (research_write → research).
 */
export function useSummary(
	d: LlmProviders,
	use: LlmUse,
	tr: Translate = english,
): { word: 'ok' | 'idle' | 'warn'; text: string } {
	const b = bindingOf(d, use);
	const p = b.provider_id ? d.providers.find((x) => x.id === b.provider_id) : undefined;
	if (b.provider_id)
		return {
			word: 'ok',
			text: `${p?.name ?? b.provider_id}${b.model ? ` · ${b.model}` : ''}`,
		};
	const fb = USE_RULES[use].fallback;
	if (fb.kind === 'off') return { word: 'warn', text: tr(fb.summaryKey) };
	if (fb.kind === 'use') {
		const other = useSummary(d, fb.use, tr);
		return {
			word: other.word === 'ok' ? 'idle' : other.word,
			text: tr('admin.providers.use.same_as', {
				use: tr(USE_RULES[fb.use].labelKey),
				text: other.text,
			}),
		};
	}
	const pd = d.platform_default;
	if (pd.configured)
		return {
			word: 'idle',
			text: tr('admin.providers.use.platform_default', { model: platformText(pd, tr) }),
		};
	return { word: 'warn', text: tr(fb.noDefault.summaryKey) };
}

/** The add/edit form. `token` starts blank: a stored token is never shown. `clearToken` sends `""`. */
export interface LlmDraft {
	name: string;
	kind: LlmKind;
	base_url: string;
	/** Comma-separated in the input; split on save. */
	models: string;
	token: string;
	clearToken: boolean;
}

export function llmDraftFor(p: LlmProvider | null): LlmDraft {
	return p
		? {
				name: p.name,
				kind: p.kind,
				base_url: p.base_url,
				models: p.models.join(', '),
				token: '',
				clearToken: false,
			}
		: { name: '', kind: 'openai', base_url: '', models: '', token: '', clearToken: false };
}

/** The draft's models as the API takes them: split on commas, trimmed, blanks dropped. */
export function draftModels(d: LlmDraft): string[] {
	return d.models
		.split(',')
		.map((m) => m.trim())
		.filter(Boolean);
}

/** Host-name suffixes carebus-api refuses (crate::netguard `INTERNAL_SUFFIXES`): cluster, tailnet and LAN names. */
const INTERNAL_SUFFIXES = [
	'.internal',
	'.svc',
	'.cluster.local',
	'.local',
	'.localhost',
	'.lan',
	'.home.arpa',
];

/** netguard `internal_hostname`: dotless names and names under an internal suffix (or the suffix itself). */
function internalHostname(host: string): boolean {
	const h = host.replace(/\.+$/u, '').toLowerCase();
	return !h.includes('.') || INTERNAL_SUFFIXES.some((s) => h.endsWith(s) || h === s.slice(1));
}

/** netguard `public_v4`. */
function publicV4(a: number, b: number, c: number, d: number): boolean {
	return !(
		(a === 0 && b === 0 && c === 0 && d === 0) ||
		a === 127 ||
		a === 10 ||
		(a === 172 && b >= 16 && b <= 31) ||
		(a === 192 && b === 168) ||
		(a === 169 && b === 254) ||
		(a === 255 && b === 255 && c === 255 && d === 255) ||
		(a >= 224 && a <= 239) ||
		(a === 192 && b === 0 && c === 2) ||
		(a === 198 && b === 51 && c === 100) ||
		(a === 203 && b === 0 && c === 113) ||
		a === 0 ||
		(a === 100 && b >= 64 && b <= 127) ||
		(a === 192 && b === 0 && c === 0) ||
		(a === 198 && (b === 18 || b === 19)) ||
		a >= 240
	);
}

/** The 8 segments of an IPv6 literal as the URL parser serialises it (hex pieces, at most one `::`). */
function v6Segments(h: string): number[] | null {
	const parts = h.split('::');
	if (parts.length > 2) return null;
	const pieces = (p: string) =>
		p ? p.split(':').map((x) => (/^[0-9a-f]{1,4}$/iu.test(x) ? parseInt(x, 16) : NaN)) : [];
	const head = pieces(parts[0] ?? '');
	const tail = parts.length === 2 ? pieces(parts[1] ?? '') : [];
	const fill = parts.length === 2 ? 8 - head.length - tail.length : 0;
	if (fill < 0) return null;
	const segs = [...head, ...new Array<number>(fill).fill(0), ...tail];
	return segs.length === 8 && segs.every((x) => !Number.isNaN(x)) ? segs : null;
}

/** netguard `public_v6`. */
function publicV6(segs: number[]): boolean {
	const [s0 = 0, s1 = 0, , , , s5 = 0, s6 = 0, s7 = 0] = segs;
	const v4 = (hi: number, lo: number) => publicV4(hi >> 8, hi & 0xff, lo >> 8, lo & 0xff);
	const zero = (from: number, to: number) => segs.slice(from, to).every((x) => x === 0);
	if (zero(0, 5) && s5 === 0xffff) return v4(s6, s7); // ::ffff:a.b.c.d
	if (s0 === 0x0064 && s1 === 0xff9b && zero(2, 6)) return v4(s6, s7); // 64:ff9b::/96 NAT64
	return !(
		zero(0, 8) ||
		(zero(0, 7) && s7 === 1) ||
		(s0 & 0xff00) === 0xff00 ||
		(s0 & 0xfe00) === 0xfc00 ||
		(s0 & 0xffc0) === 0xfe80 ||
		(s0 === 0x2001 && s1 === 0x0db8) ||
		s0 === 0x2002 ||
		(s0 === 0x2001 && s1 === 0) ||
		zero(0, 6)
	);
}

/** netguard `check_url`'s host rule on a parsed hostname: '' when allowed, else the problem. */
function hostProblem(hostname: string, tr: Translate): string {
	const PRIVATE = tr('admin.providers.url.private');
	if (hostname.startsWith('[')) {
		const segs = v6Segments(hostname.slice(1, -1));
		return segs && publicV6(segs) ? '' : PRIVATE;
	}
	const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/u.exec(hostname);
	if (m) {
		const [a = 0, b = 0, c = 0, d = 0] = m.slice(1).map(Number);
		return publicV4(a, b, c, d) ? '' : PRIVATE;
	}
	if (internalHostname(hostname)) return tr('admin.providers.url.internal');
	return '';
}

/**
 * carebus-api's `base_url` rule: http or https, a host, no userinfo, query or fragment, and a public host (the same
 * rule as crate::netguard: no non-public literal IP, no localhost, dotless or internal name). Returns the problem,
 * or '' when the URL is acceptable. The server also checks what the name resolves to; that it cannot see here.
 */
export function baseUrlProblem(raw: string, tr: Translate = english): string {
	const s = raw.trim();
	if (!s) return tr('admin.providers.url.enter');
	if (/\s/u.test(s)) return tr('admin.providers.url.spaces');
	let u: URL;
	try {
		u = new URL(s);
	} catch {
		return tr('admin.providers.url.not_url');
	}
	if (u.protocol !== 'http:' && u.protocol !== 'https:') return tr('admin.providers.url.scheme');
	if (!u.hostname) return tr('admin.providers.url.host');
	if (u.username || u.password || s.includes('@')) return tr('admin.providers.url.userinfo');
	if (u.search || s.includes('?')) return tr('admin.providers.url.query');
	if (u.hash || s.includes('#')) return tr('admin.providers.url.fragment');
	return hostProblem(u.hostname, tr);
}

/**
 * carebus-api's `valid_base_url` for the platform default: http(s), a host, no userinfo, query or
 * fragment. Unlike [`baseUrlProblem`] it does NOT require a public host — the platform default is
 * deployment configuration and legitimately points at the in-cluster inference gateway.
 */
export function platformUrlProblem(raw: string, tr: Translate = english): string {
	const s = raw.trim();
	if (!s) return tr('admin.providers.url.enter');
	if (/\s/u.test(s)) return tr('admin.providers.url.spaces');
	let u: URL;
	try {
		u = new URL(s);
	} catch {
		return tr('admin.providers.url.not_url');
	}
	if (u.protocol !== 'http:' && u.protocol !== 'https:') return tr('admin.providers.url.scheme');
	if (!u.hostname) return tr('admin.providers.url.host');
	if (u.username || u.password || s.includes('@')) return tr('admin.providers.url.userinfo_plain');
	if (u.search || s.includes('?')) return tr('admin.providers.url.query');
	if (u.hash || s.includes('#')) return tr('admin.providers.url.fragment');
	return '';
}

export type LlmField = 'name' | 'kind' | 'base_url' | 'models';

/** Field → message; empty = nothing found. The server stays the authority. */
export function validateLlmDraft(d: LlmDraft, tr: Translate = english): Partial<Record<LlmField, string>> {
	const e: Partial<Record<LlmField, string>> = {};
	if (!d.name.trim()) e.name = tr('admin.providers.llm.err.name');
	if (!LLM_KINDS.includes(d.kind)) e.kind = tr('admin.providers.llm.err.kind');
	const url = baseUrlProblem(d.base_url, tr);
	if (url) e.base_url = url;
	const models = draftModels(d);
	const unique = new Set(models);
	if (models.length === 0) e.models = tr('admin.providers.llm.err.models.none');
	else if (models.length > 100) e.models = tr('admin.providers.llm.err.models.many');
	else if (models.some((m) => m.length > 200)) e.models = tr('admin.providers.llm.err.models.long');
	else if (unique.size !== models.length) e.models = tr('admin.providers.llm.err.models.dup');
	return e;
}

/** The POST/PUT body: trimmed; `token` only when typed (set) or cleared (`""`), absent otherwise (keep). */
export function toLlmInput(d: LlmDraft): LlmProviderInput {
	const input: LlmProviderInput = {
		name: d.name.trim(),
		kind: d.kind,
		base_url: d.base_url.trim(),
		models: draftModels(d),
	};
	const t = d.token.trim();
	if (d.clearToken) input.token = '';
	else if (t) input.token = t;
	return input;
}

/** Model choices for a use's picker: the last Test's list, with the bound model kept even if it is not listed. */
export function modelChoices(tested: LlmProviderTest | undefined, current: string | null): string[] | null {
	if (!tested || tested.models.length === 0) return null;
	const out = [...tested.models];
	if (current && !out.includes(current)) out.unshift(current);
	return out;
}

/** "ok · HTTP 200 · 84 ms" for a test result. */
export function testLine(t: LlmProviderTest, tr: Translate = english): string {
	return `${t.ok ? tr('admin.providers.test.ok') : tr('admin.providers.test.failed')} · ${
		t.status == null ? tr('admin.providers.test.no_answer') : `HTTP ${t.status}`
	} · ${t.latency_ms} ms`;
}

// ---- in-form test and "Use for" --------------------------------------------------------------------------------

/**
 * POST /api/providers/test: tests the form's values without saving. `token` when one is typed; else, when editing,
 * `provider_id` so the server uses the stored token (only for the stored base_url: a new one answers 422
 * `token_required_for_new_base_url`).
 */
export interface LlmProviderTestInput {
	kind: LlmKind;
	base_url: string;
	token?: string;
	provider_id?: string;
}

/** The test body for the form: a typed token wins; Clear token tests without one; blank on edit = the stored one. */
export function toTestInput(d: LlmDraft, editingId: string | null): LlmProviderTestInput {
	const input: LlmProviderTestInput = { kind: d.kind, base_url: d.base_url.trim() };
	const t = d.token.trim();
	if (d.clearToken) return input;
	if (t) input.token = t;
	else if (editingId) input.provider_id = editingId;
	return input;
}

/** The form's Test error as one line for the user; `null` = not one this form explains itself. */
export function draftTestProblem(code: string, tr: Translate = english): string | null {
	return code === 'token_required_for_new_base_url' ? tr('admin.providers.llm.err.base_url_retry') : null;
}

/** The uses a provider of `kind` can serve (qualify, research, research_write ← openai; gates ← laya). */
export function usesForKind(kind: LlmKind): LlmUse[] {
	return LLM_USES.filter((u) => USE_RULES[u].kind === kind);
}

/** Laya model names offered while the form has no Test result to pick from. */
export const LAYA_MODEL_SUGGESTIONS: readonly string[] = ['jev-latest', 'laya-multilingual', 'laya-english'];

/** The form's "Use for" choice, per use. */
export interface UseForChoice {
	on: boolean;
	model: string;
}

/** "Use for" as the form opens: checked (with its model) where this provider is already bound. */
export function useForInitial(
	d: LlmProviders | null,
	editingId: string | null,
): Record<LlmUse, UseForChoice> {
	const out = {} as Record<LlmUse, UseForChoice>;
	for (const u of LLM_USES) {
		const b = d ? bindingOf(d, u) : null;
		const here = !!editingId && b?.provider_id === editingId;
		out[u] = { on: here, model: here ? (b?.model ?? '') : '' };
	}
	return out;
}

/**
 * The PUT /api/providers/uses/{use} body to send after the provider `savedId` was saved, or `null` when the binding
 * already says so. Checked binds it (with the model, blank = none); unchecking a binding of this provider unbinds
 * the use; unchecked and bound elsewhere leaves that binding alone.
 */
export function useForPlan(
	d: LlmProviders | null,
	editingId: string | null,
	use: LlmUse,
	choice: UseForChoice,
	savedId: string,
): LlmUseInput | null {
	const b = d ? bindingOf(d, use) : null;
	const model = choice.model.trim() || null;
	const here = !!editingId && b?.provider_id === editingId;
	if (choice.on) return here && (b?.model ?? null) === model ? null : { provider_id: savedId, model };
	return here ? { provider_id: null, model: null } : null;
}

/**
 * The form's model picker: the in-form Test's models (keeping the chosen one), else `null` = free text. For a free
 * text Laya model, `suggestions` names the known Laya models.
 */
export function formModelChoices(
	kind: LlmKind,
	tested: LlmProviderTest | undefined,
	current: string | null,
): { choices: string[] | null; suggestions: readonly string[] } {
	return {
		choices: modelChoices(tested, current),
		suggestions: kind === 'laya' ? LAYA_MODEL_SUGGESTIONS : [],
	};
}

/**
 * What an unbound use means, said loudly: `null` when bound. A platform fallback names the default it runs on (or
 * what happens without one); unbound gates means no gate question runs; research_write names the use it borrows.
 */
export function unboundNotice(d: LlmProviders, use: LlmUse, tr: Translate = english): string | null {
	if (bindingOf(d, use).provider_id) return null;
	const fb = USE_RULES[use].fallback;
	if (fb.kind === 'off') return tr('admin.providers.unbound.off', { use, notice: tr(fb.noticeKey) });
	if (fb.kind === 'use') {
		const other = useSummary(d, fb.use, tr);
		return tr('admin.providers.unbound.other_use', {
			use,
			other: fb.use,
			text: other.text,
		});
	}
	const pd = d.platform_default;
	if (pd.configured)
		return tr('admin.providers.unbound.platform', {
			use,
			who: tr(fb.whoKey),
			model: platformText(pd, tr),
		});
	return tr('admin.providers.unbound.none', { use, notice: tr(fb.noDefault.noticeKey) });
}

// ---- slots (strata_rag / strata_ingest) -------------------------------------------------------------------------

export type ProviderOwner = 'strata_rag' | 'strata_ingest';
/** As the owner reports it; `null` when the owner could not be asked. */
export type ProviderSource = 'tenant' | 'default' | 'unconfigured';
export type ProviderServiceStatus = 'ok' | 'unavailable' | 'unconfigured';

/**
 * A tenant registration. `dims` is strata_rag's (embed); `thinking` / `temperature` its chat's (`null` = not sent to
 * the provider). Each is `null` for every other capability.
 */
export interface ProviderView {
	base_url: string;
	dialect: string;
	model: string;
	model_id: string | null;
	dims: number | null;
	regions: string[];
	zdr: boolean;
	timeout_ms: number;
	concurrency: number;
	has_api_key: boolean;
	thinking: boolean | null;
	temperature: number | null;
	updated_at: string | null;
}

/** A deployment default: what it is, never where it runs. A default rerank has `dims: null`. */
export interface ProviderDefault {
	dialect: string;
	model: string;
	dims: number | null;
}

export interface ProviderCapability {
	capability: string;
	owner: ProviderOwner;
	/** The owner answered. `false` = it is down or not configured, and `source` is `null`. */
	available: boolean;
	source: ProviderSource | null;
	provider: ProviderView | null;
	default: ProviderDefault | null;
}

export interface ProviderService {
	name: ProviderOwner;
	status: ProviderServiceStatus;
}

export interface ProviderSlots {
	services: ProviderService[];
	capabilities: ProviderCapability[];
}

/**
 * PUT /api/providers/slots/{capability}. `dims` for embed only; `thinking` / `temperature` for chat only (`null` = not
 * sent); `api_key` omitted = keep the stored one.
 */
export interface ProviderInput {
	base_url: string;
	dialect: string;
	model: string;
	model_id: string | null;
	dims?: number | null;
	regions: string[];
	zdr: boolean;
	timeout_ms: number;
	concurrency: number;
	thinking?: boolean | null;
	temperature?: number | null;
	api_key?: string;
}

export interface ProviderErrorBody {
	error: { code: string; message: string };
}

const VIEW = keyMap<ProviderView>()({
	base_url: true,
	dialect: true,
	model: true,
	model_id: true,
	dims: true,
	regions: true,
	zdr: true,
	timeout_ms: true,
	concurrency: true,
	has_api_key: true,
	thinking: true,
	temperature: true,
	updated_at: true,
});
const DEFAULT = keyMap<ProviderDefault>()({ dialect: true, model: true, dims: true });
const CAPABILITY = keyMap<ProviderCapability>()({
	capability: true,
	owner: true,
	available: true,
	source: true,
	provider: true,
	default: true,
});
const SERVICE = keyMap<ProviderService>()({ name: true, status: true });
const ROOT = keyMap<ProviderSlots>()({ services: true, capabilities: true });

/** Key maps the slots fixture (providers/providers.json) is held to (tests/unit/providers.test.ts). */
export const PROVIDER_SHAPES = { ROOT, SERVICE, CAPABILITY, VIEW, DEFAULT } as const;
export const PROVIDER_VALUES = {
	owner: ['strata_rag', 'strata_ingest'],
	source: ['tenant', 'default', 'unconfigured', null],
	status: ['ok', 'unavailable', 'unconfigured'],
} as const;

// ---- per-capability rules ---------------------------------------------------------------------------------------

export interface CapabilityRule {
	/** The catalog key of the capability's name; null for a capability the page has no rule for. */
	labelKey: StringKey | null;
	/** The catalog key of its one-line purpose. */
	purposeKey: StringKey;
	/** Filled into the purpose; `{owner}` for a capability the page has no rule for. */
	purposeVars?: Record<string, string>;
	/** Dialects the owner implements for it. */
	dialects: string[];
	/** Upper bound for `timeout_ms`. */
	maxTimeoutMs: number;
	maxConcurrency: number;
	defaultTimeoutMs: number;
	defaultConcurrency: number;
	/** `dims` is sent and must be this value (embed only). */
	dims: number | null;
	/** `thinking` and `temperature` are offered and sent (chat only). */
	chatSettings: boolean;
}

/** strata_rag's bounds for a chat `temperature` (`providers::validate`). */
export const TEMPERATURE_RANGE = { min: 0, max: 2 } as const;

/**
 * strata_rag (#14, #16): one implemented dialect per capability (embed openai, rerank cohere, chat openai), tenant
 * timeout at most 30000 (embed) / 15000 (rerank) / 60000 (chat), dims 1024 (embed only), chat temperature 0..=2.
 * strata_ingest README (d0a439b): ocr mistral, vision and transcribe openai; timeout at most 300000 (ocr,
 * transcribe) / 110000 (vision), default 60000; concurrency 1..=64, default 4. The services stay the authority.
 */
export const CAPABILITY_RULES: Record<string, CapabilityRule> = {
	embed: {
		labelKey: 'admin.providers.cap.embed.label',
		purposeKey: 'admin.providers.cap.embed.purpose',
		dialects: ['openai'],
		maxTimeoutMs: 30_000,
		maxConcurrency: 256,
		defaultTimeoutMs: 30_000,
		defaultConcurrency: 8,
		dims: 1024,
		chatSettings: false,
	},
	rerank: {
		labelKey: 'admin.providers.cap.rerank.label',
		purposeKey: 'admin.providers.cap.rerank.purpose',
		dialects: ['cohere'],
		maxTimeoutMs: 15_000,
		maxConcurrency: 256,
		defaultTimeoutMs: 15_000,
		defaultConcurrency: 8,
		dims: null,
		chatSettings: false,
	},
	chat: {
		labelKey: 'admin.providers.cap.chat.label',
		purposeKey: 'admin.providers.cap.chat.purpose',
		dialects: ['openai'],
		maxTimeoutMs: 60_000,
		maxConcurrency: 256,
		defaultTimeoutMs: 60_000,
		defaultConcurrency: 8,
		dims: null,
		chatSettings: true,
	},
	ocr: {
		labelKey: 'admin.providers.cap.ocr.label',
		purposeKey: 'admin.providers.cap.ocr.purpose',
		dialects: ['mistral'],
		maxTimeoutMs: 300_000,
		maxConcurrency: 64,
		defaultTimeoutMs: 60_000,
		defaultConcurrency: 4,
		dims: null,
		chatSettings: false,
	},
	vision: {
		labelKey: 'admin.providers.cap.vision.label',
		purposeKey: 'admin.providers.cap.vision.purpose',
		dialects: ['openai'],
		maxTimeoutMs: 110_000,
		maxConcurrency: 64,
		defaultTimeoutMs: 60_000,
		defaultConcurrency: 4,
		dims: null,
		chatSettings: false,
	},
	transcribe: {
		labelKey: 'admin.providers.cap.transcribe.label',
		purposeKey: 'admin.providers.cap.transcribe.purpose',
		dialects: ['openai'],
		maxTimeoutMs: 300_000,
		maxConcurrency: 64,
		defaultTimeoutMs: 60_000,
		defaultConcurrency: 4,
		dims: null,
		chatSettings: false,
	},
};

/** A capability the page has no rule for yet: the services' own bounds. */
export function ruleFor(capability: string, owner: ProviderOwner): CapabilityRule {
	return (
		CAPABILITY_RULES[capability] ?? {
			labelKey: null,
			purposeKey: 'admin.providers.cap.unknown.purpose',
			purposeVars: { owner },
			dialects: ['openai'],
			maxTimeoutMs: owner === 'strata_rag' ? 30_000 : 300_000,
			maxConcurrency: owner === 'strata_rag' ? 256 : 64,
			defaultTimeoutMs: owner === 'strata_rag' ? 30_000 : 60_000,
			defaultConcurrency: owner === 'strata_rag' ? 8 : 4,
			dims: null,
			chatSettings: false,
		}
	);
}

/** The catalog key of the probe caveat, said wherever a provider is saved. */
export const PROBE_CAVEAT_KEY: StringKey = 'admin.providers.probe_caveat';

// ---- form -------------------------------------------------------------------------------------------------------

/**
 * The editable form. `api_key` is always blank to begin with: the stored key is never shown. `thinking` and
 * `temperature` (chat) stay `null` until set: `null` is sent as "not sent to the provider".
 */
export interface ProviderDraft {
	base_url: string;
	dialect: string;
	model: string;
	model_id: string;
	dims: number | null;
	regions: string;
	zdr: boolean;
	timeout_ms: number;
	concurrency: number;
	thinking: boolean | null;
	temperature: number | null;
	api_key: string;
}

export function draftFor(c: ProviderCapability): ProviderDraft {
	const r = ruleFor(c.capability, c.owner);
	const p = c.provider;
	if (p) {
		return {
			base_url: p.base_url,
			dialect: p.dialect,
			model: p.model,
			model_id: p.model_id ?? '',
			dims: r.dims === null ? null : (p.dims ?? r.dims),
			regions: p.regions.join(', '),
			zdr: p.zdr,
			timeout_ms: p.timeout_ms,
			concurrency: p.concurrency,
			thinking: r.chatSettings ? (p.thinking ?? null) : null,
			temperature: r.chatSettings ? (p.temperature ?? null) : null,
			api_key: '',
		};
	}
	return {
		base_url: '',
		dialect:
			c.default?.dialect && r.dialects.includes(c.default.dialect) ? c.default.dialect : r.dialects[0]!,
		model: '',
		model_id: '',
		dims: r.dims,
		regions: 'eu',
		zdr: true,
		timeout_ms: r.defaultTimeoutMs,
		concurrency: r.defaultConcurrency,
		thinking: null,
		temperature: null,
		api_key: '',
	};
}

/** Whether saving needs a key: nothing stored, or a new base_url (a stored key never goes to a new host). */
export function keyRequired(c: ProviderCapability, d: ProviderDraft): boolean {
	const p = c.provider;
	return !p || !p.has_api_key || p.base_url !== d.base_url.trim();
}

/** A number input that was emptied reads as `null`, `undefined` or NaN: all of them mean "not set". */
const setTemperature = (t: number | null | undefined): number | null =>
	typeof t === 'number' && !Number.isNaN(t) ? t : null;

const parseRegions = (s: string) =>
	s
		.split(',')
		.map((x) => x.trim().toLowerCase())
		.filter(Boolean);

/** Fails fast on what the owner would refuse anyway. Field name → message; empty = nothing found. */
export function validateDraft(
	c: ProviderCapability,
	d: ProviderDraft,
	tr: Translate = english,
): Record<string, string> {
	const r = ruleFor(c.capability, c.owner);
	const e: Record<string, string> = {};
	const url = d.base_url.trim();
	if (!url) e.base_url = tr('admin.providers.err.base_url');
	else if (!/^https:\/\/[^\s/?#]+[^\s?#]*$/u.test(url)) e.base_url = tr('admin.providers.err.base_url_https');
	if (!d.model.trim()) e.model = tr('admin.providers.err.model');
	if (!r.dialects.includes(d.dialect))
		e.dialect = tr('admin.providers.err.dialect', {
			dialects: r.dialects.join(tr('admin.providers.err.or')),
		});
	if (r.dims !== null && d.dims !== r.dims) e.dims = tr('admin.providers.err.dims', { dims: r.dims });
	if (parseRegions(d.regions).length === 0) e.regions = tr('admin.providers.err.regions');
	if (!Number.isInteger(d.timeout_ms) || d.timeout_ms < 1 || d.timeout_ms > r.maxTimeoutMs)
		e.timeout_ms = tr('admin.providers.err.timeout', { max: r.maxTimeoutMs });
	if (!Number.isInteger(d.concurrency) || d.concurrency < 1 || d.concurrency > r.maxConcurrency)
		e.concurrency = tr('admin.providers.err.concurrency', { max: r.maxConcurrency });
	const t = setTemperature(d.temperature);
	if (r.chatSettings && t !== null && (t < TEMPERATURE_RANGE.min || t > TEMPERATURE_RANGE.max))
		e.temperature = tr('admin.providers.err.temperature', {
			min: TEMPERATURE_RANGE.min,
			max: TEMPERATURE_RANGE.max,
		});
	if (keyRequired(c, d) && !d.api_key.trim())
		e.api_key = c.provider?.has_api_key
			? tr('admin.providers.err.api_key_new_url')
			: tr('admin.providers.err.api_key');
	return e;
}

/**
 * The PUT body: trimmed values, `dims` for embed only, `thinking` / `temperature` for chat only (`null` when not set),
 * `api_key` only when one was typed.
 */
export function toProviderInput(c: ProviderCapability, d: ProviderDraft): ProviderInput {
	const r = ruleFor(c.capability, c.owner);
	const input: ProviderInput = {
		base_url: d.base_url.trim(),
		dialect: d.dialect,
		model: d.model.trim(),
		model_id: d.model_id.trim() || null,
		regions: parseRegions(d.regions),
		zdr: d.zdr,
		timeout_ms: d.timeout_ms,
		concurrency: d.concurrency,
	};
	if (r.dims !== null) input.dims = d.dims;
	if (r.chatSettings) {
		input.thinking = d.thinking ?? null;
		input.temperature = setTemperature(d.temperature);
	}
	const key = d.api_key.trim();
	if (key) input.api_key = key;
	return input;
}

/** Which form field an owner's error code is about, so the message is shown next to it. */
export function errorField(code: string): keyof ProviderDraft | null {
	switch (code) {
		case 'region_not_allowed':
			return 'regions';
		case 'zdr_required':
			return 'zdr';
		case 'dims_must_be_1024':
			return 'dims';
		case 'dialect_not_allowed':
			return 'dialect';
		case 'provider_host_not_allowed':
			return 'base_url';
		case 'api_key_required':
			return 'api_key';
		default:
			return null;
	}
}

/** Table cell for the source column. */
export function sourceLabel(c: ProviderCapability, tr: Translate = english): { word: string; label: string } {
	if (!c.available)
		return {
			word: 'unavailable',
			label: tr('admin.providers.source.unavailable', { owner: c.owner }),
		};
	switch (c.source) {
		case 'tenant':
			return { word: 'ok', label: tr('admin.providers.source.tenant') };
		case 'default':
			return { word: 'idle', label: tr('admin.providers.source.default') };
		default:
			return { word: 'warn', label: tr('admin.providers.source.none') };
	}
}
