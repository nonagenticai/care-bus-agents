// web/tests/unit/proof-runner.test.ts
// The proof Job is manual, so nothing in carebus CI used to exercise proof/run.mjs itself: its
// corpus floor could be deleted or lowered and every other gate stays green. This runs the runner
// on a weakened corpus — one kind at a time — and asserts it fails before any prover or BDD call.
//
// The floors below are the APPROVED POLICY, pinned here on purpose: a corpus one vector short of
// any kind must fail the runner, so lowering a floor in proof/run.mjs (or removing the gate) is a
// red test, not a silent weakening. Raising the policy passes only once the corpus has the vectors.
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { describe, expect, it } from 'vitest';

const WEB = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const REPO = join(WEB, '..');
const VECTORS = join(REPO, 'proof', 'vectors', 'carebus-vectors.json');

const FLOORS = { strip: 24, newlines: 8, faq: 12 } as const;
type Kind = keyof typeof FLOORS;

type Corpus = Record<Kind, unknown[]> & Record<string, unknown>;

/** Run the proof runner against raw corpus JSON in a throwaway PROOF_ROOT. */
function runProofRaw(raw: string) {
	const dir = mkdtempSync(join(tmpdir(), 'carebus-proof-'));
	writeFileSync(join(dir, 'carebus-vectors.json'), raw);
	const started = Date.now();
	const run = spawnSync('node', [join(REPO, 'proof', 'run.mjs')], {
		encoding: 'utf8',
		timeout: 30_000,
		// The four service URLs are required at module load; discard-port dummies prove none is
		// dialled before the corpus check exits.
		env: {
			...process.env,
			PROOF_ROOT: dir,
			WORK_DIR: join(dir, 'work'),
			BDD_URL: 'http://127.0.0.1:9',
			LEAN_URL: 'http://127.0.0.1:9',
			KEYCLOAK_TOKEN_URL: 'http://127.0.0.1:9',
			LICENSES_URL: 'http://127.0.0.1:9',
		},
	});
	return { ...run, elapsedMs: Date.now() - started };
}

/** Run the proof runner against `corpus` in a throwaway PROOF_ROOT. */
function runProof(corpus: Corpus) {
	return runProofRaw(JSON.stringify(corpus));
}

describe('the proof runner refuses a weakened corpus', () => {
	const real = JSON.parse(readFileSync(VECTORS, 'utf8')) as Corpus;

	it('holds the approved corpus', () => {
		for (const kind of Object.keys(FLOORS) as Kind[]) {
			expect(real[kind].length, `${kind} vectors`).toBeGreaterThanOrEqual(FLOORS[kind]);
		}
	});

	for (const kind of Object.keys(FLOORS) as Kind[]) {
		it(`fails on ${FLOORS[kind] - 1} ${kind} vectors, before any service call`, () => {
			const corpus: Corpus = { ...real, [kind]: real[kind].slice(0, FLOORS[kind] - 1) };
			const run = runProof(corpus);
			expect(run.status, run.stderr).toBe(1);
			expect(run.stdout).toContain('"verdict":"FAIL"');
			expect(run.stdout).toContain(`approved floor is ${FLOORS[kind]}`);
			// No prover, no BDD: the corpus is checked first.
			expect(run.stdout).not.toContain('"lean"');
			expect(run.stdout).not.toContain('"bdd"');
			expect(run.elapsedMs).toBeLessThan(15_000);
		});
	}

	it('emits only safe positive integer source numbers as Lean `some n`', () => {
		const runner = pathToFileURL(join(REPO, 'proof', 'run.mjs')).href;
		const script = `
			import { assembleLean } from ${JSON.stringify(runner)};
			const { source } = assembleLean('-- model', {
				faq: [{
					answer: 'Answer [1].',
					citations: ['a'],
					sources: [
						{ number: 2 },
						{ number: 0 },
						{ number: -1 },
						{ number: 1.5 },
						{ number: 1e21 },
						{ number: 9007199254740993 },
						{ number: NaN },
						{ number: Infinity },
						{ number: null },
						{ number: '3' },
					],
					kind: 'answer',
					expected: 'Answer.',
				}],
			});
			console.log(source.split('\\n').find((l) => l.startsWith('theorem faq_vec_0')));
		`;
		const run = spawnSync('node', ['--input-type=module', '-e', script], {
			encoding: 'utf8',
			timeout: 30_000,
			env: {
				...process.env,
				BDD_URL: 'http://127.0.0.1:9',
				LEAN_URL: 'http://127.0.0.1:9',
				KEYCLOAK_TOKEN_URL: 'http://127.0.0.1:9',
				LICENSES_URL: 'http://127.0.0.1:9',
			},
		});
		expect(run.status, run.stderr).toBe(0);
		// 1e21 and 2^53+1 are not safe integers in JS; they must not become `some` (1e21 would
		// otherwise have produced invalid Lean `some 1e+21`).
		expect(run.stdout).toContain(
			'CareBus.composeFaq [some 2, none, none, none, none, none, none, none, none, none] [1]',
		);
	});

	it('checks raw number literals only at faq[].sources[].number, matching the Rust validator', () => {
		const runner = pathToFileURL(join(REPO, 'proof', 'run.mjs')).href;
		const script = `
			import { parseVectors, sourceNumberLiterals } from ${JSON.stringify(runner)};
			const ok = '{"meta":{"number":1.0},"faq":[{"number":2.5,"sources":[{"number":1},{"number":0},{"number":null,"chunk_id":"a"},{}]}]}';
			console.log(JSON.stringify({
				literals: sourceNumberLiterals(ok),
				parsed: parseVectors(ok).faq[0].sources[0].number,
			}));
			for (const bad of [
				'{"faq":[{"sources":[{"number":1.0}]}]}',
				'{"faq":[{"sources":[{"number":1e2}]}]}',
				'{"faq":[{"sources":[{"number":-1}]}]}',
			]) {
				let threw = false;
				try { parseVectors(bad); } catch { threw = true; }
				if (!threw) { console.error('accepted ' + bad); process.exit(3); }
			}
		`;
		const run = spawnSync('node', ['--input-type=module', '-e', script], {
			encoding: 'utf8',
			timeout: 30_000,
			env: {
				...process.env,
				BDD_URL: 'http://127.0.0.1:9',
				LEAN_URL: 'http://127.0.0.1:9',
				KEYCLOAK_TOKEN_URL: 'http://127.0.0.1:9',
				LICENSES_URL: 'http://127.0.0.1:9',
			},
		});
		expect(run.status, run.stderr).toBe(0);
		expect(JSON.parse(run.stdout.trim())).toEqual({ literals: ['1', '0'], parsed: 1 });
	});

	it('refuses raw float, exponent and unsafe source number literals before any service call', () => {
		const raw = readFileSync(VECTORS, 'utf8');
		for (const literal of ['1.0', '1e2', '1e21', '9007199254740992', '9007199254740993', '-1']) {
			const corpus = raw.replace('"number": 1', `"number": ${literal}`);
			expect(corpus, `the real corpus carries an integer number to replace with ${literal}`).not.toBe(raw);
			const run = runProofRaw(corpus);
			expect(run.status, `${literal}: ${run.stderr}`).toBe(1);
			expect(run.stdout).toContain('"verdict":"FAIL"');
			expect(run.stdout).toContain('not a plain safe integer');
			// No prover, no BDD: the raw corpus literal is rejected first.
			expect(run.stdout).not.toContain('"lean"');
			expect(run.stdout).not.toContain('"bdd"');
			expect(run.elapsedMs).toBeLessThan(15_000);
		}
	});
});
