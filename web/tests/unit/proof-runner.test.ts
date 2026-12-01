// web/tests/unit/proof-runner.test.ts
// The proof Job is manual, so nothing in carebus CI used to exercise proof/run.mjs itself: its
// corpus floor could be deleted and every other gate stays green. This runs the runner on a
// weakened corpus and asserts it fails before any prover or BDD call. It lives under web/ because
// that is the only Node test runner the repo's CI executes.
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const WEB = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const REPO = join(WEB, '..');
const VECTORS = join(REPO, 'proof', 'vectors', 'carebus-vectors.json');

describe('the proof runner refuses a weakened corpus', () => {
	it('fails with verdict FAIL before any service call', () => {
		const dir = mkdtempSync(join(tmpdir(), 'carebus-proof-'));
		const corpus = JSON.parse(readFileSync(VECTORS, 'utf8')) as { strip: unknown[] };
		corpus.strip = corpus.strip.slice(0, corpus.strip.length - 1);
		writeFileSync(join(dir, 'carebus-vectors.json'), JSON.stringify(corpus));
		const started = Date.now();
		const run = spawnSync('node', [join(REPO, 'proof', 'run.mjs')], {
			encoding: 'utf8',
			timeout: 30_000,
			// A PROOF_ROOT with only the corpus: the floor check must stop the run before it reads
			// the model or calls the prover, so there is nothing else to serve. The four service
			// URLs are required at module load; discard-port dummies prove none is ever dialled.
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
		expect(run.status, run.stderr).toBe(1);
		expect(run.stdout).toContain('"verdict":"FAIL"');
		expect(run.stdout).toContain('approved floor is 24');
		expect(run.stdout).not.toContain('"lean"');
		expect(run.stdout).not.toContain('"bdd"');
		expect(Date.now() - started).toBeLessThan(15_000);
	});
});
