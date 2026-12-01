// web/tests/unit/i18n-scan.test.ts
// The regression gate for the i18n extraction: every user-visible literal in the Admin/operator
// surfaces must be a catalog lookup. Text nodes and the four user-visible attributes are scanned
// with the Svelte compiler's AST (not a regex), so an expression tag (`{t(...)}`) is correctly
// not a literal. The allowlist is reviewed: brands, technical tokens and symbols only.
import { parse } from 'svelte/compiler';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

const ROOTS = ['src/routes/admin', 'src/routes/console', 'src/lib/ui', 'src/lib/console'];
const ATTRS = new Set(['aria-label', 'title', 'placeholder', 'alt']);
/** Reviewed allowlist: brands, protocol tokens, glyphs and placeholder examples. */
const ALLOW = new Map<string, string>([
	['Care Bus', 'brand'],
	['MCP', 'protocol brand'],
	['RAG', 'protocol brand'],
	['Laya', 'brand'],
	['Telegram', 'channel brand'],
	['Slack', 'channel brand'],
	['Teams', 'channel brand'],
	['WhatsApp', 'channel brand'],
	['—', 'glyph'],
	['·', 'glyph'],
	['…', 'glyph'],
	['×', 'glyph'],
	['←', 'glyph'],
	['→', 'glyph'],
	['↓', 'glyph'],
	['↑', 'glyph'],
	['#support', 'demo channel name'],
	// API codes, paths, field names, role/use codes: values the server defines.
	['noul', 'answer-shape code'],
	['choice', 'answer-shape code'],
	['score', 'answer-shape code'],
	['action_type', 'API field'],
	['DISCARDED', 'API status code'],
	['signup_not_configured', 'API code'],
	['external_llm_not_allowed', 'API code'],
	['qualify', 'provider use code'],
	['research', 'provider use code'],
	['research_write', 'provider use code'],
	['gates', 'provider use code'],
	['tenant_admin', 'role code'],
	['tenant_user', 'role code'],
	['CAREBUS_SIGNUP_ENABLED', 'environment variable'],
	['XADD', 'Redis command'],
	['GET /api/procedures/', 'API path'],
	['/versions/', 'API path'],
	['.eligible', 'API path'],
	['query', 'eval field name'],
	['expected_document', 'eval field name'],
	['expected_text', 'eval field name'],
	['expected_document_ids', 'eval field name'],
	['expected_chunk_ids', 'eval field name'],
	['expected_leaf', 'eval field name'],
	['CSV', 'file format'],
	['XLSX', 'file format'],
	// Placeholder examples: identifiers and URLs the user replaces.
	['orders-api', 'example id'],
	['oms', 'example system'],
	['carebus-demo/backends-token', 'example secret reference'],
	['Order.order_id', 'example ontology attribute'],
	['delivery', 'example value'],
	['order_issue_refund', 'example procedure version'],
	['order_issue_refund, order_create_rma', 'example procedure versions'],
	['emergency', 'example value'],
	['return', 'example value'],
	['retail:order-support:returns', 'example procedure key'],
	['help.example.nl', 'example host'],
	['/help/', 'example path'],
	['/archive/', 'example path'],
	['https://api.example.nl/v2/customers', 'example URL'],
	['https://api.example.eu/v1', 'example URL'],
	['http://llm-gateway:8000/v1', 'example URL'],
	['X-Api-Key', 'example header'],
	['eu', 'example region'],
	['jev-latest, local-llm', 'example model list'],
]);

interface Finding {
	file: string;
	where: string;
	text: string;
}

function walk(node: unknown, file: string, out: Finding[]): void {
	if (!node || typeof node !== 'object') return;
	const n = node as Record<string, unknown>;
	if (n.type === 'Text' && typeof n.data === 'string') {
		const text = n.data.trim();
		if (text && /[A-Za-z]{2,}/.test(text) && !ALLOW.has(text)) {
			out.push({ file, where: 'text', text });
		}
	}
	if (n.type === 'Attribute' && typeof n.name === 'string' && ATTRS.has(n.name)) {
		if (Array.isArray(n.value)) {
			const text = n.value
				.filter((v): v is { type: string; data: string } => !!v && v.type === 'Text')
				.map((v) => v.data)
				.join('')
				.trim();
			if (text && /[A-Za-z]{2,}/.test(text) && !ALLOW.has(text)) {
				out.push({ file, where: n.name, text });
			}
		}
	}
	// Attribute values are data (class names, ids) unless one of the four above; never scan them.
	if (n.type === 'Attribute') return;
	for (const [key, value] of Object.entries(n)) {
		if (key === 'parent' || key === 'loc') continue;
		if (Array.isArray(value)) for (const child of value) walk(child, file, out);
		else if (value && typeof value === 'object') walk(value, file, out);
	}
}

function files(dir: string): string[] {
	const out: string[] = [];
	for (const name of readdirSync(dir)) {
		const path = join(dir, name);
		if (statSync(path).isDirectory()) out.push(...files(path));
		else if (name.endsWith('.svelte')) out.push(path);
	}
	return out;
}

describe('admin/console literals', () => {
	it('routes every user-visible literal through the catalog', () => {
		const findings: Finding[] = [];
		for (const root of ROOTS) {
			for (const file of files(root)) {
				// The root shell is excluded: its one literal is the Care Bus brand and its
				// pre-auth states cannot know a tenant language.
				const ast = parse(readFileSync(file, 'utf8'), { modern: true });
				walk(ast.fragment, file, findings);
			}
		}
		const report = findings.map((f) => `${f.file}: ${f.where} ${JSON.stringify(f.text)}`);
		expect(report, `unwrapped literals:\n${report.join('\n')}`).toEqual([]);
	});
});
