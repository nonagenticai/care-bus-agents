//! Live check of `RigQualifier` against a real model endpoint. Ignored by default; skips with a message unless
//! `VLLM_LICENSE_TOKEN`, `CAREBUS_LLM_BASE_URL` and `CAREBUS_MODEL` are all set: there is no default endpoint
//! or model.

use carebus::interaction::{Qualifier, RigQualifier};
use carebus::spaces::SpaceCatalog;

use crate::common::demo_start_data;

fn qualifier() -> Option<RigQualifier> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let (Some(token), Some(base), Some(model)) = (
        var("VLLM_LICENSE_TOKEN"),
        var("CAREBUS_LLM_BASE_URL"),
        var("CAREBUS_MODEL"),
    ) else {
        eprintln!(
            "SKIP: VLLM_LICENSE_TOKEN, CAREBUS_LLM_BASE_URL and CAREBUS_MODEL must all be set, live model test not run"
        );
        return None;
    };
    Some(RigQualifier::new(token, base, model).expect("RigQualifier"))
}

#[tokio::test]
#[ignore = "calls the live model; needs VLLM_LICENSE_TOKEN, CAREBUS_LLM_BASE_URL and CAREBUS_MODEL"]
async fn live_return_extracts_type_order_and_reason() {
    let Some(q) = qualifier() else { return };
    let start = demo_start_data();
    let ex = q
        .extract(
            "I want to return my headphones, they're too uncomfortable",
            None,
            &start,
            &SpaceCatalog::bootstrap(),
        )
        .await
        .expect("live extraction");
    println!("return -> {ex:?}");
    assert_eq!(ex.request_type.as_deref(), Some("return"));
    assert_eq!(ex.slots.get("order_id"), Some("ORD-58213"));
    let reason = ex.slots.get("reason").unwrap_or_default().to_lowercase();
    assert!(reason.contains("uncomfortable"), "reason: {reason:?}");
}

#[tokio::test]
#[ignore = "calls the live model; needs VLLM_LICENSE_TOKEN, CAREBUS_LLM_BASE_URL and CAREBUS_MODEL"]
async fn live_delivery_infers_order_from_start_data() {
    let Some(q) = qualifier() else { return };
    let start = demo_start_data();
    let ex = q
        .extract(
            "Where is my airfryer?",
            None,
            &start,
            &SpaceCatalog::bootstrap(),
        )
        .await
        .expect("live extraction");
    println!("delivery -> {ex:?}");
    assert_eq!(ex.request_type.as_deref(), Some("delivery_status"));
    assert_eq!(ex.slots.get("order_id"), Some("ORD-58790"));
    assert_eq!(
        (
            ex.slots.get("reason"),
            ex.slots.get("defect"),
            ex.slots.get("error_type")
        ),
        (None, None, None),
        "blank fields must come back as None"
    );
}
