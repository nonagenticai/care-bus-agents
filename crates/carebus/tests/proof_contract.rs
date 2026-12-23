//! The proof's repo-side contract: every proof scenario carries an `@verify` tag and a `# Verify:`
//! path that exists, the corpus meets its approved floors, and the runner's default app key
//! matches the Job's. `proof/run.mjs` enforces the same floors at run time; this test catches the
//! drift at PR time, before anything is deployed.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The repo root: `crates/carebus/` is two levels below it.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let path = repo().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// One scenario: the `@verify` tag that precedes it and the `# Verify:` line inside it.
struct Scenario {
    tag: Option<String>,
    verify: Option<String>,
}

/// Every feature document under `proof/features`, sorted by repo-relative path.
fn feature_files() -> Vec<String> {
    let root = repo();
    let dir = root.join("proof/features");
    let mut files: Vec<String> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|entry| entry.expect("a feature directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "feature"))
        .map(|path| {
            path.strip_prefix(&root)
                .expect("a feature under the repo root")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "proof/features carries no feature files");
    files
}

/// The scenarios of a feature document, in order.
fn scenarios(feature: &str) -> Vec<Scenario> {
    let mut out = Vec::new();
    let mut tag: Option<String> = None;
    let mut current: Option<Scenario> = None;
    for raw in feature.lines() {
        let line = raw.trim();
        if let Some(t) = line.strip_prefix("@verify=") {
            tag = Some(t.trim().to_string());
        } else if line.starts_with("Scenario:") {
            if let Some(done) = current.take() {
                out.push(done);
            }
            current = Some(Scenario {
                tag: tag.take(),
                verify: None,
            });
        } else if let Some(v) = line.strip_prefix("# Verify:")
            && let Some(c) = current.as_mut()
        {
            c.verify = Some(v.trim().to_string());
        }
    }
    if let Some(done) = current {
        out.push(done);
    }
    out
}

#[test]
fn every_proof_scenario_carries_a_verify_tag_and_a_live_verify_path() {
    let mut seen: HashMap<String, String> = HashMap::new();
    for file in feature_files() {
        let text = read(&file);
        let list = scenarios(&text);
        assert!(!list.is_empty(), "{file} carries no scenarios");
        for s in list {
            let tag = s
                .tag
                .unwrap_or_else(|| panic!("{file}: a scenario has no @verify tag"));
            if let Some(previous) = seen.insert(tag.clone(), file.clone()) {
                panic!("@verify={tag} is duplicated in {previous} and {file}");
            }
            let verify = s
                .verify
                .unwrap_or_else(|| panic!("{file}: {tag} has no `# Verify:` line"));
            let path = verify
                .split([' ', '('])
                .next()
                .expect("a Verify line names a path");
            assert!(
                repo().join(path).exists(),
                "{tag}: the Verify path {path} does not exist"
            );
        }
    }
}

/// The runner's approved floors, read from its own source so the two cannot drift: raising or
/// lowering a floor in `proof/run.mjs` changes what this test enforces.
fn runner_floors() -> Vec<(String, usize)> {
    let runner = read("proof/run.mjs");
    let line = runner
        .lines()
        .find(|l| l.contains("const VECTOR_FLOORS = {"))
        .expect("proof/run.mjs declares VECTOR_FLOORS");
    let body = line
        .split('{')
        .nth(1)
        .expect("a VECTOR_FLOORS object")
        .split('}')
        .next()
        .expect("a closed VECTOR_FLOORS object");
    let floors: Vec<(String, usize)> = body
        .split(',')
        .filter_map(|pair| {
            let (key, value) = pair.split_once(':')?;
            let key = key.trim();
            let value = value.trim().parse().ok()?;
            if key.is_empty() {
                None
            } else {
                Some((key.to_string(), value))
            }
        })
        .collect();
    assert_eq!(
        floors.len(),
        3,
        "VECTOR_FLOORS names strip, newlines and faq"
    );
    floors
}

#[test]
fn the_corpus_meets_its_approved_floors() {
    let raw = read("proof/vectors/carebus-vectors.json");
    let vectors: serde_json::Value = serde_json::from_str(&raw).expect("the corpus parses as JSON");
    for (kind, floor) in runner_floors() {
        let n = vectors[kind.as_str()].as_array().map(Vec::len).unwrap_or(0);
        assert!(
            n >= floor,
            "{kind}: {n} vectors, the runner's approved floor is {floor}"
        );
    }
}

#[test]
fn the_runner_default_matches_the_jobs_bundle_app() {
    let runner = read("proof/run.mjs");
    let default = runner
        .lines()
        .find(|l| l.contains("env('MINT_APP'"))
        .and_then(|l| l.split("env('MINT_APP', '").nth(1))
        .and_then(|s| s.split('\'').next())
        .expect("proof/run.mjs declares a MINT_APP default");
    let job = read("proof/k8s/job.yaml");
    let app = job
        .lines()
        .find(|l| l.contains("name: MINT_APP"))
        .and_then(|l| l.split("value: \"").nth(1))
        .and_then(|s| s.split('"').next())
        .expect("proof/k8s/job.yaml sets MINT_APP");
    assert_eq!(
        default, app,
        "the runner's default MINT_APP and the Job's must name the same app key"
    );
}

/// The proof tolerates no generated failure: `known-generated-defects.json` may not grow a
/// carve-out again without this test failing in review. The list is empty because the
/// inspection fix (`bdd_playwright_service` fef9fc0) removed its only cause.
#[test]
fn no_generated_failure_is_tolerated() {
    let raw = read("proof/known-generated-defects.json");
    let defects: serde_json::Value =
        serde_json::from_str(&raw).expect("known-generated-defects.json parses");
    let n = defects["generated"].as_array().map(Vec::len);
    assert_eq!(
        n,
        Some(0),
        "a generated-failure carve-out exists; fix the generator or justify it in review"
    );
}
