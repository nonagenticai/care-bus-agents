# Care-bus proof harness

Two deployed proof services, one attestation. This is a **manual, one-off** run,
not CI: the bdd job generates a suite with the platform LLM, and the website
scenarios talk to the live chat (two messages in two conversations, each below
the 3-message escalation floor).

## Run

The four in-cluster service endpoints are deployment facts and stay out of this
public repository (CI's `no-private-refs` refuses them). The Job reads them from
a ConfigMap created from an untracked env file:

```bash
# proof/.env.proof — required keys, values from the service manifests:
#   BDD_URL, LEAN_URL, KEYCLOAK_TOKEN_URL, LICENSES_URL
kubectl -n care-bus create configmap carebus-proof-env \
  --from-env-file=proof/.env.proof --dry-run=client -o yaml | kubectl apply -f -

kubectl apply -k proof/                       # Job + its mounted sources
kubectl -n care-bus logs -f job/carebus-proof # look for ATTESTATION {...}
kubectl -n care-bus delete job/carebus-proof  # the TTL would also reap it
```

`kubectl apply -k proof/` renders without the env file; only the run needs it.
A missing or empty ConfigMap fails at module load, naming every missing key.

`ATTESTATION <json>` (schema `carebus-proof/2`) is the result; the Job exits 0
only when every gating check passes. Delete the Job and its ConfigMap
(`kubectl delete -k proof/`), and `kubectl -n care-bus delete configmap
carebus-proof-env`, afterwards.

Before pushing, run `bash scripts/ci/no-private-refs.sh` (CI runs it too).

The login-gated admin case page is a **host** check, not part of the Job: a
super-admin password does not belong in a pod that executes LLM-generated test
code.

```bash
cd web
CAREBUS_FRTEST_PASSWORD="$(sops -d --extract '["stringData"]["password"]' \
  ../../gitops-production/clusters/strato/services/keycloak/secret-frtest.sops.yaml)" \
  npx playwright test -c playwright.live.config.ts
```

## What it proves

- **BDD** (`bdd_playwright_service`, ns `bdd-playwright`): the service GENERATES
  a playwright-bdd package from `https://nonagentic.ai`; this harness downloads
  it, adds `features/website-chat.feature`, runs `npx bddgen && npx playwright
  test`. Two acceptance scenarios are the gating oracle: the widget opens; the
  Care Bus question gets a settled answer within 120 s with no `[n]` marker, no
  literal `\n`, and the product named; an out-of-domain question is refused
  from the sources rather than answered.
- **Generated suite**: its failures are non-gating **only** when each one
  matches an entry in `known-generated-defects.json` (spec title + error
  substring, with the evidence). Any unmatched generated failure fails the Job.
- **Lean** (`lean4-prover`, ns `lean4-prover`): `CareBusModel.lean`, extended
  with one named theorem per vector in `vectors/carebus-vectors.json` (the
  marker-strip fixpoint, the newline unescaper and the faq arm), is
  kernel-checked through `POST /api/check`; `NegativeControl.lean` must be
  refused, so the check is non-vacuous.
- **Soundness of that check**: the prover's `valid` is "exit 0 and no error" and
  does not reject `sorry`, so the runner audits `#print axioms` for every
  theorem (refusing `sorryAx` and any axiom outside Lean's three core admits)
  and refuses a `sorry`/`admit` token in the source.
- **Corpus agreement**: the Rust unit test
  `the_proof_vectors_are_what_the_code_does` asserts the same JSON for
  `without_citation_markers`, `unescaped_newlines` and `compose_reply`, asserts
  every strip output is a fixpoint, and checks citation stripping exhaustively
  over every string of up to seven characters from `[ ] 1 2 a space` at bounds
  0–3, so the Lean model cannot drift from the shipped code without one of the
  two sides failing.
- **Idempotence**: `strip_idempotent` proves `strip (strip x) = strip x` for
  every input in the Lean model, including adjacent brackets that a single
  scan would turn into a new marker.
- **Latency**: each acceptance answer's measured time is recorded and gated at
  120 s, the same bound the scenarios state. The local models are expected to be
  slow; raise `LATENCY_BUDGET_MS` deliberately, never to make a red run green.

## What it does not prove

- The Lean model is not a universal refinement of the Rust code: it is checked
  against a shared, Rust-asserted corpus, the length theorems and the fixpoint
  idempotence theorem. A Rust change outside what those functions model is not
  caught by the model.
- The corpus does not cover two parser edges: Rust's `parse::<usize>()` accepts a
  leading `+` (`[+1]` is stripped by Rust, kept by the Lean model), and `str::trim`
  strips Unicode whitespace while the model's `trim` handles ASCII only. Neither
  shape is produced by the answer models today; the corpus pins the shapes they do
  produce.
- The admin case page is proven by the live Playwright spec under
  `web/tests/live/` (both viewports), which is host-run, not attested by the
  Job. Telegram and the other channels are not covered.
- The citation stripper is a fixpoint in both the Rust loop and the Lean model;
  `strip_idempotent` proves the model's result is stable for every input, and
  the Rust test checks the corpus plus that same six-character, length-7 domain
  exhaustively. The fixed point collapses pathological adjacent-bracket prose
  (`[[1]2]` → empty) rather than leaking a synthesized marker.
