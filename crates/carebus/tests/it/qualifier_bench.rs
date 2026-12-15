//! Live qualifier bench for the website job: the current prompt vs the platform `PromptBudget`,
//! and `local-llm` vs mini3's `tier-low` at the real prompt shape. Ignored by default:
//!
//! ```text
//! VLLM_LICENSE_TOKEN=… CAREBUS_LLM_BASE_URL=https://<internal-router-host>/api \
//!   cargo test -p carebus --test it qualifier_bench -- --ignored --nocapture
//! ```
//!
//! `CAREBUS_LLM_BASE_URL` is required when the live bench runs: this repository is public, so
//! no internal router hostname is checked in. `CAREBUS_QUALIFIER_FIXTURE` overrides the
//! checked-in, non-PII fixture.

use std::path::PathBuf;
use std::sync::Arc;

use carebus::interaction::{PromptBudget, Qualifier, RigQualifier, StartData, metered};
use carebus::spaces::{ContextSpace, SpaceCatalog};
use serde::Deserialize;

/// The live website job's own preamble (its `settings.preamble`, 2026-12-03).
const WEBSITE_PREAMBLE: &str = "You are the assistant on nonagentic.ai, George's website. Answer questions \
about the products, the book and the work using the site's own pages. Be direct and concrete; say when you \
do not know. If someone wants to discuss work, partnership or a specific engagement, hand them to George.";

#[derive(Clone, Deserialize)]
struct Case {
    message: String,
    expected: String,
}

fn space(key: &str, request_type: &str, required: &[&str]) -> ContextSpace {
    ContextSpace {
        key: format!("website:site:{key}"),
        area: "website".into(),
        request_type: request_type.into(),
        required: required.iter().map(|s| (*s).to_string()).collect(),
        procedure: format!("website_{request_type}"),
    }
}

/// The website job's four context spaces, as the live tenant serves them.
fn website_spaces() -> SpaceCatalog {
    SpaceCatalog::new(vec![
        space("faq", "faq", &["question"]),
        space("ebook", "ebook", &["email", "language"]),
        space(
            "early_access",
            "early_access",
            &["email", "product", "confirm"],
        ),
        space("handover", "handover", &["reason"]),
    ])
}

fn cases() -> Vec<Case> {
    let path = std::env::var("CAREBUS_QUALIFIER_FIXTURE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/qualifier_website.jsonl")
        });
    let raw =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{l}: {e}")))
        .collect()
}

fn qualifier(model: &str, budget: bool) -> Option<RigQualifier> {
    let Ok(token) = std::env::var("VLLM_LICENSE_TOKEN") else {
        eprintln!("SKIP: VLLM_LICENSE_TOKEN not set, live qualifier bench not run");
        return None;
    };
    let base = std::env::var("CAREBUS_LLM_BASE_URL").expect(
        "CAREBUS_LLM_BASE_URL must name the internal inference-router base; no default is \
         checked in because this repository is public",
    );
    let q = RigQualifier::new(token, base, model.to_string()).expect("RigQualifier");
    Some(if budget {
        q.with_budget(PromptBudget::default())
    } else {
        q
    })
}

fn pct(values: &mut [u64], p: f64) -> u64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    let i = ((values.len() - 1) as f64 * p).round() as usize;
    values[i]
}

fn short(text: &str) -> String {
    text.chars().take(60).collect()
}

async fn bench_model(label: &str, model: &str, budget: bool, cases: &[Case]) {
    let Some(q) = qualifier(model, budget) else {
        return;
    };
    let spaces = website_spaces();
    let start = StartData::default();
    let mut latency = Vec::new();
    let mut input_tokens = 0_u64;
    let mut output_tokens = 0_u64;
    let mut agreed = 0_u32;
    let mut errors = 0_u32;
    for case in cases {
        let (result, usage) =
            metered(q.extract_with(&case.message, None, &start, &spaces, Some(WEBSITE_PREAMBLE)))
                .await;
        match result {
            Ok(ex) => {
                if ex.request_type.as_deref() == Some(case.expected.as_str()) {
                    agreed += 1;
                } else {
                    println!(
                        "MISS {label}: expected={} got={:?} msg={}",
                        case.expected,
                        ex.request_type,
                        short(&case.message)
                    );
                }
                for u in usage {
                    latency.push(u.latency_ms);
                    input_tokens += u.input_tokens;
                    output_tokens += u.output_tokens;
                }
            }
            Err(e) => {
                errors += 1;
                println!("ERR {label}: {e:#}");
            }
        }
    }
    let calls = latency.len().max(1) as u64;
    println!(
        "SUMMARY label={label} model={model} budget={budget} n={} agreed={agreed} errors={errors} \
         p50_ms={} p95_ms={} mean_in_tok={} mean_out_tok={}",
        cases.len(),
        pct(&mut latency, 0.5),
        pct(&mut latency, 0.95),
        input_tokens / calls,
        output_tokens / calls,
    );
}

async fn bench_concurrency(label: &str, model: &str, cases: &[Case]) {
    let Some(q) = qualifier(model, true) else {
        return;
    };
    let q = Arc::new(q);
    let spaces = website_spaces();
    let started = std::time::Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for case in cases.iter().take(8).cloned() {
        let q = q.clone();
        let spaces = spaces.clone();
        set.spawn(async move {
            let start = StartData::default();
            let begun = std::time::Instant::now();
            let ok = q
                .extract_with(&case.message, None, &start, &spaces, Some(WEBSITE_PREAMBLE))
                .await
                .is_ok();
            (begun.elapsed().as_millis() as u64, ok)
        });
    }
    let mut latency = Vec::new();
    let mut errors = 0_u32;
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((ms, true)) => latency.push(ms),
            Ok((_, false)) | Err(_) => errors += 1,
        }
    }
    println!(
        "CONCURRENCY label={label} model={model} n=8 wall_ms={} p50_ms={} errors={errors}",
        started.elapsed().as_millis(),
        pct(&mut latency, 0.5),
    );
}

#[tokio::test]
#[ignore = "calls the live model; needs VLLM_LICENSE_TOKEN"]
async fn qualifier_bench() {
    let cases = cases();
    println!("fixture cases={}", cases.len());
    // Today's prompt, today's model; then the platform budget; then mini3 at the same prompt.
    bench_model("v0-local", "local-llm", false, &cases).await;
    bench_model("budget-local", "local-llm", true, &cases).await;
    bench_model("budget-tier-low", "tier-low", true, &cases).await;
    // Throughput: eight turns at once (mini3 is max_concurrent 1; pgx batches).
    bench_concurrency("budget-local", "local-llm", &cases).await;
    bench_concurrency("budget-tier-low", "tier-low", &cases).await;
}
