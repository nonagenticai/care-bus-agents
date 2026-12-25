// Tenant services contract v1 (`docs/contracts/tenant-services/v1/{contract.md,catalogue.json}`).
//
// Every canonical service is BYO: a missing model row is `unconfigured` (never a platform default or
// environment fallback); a missing strata row uses the deployment's `standard_dependency`. A token is
// write-only: reads expose `token_present` only and no response ever carries the token.
//
// The types mirror the contract's DTO JSON shapes; SERVICE_DEFINITIONS mirrors catalogue.json and is
// held to it by tests/unit/services.test.ts. The fixtures in src/lib/api/fixtures/services/ are
// checked against SERVICE_SHAPES.
import { english } from '$lib/i18n/messages';
import type { StringKey, Translate } from '$lib/i18n/messages';
import { keyMap } from './shapes';

export type { Translate };

/** Catalogue order (catalogue.json `services[].key`). */
export const SERVICE_KEYS = [
	'llm_small',
	'llm_medium',
	'llm_large',
	'decision_model',
	'embedding',
	'reranker',
	'vlm',
	'ocr',
	'asr',
	'tts',
	'image_gen',
	'video_gen',
	'unlimited_svg',
	'jeveration',
	'docling',
	'media_discovery',
	'strata_rag',
	'strata_ingest',
] as const;
export type ServiceKey = (typeof SERVICE_KEYS)[number];

export type ServiceSource = 'tenant' | 'standard_dependency' | 'unconfigured';
export type ProbeSource = 'draft' | ServiceSource;
export type ProbeState =
	| 'reachable'
	| 'unauthorized'
	| 'unexpected_status'
	| 'unreachable'
	| 'destination_not_allowed'
	| 'unconfigured';

export const PROBE_STATES: readonly ProbeState[] = [
	'reachable',
	'unauthorized',
	'unexpected_status',
	'unreachable',
	'destination_not_allowed',
	'unconfigured',
];

/** Read shape (`GET /api/services/{service}`, each item of `GET /api/services`, PUT/DELETE reply). */
export interface ServiceView {
	service: ServiceKey;
	source: ServiceSource;
	destination_url: string | null;
	provider: string | null;
	api_format: string | null;
	model: string | null;
	token_present: boolean;
	settings: Record<string, unknown>;
}

/** List shape (`GET /api/services`), in catalogue order. */
export interface ServiceListOut {
	services: ServiceView[];
}

/** Write body (`PUT /api/services/{service}`). Unknown fields are refused; settings is closed. */
export interface ServiceWrite {
	destination_url?: string;
	provider?: string;
	api_format?: string;
	model?: string;
	token?: string;
	clear_token?: boolean;
	settings?: Record<string, unknown>;
}

/** Test body (`POST /api/services/{service}/test`): optional draft overrides; never persisted or echoed. */
export interface ServiceTestIn {
	destination_url?: string;
	token?: string;
	provider?: string;
	api_format?: string;
	model?: string;
	settings?: Record<string, unknown>;
}

/** Probe result (`POST /api/services/{service}/test`). */
export interface ServiceProbeOut {
	service: string;
	source: ProbeSource;
	destination_url: string | null;
	state: ProbeState;
	http_status: number | null;
	status_class: string | null;
	latency_ms: number | null;
	detail: string | null;
}

/** One field issue inside an RFC 9457 problem (`errors[]`). */
export interface ServiceErrorField {
	field: string;
	code: string;
	detail: string;
}
/** RFC 9457 problem details for `/api/services*` errors (`application/problem+json`). */
export interface ServiceProblem {
	type: string;
	title: string;
	status: number;
	detail: string;
	instance?: string | null;
	request_id?: string | null;
	errors?: ServiceErrorField[];
}

const VIEW = keyMap<ServiceView>()({
	service: true,
	source: true,
	destination_url: true,
	provider: true,
	api_format: true,
	model: true,
	token_present: true,
	settings: true,
});
const LIST = keyMap<ServiceListOut>()({ services: true });
const PROBE = keyMap<ServiceProbeOut>()({
	service: true,
	source: true,
	destination_url: true,
	state: true,
	http_status: true,
	status_class: true,
	latency_ms: true,
	detail: true,
});
const ERROR_FIELD = keyMap<ServiceErrorField>()({ field: true, code: true, detail: true });
const PROBLEM = keyMap<ServiceProblem>()({
	type: true,
	title: true,
	status: true,
	detail: true,
	instance: 'optional-null',
	request_id: 'optional-null',
	errors: 'optional',
});

/** Key maps the services fixtures are held to (tests/unit/services.test.ts). */
export const SERVICE_SHAPES = {
	LIST,
	VIEW,
	PROBE,
	ERROR_FIELD,
	PROBLEM,
} as const;

// ---- catalogue -------------------------------------------------------------------------------------------------

export type ServiceGroup = 'llm' | 'decision' | 'models' | 'strata';

export interface ServiceGroupDefinition {
	key: ServiceGroup;
	titleKey: StringKey;
	services: readonly ServiceKey[];
}

/** The four groups of the admin page, in catalogue order; strata rows are last. */
export const SERVICE_GROUPS: readonly ServiceGroupDefinition[] = [
	{
		key: 'llm',
		titleKey: 'admin.services.group.llm',
		services: ['llm_small', 'llm_medium', 'llm_large'],
	},
	{ key: 'decision', titleKey: 'admin.services.group.decision', services: ['decision_model'] },
	{
		key: 'models',
		titleKey: 'admin.services.group.models',
		services: [
			'embedding',
			'reranker',
			'vlm',
			'ocr',
			'asr',
			'tts',
			'image_gen',
			'video_gen',
			'unlimited_svg',
			'jeveration',
			'docling',
			'media_discovery',
		],
	},
	{ key: 'strata', titleKey: 'admin.services.group.strata', services: ['strata_rag', 'strata_ingest'] },
];

export interface ServiceSettingSchema {
	type: 'integer' | 'string';
	minimum?: number;
	maximum?: number;
	minLength?: number;
	maxLength?: number;
}

export interface ServiceDefinition {
	key: ServiceKey;
	/** Catalogue label. */
	label: string;
	group: ServiceGroup;
	/** Catalogue `provider_label`: null when the service has no provider field. */
	providerLabel: string | null;
	formats: readonly string[];
	requiredFields: readonly string[];
	optionalFields: readonly string[];
	requiredAnyOf: readonly string[];
	closedFieldValues: Readonly<Record<string, readonly string[]>>;
	defaultModel: string | null;
	defaultModelFormat: string | null;
	settings: Readonly<Record<string, ServiceSettingSchema>>;
	strataStandardDependency: boolean;
}

const LLM_FORMATS = [
	'openai_chat',
	'inference_router',
	'anthropic_messages',
	'google_generate_content',
] as const;
const LLM_REQUIRED = ['provider', 'api_format', 'destination_url', 'model', 'token'] as const;

/** Mirror of catalogue.json `services`, in the same catalogue order. */
export const SERVICE_DEFINITIONS: Record<ServiceKey, ServiceDefinition> = {
	llm_small: {
		key: 'llm_small',
		label: 'Small LLM',
		group: 'llm',
		providerLabel: 'Provider',
		formats: LLM_FORMATS,
		requiredFields: LLM_REQUIRED,
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	llm_medium: {
		key: 'llm_medium',
		label: 'Medium LLM',
		group: 'llm',
		providerLabel: 'Provider',
		formats: LLM_FORMATS,
		requiredFields: LLM_REQUIRED,
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	llm_large: {
		key: 'llm_large',
		label: 'Large LLM',
		group: 'llm',
		providerLabel: 'Provider',
		formats: LLM_FORMATS,
		requiredFields: LLM_REQUIRED,
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	decision_model: {
		key: 'decision_model',
		label: 'Decision model',
		group: 'decision',
		providerLabel: 'Provider',
		formats: [...LLM_FORMATS, 'systemone_jev'],
		requiredFields: LLM_REQUIRED,
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: 'jev-latest',
		defaultModelFormat: 'systemone_jev',
		settings: {},
		strataStandardDependency: false,
	},
	embedding: {
		key: 'embedding',
		label: 'Embeddings',
		group: 'models',
		providerLabel: null,
		formats: ['openai_embeddings'],
		requiredFields: ['destination_url', 'token', 'model'],
		optionalFields: ['settings.dimensions'],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: { dimensions: { type: 'integer', minimum: 1 } },
		strataStandardDependency: false,
	},
	reranker: {
		key: 'reranker',
		label: 'Reranker',
		group: 'models',
		providerLabel: null,
		formats: ['cohere_rerank'],
		requiredFields: ['destination_url', 'token', 'model'],
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	vlm: {
		key: 'vlm',
		label: 'Vision model',
		group: 'models',
		providerLabel: null,
		formats: ['openai_chat'],
		requiredFields: ['destination_url', 'token', 'model'],
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	ocr: {
		key: 'ocr',
		label: 'OCR',
		group: 'models',
		providerLabel: null,
		formats: ['/v1/ocr'],
		requiredFields: ['destination_url', 'token', 'model'],
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	asr: {
		key: 'asr',
		label: 'Speech to text',
		group: 'models',
		providerLabel: null,
		formats: ['/v1/audio/transcriptions'],
		requiredFields: ['destination_url', 'token', 'model'],
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	tts: {
		key: 'tts',
		label: 'Text to speech',
		group: 'models',
		providerLabel: null,
		formats: ['/api/tts/synthesize'],
		requiredFields: ['destination_url', 'token', 'model'],
		optionalFields: ['settings.voice', 'settings.language'],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {
			voice: { type: 'string', minLength: 1, maxLength: 200 },
			language: { type: 'string', minLength: 1, maxLength: 200 },
		},
		strataStandardDependency: false,
	},
	image_gen: {
		key: 'image_gen',
		label: 'Image generation',
		group: 'models',
		providerLabel: null,
		formats: ['/v1/images/generations'],
		requiredFields: ['destination_url', 'model'],
		optionalFields: ['token', 'settings.size'],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: { size: { type: 'string', minLength: 1, maxLength: 200 } },
		strataStandardDependency: false,
	},
	video_gen: {
		key: 'video_gen',
		label: 'Video generation',
		group: 'models',
		providerLabel: 'Provider dialect',
		formats: ['/v1/videos'],
		requiredFields: ['destination_url', 'token', 'provider', 'model'],
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: { provider: ['kling', 'runway', 'veo', 'sora', 'seedance'] },
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	unlimited_svg: {
		key: 'unlimited_svg',
		label: 'SVG generation',
		group: 'models',
		providerLabel: null,
		formats: ['/api/svg'],
		requiredFields: ['destination_url'],
		optionalFields: ['token'],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	jeveration: {
		key: 'jeveration',
		label: 'Jeveration',
		group: 'models',
		providerLabel: null,
		formats: ['/v1/text-to-image', '/v1/image-to-image', '/v1/dense'],
		requiredFields: ['destination_url', 'token'],
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	docling: {
		key: 'docling',
		label: 'Docling conversion',
		group: 'models',
		providerLabel: null,
		formats: ['/v1/convert/file'],
		requiredFields: ['destination_url'],
		optionalFields: ['token'],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	media_discovery: {
		key: 'media_discovery',
		label: 'Media discovery',
		group: 'models',
		providerLabel: null,
		formats: ['native'],
		requiredFields: ['destination_url', 'token'],
		optionalFields: [],
		requiredAnyOf: [],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: false,
	},
	strata_rag: {
		key: 'strata_rag',
		label: 'Strata RAG',
		group: 'strata',
		providerLabel: null,
		formats: ['native'],
		requiredFields: [],
		optionalFields: ['destination_url', 'token'],
		requiredAnyOf: ['destination_url', 'token'],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: true,
	},
	strata_ingest: {
		key: 'strata_ingest',
		label: 'Strata ingest',
		group: 'strata',
		providerLabel: null,
		formats: ['native'],
		requiredFields: [],
		optionalFields: ['destination_url', 'token'],
		requiredAnyOf: ['destination_url', 'token'],
		closedFieldValues: {},
		defaultModel: null,
		defaultModelFormat: null,
		settings: {},
		strataStandardDependency: true,
	},
};

export const isStrata = (def: ServiceDefinition): boolean => def.strataStandardDependency;
export const hasProvider = (def: ServiceDefinition): boolean => def.providerLabel !== null;
export const hasModel = (def: ServiceDefinition): boolean =>
	def.requiredFields.includes('model') || def.defaultModel !== null;
export const tokenRequired = (def: ServiceDefinition): boolean => def.requiredFields.includes('token');

/** UI group of a catalogue service (the four groups of the admin page). */
export function groupFor(key: ServiceKey): ServiceGroup {
	return SERVICE_DEFINITIONS[key].group;
}

/** All services in catalogue order (flattening the four UI groups). */
export const CATALOGUE_ORDER: readonly ServiceKey[] = SERVICE_GROUPS.flatMap((g) => g.services);

// ---- read/write helpers ----------------------------------------------------------------------------------------

export function sourceWord(source: ServiceSource): 'ok' | 'idle' | 'warn' {
	return source === 'tenant' ? 'ok' : source === 'standard_dependency' ? 'idle' : 'warn';
}

export function probeWord(state: ProbeState): 'ok' | 'err' | 'warn' {
	if (state === 'reachable') return 'ok';
	if (state === 'unconfigured') return 'warn';
	return 'err';
}

export const PROBE_STATE_KEYS: Record<ProbeState, StringKey> = {
	reachable: 'admin.services.probe.reachable',
	unauthorized: 'admin.services.probe.unauthorized',
	unexpected_status: 'admin.services.probe.unexpected_status',
	unreachable: 'admin.services.probe.unreachable',
	destination_not_allowed: 'admin.services.probe.destination_not_allowed',
	unconfigured: 'admin.services.probe.unconfigured',
};

export const SOURCE_KEYS: Record<ServiceSource, StringKey> = {
	tenant: 'admin.services.source.tenant',
	standard_dependency: 'admin.services.source.standard_dependency',
	unconfigured: 'admin.services.source.unconfigured',
};

/** The editable row form. `token` always starts blank: a stored token is never shown. */
export interface ServiceDraft {
	destination_url: string;
	provider: string;
	api_format: string;
	model: string;
	token: string;
	clearToken: boolean;
	settings: Record<string, string>;
}

/** The format a new/empty row opens with: the catalogue default, else the first format. */
export function defaultFormat(def: ServiceDefinition): string {
	if (def.defaultModelFormat && def.formats.includes(def.defaultModelFormat)) return def.defaultModelFormat;
	return def.formats[0] ?? '';
}

/** The editable form for a service view; the token is never filled in. */
export function serviceDraftFor(def: ServiceDefinition, view: ServiceView): ServiceDraft {
	const format =
		view.api_format && def.formats.includes(view.api_format) ? view.api_format : defaultFormat(def);
	const model = view.model ?? (def.defaultModel && format === def.defaultModelFormat ? def.defaultModel : '');
	const settings: Record<string, string> = {};
	for (const prop of Object.keys(def.settings)) {
		const value = view.settings?.[prop];
		settings[prop] = value === undefined || value === null ? '' : String(value);
	}
	return {
		destination_url: view.destination_url ?? '',
		provider: view.provider ?? '',
		api_format: format,
		model,
		token: '',
		clearToken: false,
		settings,
	};
}

export type ServiceFieldErrorKey = string;
export type ServiceErrors = Partial<Record<ServiceFieldErrorKey, string>>;

// ---- destination URL validation (destination-policy.json) -----------------------------------------------------

function ipv4Parts(host: string): [number, number, number, number] | null {
	const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/u.exec(host);
	if (!m) return null;
	const nums = m.slice(1).map(Number);
	if (nums.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) return null;
	return [nums[0]!, nums[1]!, nums[2]!, nums[3]!];
}

/** Refused IPv4 literals: loopback, link-local/metadata, unspecified, multicast and reserved (destination-policy.json). */
function ipv4Refused([a, b, c]: [number, number, number, number]): boolean {
	return (
		a === 0 || // unspecified 0.0.0.0/8
		a === 127 || // loopback 127.0.0.0/8
		(a === 169 && b === 254) || // link-local / metadata 169.254.0.0/16
		a >= 224 || // multicast 224.0.0.0/4 and reserved 240.0.0.0/4
		(a === 192 && b === 0 && c === 0) || // 192.0.0.0/24 IETF protocol assignments
		(a === 192 && b === 0 && c === 2) || // 192.0.2.0/24 documentation
		(a === 192 && b === 88 && c === 99) || // 192.88.99.0/24 6to4 relay anycast
		(a === 198 && (b === 18 || b === 19)) || // 198.18.0.0/15 benchmarking
		(a === 198 && b === 51 && c === 100) || // 198.51.100.0/24 documentation
		(a === 203 && b === 0 && c === 113) // 203.0.113.0/24 documentation
	);
}

/** The 8 segments of an IPv6 literal (hex pieces, at most one `::`, optional embedded IPv4). */
function v6Segments(raw: string): number[] | null {
	const parts = raw.split('::');
	if (parts.length > 2) return null;
	const parsePart = (p: string): number[] | null => {
		if (!p) return [];
		const out: number[] = [];
		for (const piece of p.split(':')) {
			if (piece.includes('.')) {
				const v4 = ipv4Parts(piece);
				if (!v4) return null;
				out.push((v4[0] << 8) | v4[1], (v4[2] << 8) | v4[3]);
			} else {
				if (!/^[0-9a-f]{1,4}$/iu.test(piece)) return null;
				out.push(parseInt(piece, 16));
			}
		}
		return out;
	};
	const head = parsePart(parts[0] ?? '');
	const tail = parts.length === 2 ? parsePart(parts[1] ?? '') : [];
	if (!head || !tail) return null;
	const fill = parts.length === 2 ? 8 - head.length - tail.length : 0;
	if (fill < 0) return null;
	const segs = [...head, ...new Array<number>(fill).fill(0), ...tail];
	return segs.length === 8 ? segs : null;
}

/** Refused IPv6 literals: loopback, link-local, metadata, unspecified, multicast and reserved (destination-policy.json). */
function ipv6Refused(segs: number[]): boolean {
	const [s0 = 0, s1 = 0, s2 = 0, s3 = 0, s4 = 0, s5 = 0, s6 = 0, s7 = 0] = segs;
	const allZero = segs.every((x) => x === 0);
	if (allZero) return true; // ::
	if (s0 === 0 && s1 === 0 && s2 === 0 && s3 === 0 && s4 === 0 && s5 === 0 && s6 === 0 && s7 === 1)
		return true; // ::1
	if (s0 === 0 && s1 === 0 && s2 === 0 && s3 === 0 && s4 === 0 && s5 === 0xffff) {
		const hi = s6;
		const lo = s7;
		return ipv4Refused([hi >> 8, hi & 0xff, lo >> 8, lo & 0xff]); // IPv4-mapped as IPv4
	}
	if (s0 === 0x64 && s1 === 0xff9b && s2 === 0 && s3 === 0 && s4 === 0 && s5 === 0) {
		const hi = s6;
		const lo = s7;
		return ipv4Refused([hi >> 8, hi & 0xff, lo >> 8, lo & 0xff]); // NAT64 embedded IPv4
	}
	if (
		s0 === 0xfd00 &&
		s1 === 0x0ec2 &&
		s2 === 0 &&
		s3 === 0 &&
		s4 === 0 &&
		s5 === 0 &&
		s6 === 0 &&
		s7 === 0x0254
	)
		return true; // fd00:ec2::254 (IPv6 metadata)
	if ((s0 & 0xffc0) === 0xfe80) return true; // fe80::/10 link-local
	if ((s0 & 0xff00) === 0xff00) return true; // ff00::/8 multicast
	if (s0 === 0 && s1 === 0 && s2 === 0 && s3 === 0 && s4 === 0 && s5 === 0) return true; // ::/96 IPv4-compatible
	if (s0 === 0x0100 && s1 === 0 && s2 === 0 && s3 === 0) return true; // 100::/64 discard-only
	if (s0 === 0x2001 && s1 === 0) return true; // 2001::/32 Teredo
	if (s0 === 0x2001 && s1 === 0x0db8) return true; // 2001:db8::/32 documentation
	if (s0 === 0x2002) return true; // 2002::/16 6to4
	if ((s0 & 0xffc0) === 0xfec0) return true; // fec0::/10 site-local
	return false;
}

function hostRefused(hostname: string): boolean {
	const host = hostname.replace(/\.+$/u, '').toLowerCase();
	if (host === 'localhost' || host.endsWith('.localhost')) return true;
	if (host === 'internal') return true; // bare host `internal`; only the `.internal` suffix is allowed
	if (host.startsWith('[') && host.endsWith(']')) {
		const segs = v6Segments(host.slice(1, -1));
		return !segs || ipv6Refused(segs);
	}
	const v4 = ipv4Parts(host);
	if (v4) return ipv4Refused(v4);
	return false;
}

/**
 * The destination-policy.json URL rule the browser can apply before sending: HTTPS only, no userinfo,
 * no fragment, and refused literal loopback/link-local/unspecified/multicast/metadata/reserved
 * addresses and bare host `internal`. RFC1918, Tailscale, IPv6 ULA, `*.internal`, `api.nonagentic.ai`
 * and public hosts are allowed; a query string is allowed; DNS resolution and address pinning stay
 * server-side. Returns the problem, or '' when the URL is acceptable.
 */
export function destinationUrlProblem(raw: string, tr: Translate = english): string {
	const s = raw.trim();
	if (!s) return tr('admin.services.err.url_enter');
	if (/\s/u.test(s)) return tr('admin.services.err.url_spaces');
	let u: URL;
	try {
		u = new URL(s);
	} catch {
		return tr('admin.services.err.url_not_url');
	}
	if (u.protocol !== 'https:') return tr('admin.services.err.url_https');
	if (!u.hostname) return tr('admin.services.err.url_not_url');
	const authority = /^[a-z][a-z0-9+.-]*:\/\/([^/?#]*)/iu.exec(s)?.[1] ?? '';
	if (u.username || u.password || authority.includes('@')) return tr('admin.services.err.url_credentials');
	if (s.includes('#')) return tr('admin.services.err.url_fragment');
	if (hostRefused(u.hostname)) return tr('admin.services.err.url_refused');
	return '';
}

// ---- settings, validation and request bodies --------------------------------------------------------------------

export function settingsProblem(
	def: ServiceDefinition,
	raw: Record<string, string>,
	prop: string,
	tr: Translate = english,
): string {
	const schema = def.settings[prop];
	if (!schema) return '';
	const value = (raw[prop] ?? '').trim();
	if (!value) return '';
	if (schema.type === 'integer') {
		if (!/^-?\d+$/u.test(value)) return tr('admin.services.err.settings_integer');
		const n = Number(value);
		if (!Number.isSafeInteger(n)) return tr('admin.services.err.settings_integer');
		if (schema.minimum !== undefined && n < schema.minimum)
			return tr('admin.services.err.settings_min', { min: schema.minimum });
		if (schema.maximum !== undefined && n > schema.maximum)
			return tr('admin.services.err.settings_max', { max: schema.maximum });
	} else {
		if (schema.minLength !== undefined && value.length < schema.minLength)
			return tr('admin.services.err.settings_min_length', { min: schema.minLength });
		if (schema.maxLength !== undefined && value.length > schema.maxLength)
			return tr('admin.services.err.settings_max_length', { max: schema.maxLength });
	}
	return '';
}

/** Only the closed settings_schema keys, with integer values parsed; blank inputs are omitted. */
export function settingsValue(def: ServiceDefinition, raw: Record<string, string>): Record<string, unknown> {
	const out: Record<string, unknown> = {};
	for (const [prop, schema] of Object.entries(def.settings)) {
		const value = (raw[prop] ?? '').trim();
		if (!value) continue;
		out[prop] = schema.type === 'integer' ? Number(value) : value;
	}
	return out;
}

function requiredLabel(field: string, tr: Translate): string {
	switch (field) {
		case 'provider':
			return tr('admin.services.col.provider');
		case 'api_format':
			return tr('admin.services.col.format');
		case 'destination_url':
			return tr('admin.services.col.destination');
		case 'model':
			return tr('admin.services.col.model');
		case 'token':
			return tr('admin.services.col.token');
		default:
			return field;
	}
}

/**
 * Field validation from catalogue.json's required_fields / closed_field_values / formats /
 * settings_schema. The server stays the authority. `forSave`: required fields, first-save token;
 * false (Test): only malformed draft values.
 */
export function validateServiceDraft(
	def: ServiceDefinition,
	draft: ServiceDraft,
	view: ServiceView,
	forSave = true,
	tr: Translate = english,
): ServiceErrors {
	const e: ServiceErrors = {};
	const url = draft.destination_url.trim();
	if (url) {
		const problem = destinationUrlProblem(url, tr);
		if (problem) e.destination_url = problem;
	} else if (forSave) {
		if (isStrata(def)) {
			// A blank destination_url is not a carrier: the PUT needs a token typed (a token-only
			// override clears the stored URL; blank/null URL alone is refused by the server).
			const hasToken = !draft.clearToken && draft.token.trim().length > 0;
			if (!hasToken) e.destination_url = tr('admin.services.err.strata_any');
		} else if (def.requiredFields.includes('destination_url')) {
			e.destination_url = tr('admin.services.err.required', {
				field: requiredLabel('destination_url', tr),
			});
		}
	}

	if (hasProvider(def)) {
		const provider = draft.provider.trim();
		const closed = def.closedFieldValues.provider;
		if (!provider && forSave && def.requiredFields.includes('provider'))
			e.provider = tr('admin.services.err.required', { field: requiredLabel('provider', tr) });
		else if (provider && closed && !closed.includes(provider)) e.provider = tr('admin.services.err.provider');
	}

	if (draft.api_format && !def.formats.includes(draft.api_format))
		e.api_format = tr('admin.services.err.format');
	else if (!draft.api_format && def.formats.length > 0)
		e.api_format = tr('admin.services.err.required', { field: requiredLabel('api_format', tr) });

	const modelDefaulted =
		def.defaultModel !== null && draft.api_format === def.defaultModelFormat && def.key === 'decision_model';
	if (
		hasModel(def) &&
		forSave &&
		def.requiredFields.includes('model') &&
		!draft.model.trim() &&
		!modelDefaulted
	)
		e.model = tr('admin.services.err.required', { field: requiredLabel('model', tr) });

	const token = draft.token.trim();
	if (draft.clearToken && token) e.token = tr('admin.services.err.clear_conflict');
	else if (tokenRequired(def)) {
		if (forSave && !view.token_present && !token) e.token = tr('admin.services.err.token_required');
	}

	for (const prop of Object.keys(def.settings)) {
		const problem = settingsProblem(def, draft.settings, prop, tr);
		if (problem) e[`settings.${prop}`] = problem;
	}
	return e;
}

/**
 * PUT /api/services/{service}: blank token is omitted (preserves); clearToken sends clear_token: true.
 * A blank destination_url is sent as the clearing signal (for strata it clears the stored override URL
 * so a token-only override resolves the deployment URL); a blank model is omitted so the server
 * default (decision_model systemone_jev -> jev-latest) applies.
 */
export function toServiceWrite(def: ServiceDefinition, draft: ServiceDraft): ServiceWrite {
	const body: ServiceWrite = {};
	const url = draft.destination_url.trim();
	body.destination_url = url;
	if (hasProvider(def)) body.provider = draft.provider.trim();
	if (draft.api_format) body.api_format = draft.api_format;
	const model = draft.model.trim();
	if (hasModel(def) && model) body.model = model;
	body.settings = settingsValue(def, draft.settings);
	if (draft.clearToken) body.clear_token = true;
	else if (draft.token.trim()) body.token = draft.token.trim();
	return body;
}

function sameSettings(a: Record<string, unknown>, b: Record<string, unknown>): boolean {
	const keys = Object.keys(a);
	return keys.length === Object.keys(b).length && keys.every((key) => key in b && a[key] === b[key]);
}

/**
 * POST /api/services/{service}/test: only fields the operator actually changed from the loaded
 * view are sent (plus a typed draft token). A probe with no edits sends `{}` so the server keeps
 * the stored / standard-dependency source instead of marking the probe `draft`.
 */
export function toServiceTestInput(
	def: ServiceDefinition,
	draft: ServiceDraft,
	view: ServiceView,
): ServiceTestIn {
	const input: ServiceTestIn = {};
	const url = draft.destination_url.trim();
	if (url && url !== (view.destination_url ?? '')) input.destination_url = url;
	if (hasProvider(def)) {
		const provider = draft.provider.trim();
		if (provider && provider !== (view.provider ?? '')) input.provider = provider;
	}
	const effectiveFormat = view.api_format ?? defaultFormat(def);
	if (draft.api_format && draft.api_format !== effectiveFormat) input.api_format = draft.api_format;
	if (hasModel(def)) {
		const model = draft.model.trim();
		const defaultedModel =
			def.defaultModel !== null && draft.api_format === def.defaultModelFormat ? def.defaultModel : '';
		const effectiveModel = view.model ?? defaultedModel;
		if (model && model !== effectiveModel) input.model = model;
	}
	if (!draft.clearToken && draft.token.trim()) input.token = draft.token.trim();
	const settings = settingsValue(def, draft.settings);
	if (!sameSettings(settings, view.settings ?? {})) input.settings = settings;
	return input;
}

/** The unconfigured fallback row when a list item is absent (never happens in a contract-complete list). */
export function emptyServiceView(def: ServiceDefinition): ServiceView {
	return {
		service: def.key,
		source: def.strataStandardDependency ? 'standard_dependency' : 'unconfigured',
		destination_url: null,
		provider: null,
		api_format: null,
		model: null,
		token_present: false,
		settings: {},
	};
}
