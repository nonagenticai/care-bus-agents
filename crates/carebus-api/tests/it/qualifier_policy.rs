//! The platform qualifier's Laya FAQ pre-route (`CAREBUS_QUALIFIER_FAQ_BYPASS`): a first-turn
//! general question is typed without the model, and every failure falls through to it.

use serde_json::json;
use uuid::Uuid;

use carebus::interaction::{Qualifier, StartData};
use carebus::spaces::SpaceCatalog;
use carebus_api::chat_q::{AnyQualifier, FAQ_CANDIDATE_KEY, PlatformQualifier, qualifier_for};

use crate::gates::{Reply, answers, bind_laya, laya_stub, with};

/// The website-shaped request-point question: `noul`, reads the customer's message, fires at 0.9.
async fn insert_question(e: &crate::common::TestEnv) -> Uuid {
    let job = crate::common::boot_job(e).await;
    sqlx::query(
        "INSERT INTO gate_questions (tenant_id, job_id, key, point, \"type\", instructions, criteria,
                                     fire_when, threshold, action, fail, enabled, ordinal, updated_by, input)
         VALUES ($1::uuid, $2, $3, 'request', 'noul',
                 'A visitor wrote this message. Decide whether it is a general informational question
                  answerable from the website without personal, account, order or payment details.',
                 '{\"true\":\"A general informational question.\",\"false\":\"Not a general question.\"}'::jsonb,
                 'gte', 0.9, 'annotate', 'open', true, 9, 'test', 'message')",
    )
    .bind(crate::common::BOOT_TENANT)
    .bind(job)
    .bind(FAQ_CANDIDATE_KEY)
    .execute(&e.owner)
    .await
    .expect("insert the faq_candidate question");
    job
}

/// The platform model is failing: a turn that reaches it errors, so a successful extraction proves
/// the pre-route answered without it.
fn failing_model(e: &crate::common::TestEnv) -> carebus_api::state::AppState {
    let mut st = e.state.clone();
    st.platform = PlatformQualifier::test_fixed(AnyQualifier::Failing);
    st
}

async fn env(test: &str) -> crate::common::TestEnv {
    crate::common::env_with(test, |c| {
        c.source_fetch_allow_loopback = true;
        c.qualifier_faq_bypass = true;
    })
    .await
}

fn tenant() -> Uuid {
    crate::common::BOOT_TENANT.parse().unwrap()
}

#[tokio::test]
async fn the_pre_route_types_a_general_first_turn_without_the_model() {
    let e = env("qualifier-faq-fire").await;
    let laya = laya_stub().await;
    bind_laya(&e, &laya.url).await;
    laya.set(Reply::Answers(with(
        answers(),
        FAQ_CANDIDATE_KEY,
        "noul",
        json!(0.95),
    )));
    let job = insert_question(&e).await;
    let st = failing_model(&e);
    let q = qualifier_for(&st, tenant(), job).await.unwrap();
    assert!(matches!(*q, AnyQualifier::Policy(_)));
    let ex = q
        .extract(
            "how long does delivery take?",
            None,
            &StartData::default(),
            &SpaceCatalog::bootstrap(),
        )
        .await
        .expect("the pre-route answers without the model");
    assert_eq!(ex.request_type.as_deref(), Some("faq"));
    let calls = laya.calls();
    assert_eq!(calls.len(), 1, "one Laya call, no model call");
    assert!(
        calls[0].1["questions"][FAQ_CANDIDATE_KEY].is_object(),
        "the question was asked: {}",
        calls[0].1
    );
}

#[tokio::test]
async fn a_low_answer_falls_through_to_the_model() {
    let e = env("qualifier-faq-low").await;
    let laya = laya_stub().await;
    bind_laya(&e, &laya.url).await;
    laya.set(Reply::Answers(with(
        answers(),
        FAQ_CANDIDATE_KEY,
        "noul",
        json!(0.05),
    )));
    let job = insert_question(&e).await;
    let st = failing_model(&e);
    let q = qualifier_for(&st, tenant(), job).await.unwrap();
    assert!(
        q.extract(
            "I want to order the ebook",
            None,
            &StartData::default(),
            &SpaceCatalog::bootstrap(),
        )
        .await
        .is_err()
    );
    assert_eq!(laya.calls().len(), 1, "the question was asked once");
}

#[tokio::test]
async fn no_question_row_means_no_pre_route_call() {
    let e = env("qualifier-faq-missing").await;
    let laya = laya_stub().await;
    bind_laya(&e, &laya.url).await;
    let job = crate::common::boot_job(&e).await;
    let st = failing_model(&e);
    let q = qualifier_for(&st, tenant(), job).await.unwrap();
    assert!(
        q.extract(
            "how long does delivery take?",
            None,
            &StartData::default(),
            &SpaceCatalog::bootstrap(),
        )
        .await
        .is_err()
    );
    assert!(laya.calls().is_empty(), "no question row, no Laya call");
}
