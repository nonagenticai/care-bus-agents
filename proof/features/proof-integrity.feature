# Delivery item: carebus-proof-integrity
#
# As the repo owner,
# I want the proof Job and the repo to refuse a weakened corpus, an unenforced feature contract,
# or a drifted runner default,
# so that the proof cannot become vacuous without a failure.
#
# NOT copied into the generated live package: run.mjs mounts only website-chat.feature. The
# repo-side contract test (crates/carebus/tests/proof_contract.rs) enforces every scenario here,
# so a weakened proof fails at PR time, before anything is deployed.

Feature: The proof cannot silently weaken

  @verify=proof-integrity::vector-floor
  Scenario: the runner refuses a corpus below the approved floor
    Given the proof corpus with 24 strip, 8 newline and 12 faq vectors
    When a vector is removed
    Then run.mjs fails the attestation in seconds, before any prover or BDD call
    # Verify: proof/run.mjs

  @verify=proof-integrity::floor-per-kind
  Scenario: a lowered floor for any vector kind fails CI
    Given the approved floors 24/8/12 pinned in the spawn test
    When any kind is one vector short of its floor
    Then the runner exits 1 with that kind's floor message before any service call
    And the real corpus is asserted to meet every floor
    # Verify: web/tests/unit/proof-runner.test.ts

  @verify=proof-integrity::feature-contract
  Scenario: every proof scenario carries a verify tag and a live Verify line
    Given every feature file under proof/features
    When the repo contract test runs
    Then every scenario has a unique @verify tag and a # Verify: path that exists
    # Verify: crates/carebus/tests/proof_contract.rs

  @verify=proof-integrity::runner-default
  Scenario: the runner default matches the Job's bundle app
    Given proof/k8s/job.yaml sets MINT_APP
    When run.mjs is invoked without MINT_APP
    Then it mints for the same app key
    # Verify: crates/carebus/tests/proof_contract.rs

  @verify=proof-integrity::no-carveout
  Scenario: no generated failure is tolerated
    Given the known-generated-defects list is empty
    When the generated suite reports a failure
    Then the Job fails with the unclassified-failure message instead of classifying it
    # Verify: crates/carebus/tests/proof_contract.rs
