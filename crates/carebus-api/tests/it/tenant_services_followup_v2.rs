//! Tenant-services v1 close-out follow-ups (issue #189): RFC 9457 errors on `/api/services*`,
//! DELETE slot-sync force push, per-service field / draft validation, unresolved-host classification,
//! and the dead/stale helper cleanup.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use uuid::Uuid;

use crate::common::{admin, get, json as http_json, send};

const CATALOGUE: &str =
    include_str!("../../../../docs/contracts/tenant-services/v1/catalogue.json");
const DESTINATION_POLICY: &str =
    include_str!("../../../../docs/contracts/tenant-services/v1/destination-policy.json");

fn sha256_hex(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    hex::encode(h.finalize())
}

/// Send `req` and return `(status, content-type, parsed JSON body)`.
async fn raw(app: &Router, req: Request<Body>) -> (StatusCode, String, Value) {
    let resp = app
        .clone()
        .oneshot(req)
        .await
        .expect("router is infallible");
    let status = resp.status();
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    let v = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, ct, v)
}

async fn put_service(
    e: &crate::common::TestEnv,
    service: &str,
    body: Value,
) -> (StatusCode, String, Value) {
    raw(
        &e.app,
        http_json(
            "PUT",
            &format!("/api/services/{service}"),
            Some(&admin()),
            body,
        ),
    )
    .await
}

async fn probe_service(
    e: &crate::common::TestEnv,
    service: &str,
    body: Value,
) -> (StatusCode, String, Value) {
    raw(
        &e.app,
        http_json(
            "POST",
            &format!("/api/services/{service}/test"),
            Some(&admin()),
            body,
        ),
    )
    .await
}

/// @verify=TSC2.1.1
#[tokio::test]
async fn services_error_is_an_rfc9457_problem() {
    let e = crate::common::env("ts2-rfc9457").await;
    // Missing required `provider`: a validation refusal is an RFC 9457 problem.
    let (s, ct, b) = put_service(
        &e,
        "llm_medium",
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "openai_chat",
            "model": "m",
            "token": "t"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(ct, "application/problem+json");
    assert_eq!(b["type"], "missing_required_field", "{b}");
    assert_eq!(b["title"], "Unprocessable Entity");
    assert_eq!(b["status"], 422);
    assert!(b["detail"].is_string(), "{b}");
    let errors = b["errors"].as_array().expect("errors array");
    assert_eq!(errors[0]["field"], "provider");
    assert_eq!(errors[0]["code"], "missing_required_field");

    // Extractor rejections on these routes are problems too.
    let (s, ct, b) = raw(&e.app, get("/api/services", None)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(ct, "application/problem+json");
    assert_eq!(b["type"], "unauthorized");
    assert_eq!(b["status"], 401);

    // Every other route keeps the app-wide {error:{...}} envelope.
    let (s, b) = send(&e.app, get("/api/me", None)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(b["error"]["code"], "unauthorized");
    assert!(b.get("type").is_none(), "{b}");
}

/// @verify=TSC2.1.3
#[test]
fn contract_files_match_the_new_catalogue_pin() {
    assert_eq!(
        sha256_hex(CATALOGUE),
        "2693128a1813a4e67dbeae6c94f044424b2e96984b03ccca041296c9415db909"
    );
    assert_eq!(
        sha256_hex(DESTINATION_POLICY),
        "dbc6f095fb67fb3c70e08a050d7e4c97c9e8642db2d876ebc7ccc4ffcaa14f0f"
    );
}

/// @verify=TSC2.2.1
#[tokio::test]
async fn delete_without_slot_state_clears_strata_slot() {
    let (e, fake) = crate::common::fakes::sources_env("ts2-slot-delete").await;
    let owner = crate::common::pool(&e);
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    async fn insert_ocr(owner: &sqlx::PgPool, tenant: Uuid) {
        sqlx::query(
            "INSERT INTO tenant_service_endpoint
                 (tenant_id, service, destination_url, api_format, model, settings, secret_id,
                  version, updated_by)
             VALUES ($1, 'ocr', 'https://93.184.216.34/v1', '/v1/ocr', 'ocr-1', '{}'::jsonb, $2, 1, 'test')",
        )
        .bind(tenant)
        .bind(Uuid::new_v4())
        .execute(owner)
        .await
        .unwrap();
    }

    // Conflict-update path: the insert enqueues an active outbox row and the delete folds into it.
    insert_ocr(owner, tenant).await;
    sqlx::query("DELETE FROM tenant_service_endpoint WHERE service = 'ocr'")
        .execute(owner)
        .await
        .unwrap();
    let state_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM slot_sync_state WHERE service = 'ocr'")
            .fetch_one(owner)
            .await
            .unwrap();
    assert_eq!(state_rows, 0, "no slot_sync_state row for ocr");
    let force: bool = sqlx::query_scalar(
        "SELECT force_push FROM slot_sync_outbox
          WHERE tenant_id = $1 AND service = 'ocr' ORDER BY id DESC LIMIT 1",
    )
    .bind(tenant)
    .fetch_one(owner)
    .await
    .unwrap();
    assert!(
        force,
        "a DELETE sets force_push on the conflict-update path"
    );
    carebus_api::services::drain_slot_sync(&e.state, tenant)
        .await
        .unwrap();
    {
        let puts = fake.lock().unwrap().provider_puts.clone();
        assert_eq!(puts.len(), 1, "{puts:?}");
        assert_eq!(puts[0].0, "ingest");
        assert_eq!(
            puts[0].1,
            json!({}),
            "the empty full set clears the strata slot"
        );
    }

    // Insert path: a pushed row whose slot_sync_state was removed, then deleted.
    insert_ocr(owner, tenant).await;
    carebus_api::services::drain_slot_sync(&e.state, tenant)
        .await
        .unwrap();
    let pushed = fake.lock().unwrap().provider_puts.len();
    assert!(pushed >= 2, "the row was pushed before the delete");
    sqlx::query("DELETE FROM slot_sync_state WHERE service = 'ocr'")
        .execute(owner)
        .await
        .unwrap();
    sqlx::query("DELETE FROM tenant_service_endpoint WHERE service = 'ocr'")
        .execute(owner)
        .await
        .unwrap();
    let force: bool = sqlx::query_scalar(
        "SELECT force_push FROM slot_sync_outbox
          WHERE tenant_id = $1 AND service = 'ocr' ORDER BY id DESC LIMIT 1",
    )
    .bind(tenant)
    .fetch_one(owner)
    .await
    .unwrap();
    assert!(force, "a DELETE sets force_push on the insert path");
    carebus_api::services::drain_slot_sync(&e.state, tenant)
        .await
        .unwrap();
    let puts = fake.lock().unwrap().provider_puts.clone();
    assert_eq!(puts.len(), pushed + 1, "{puts:?}");
    assert_eq!(puts.last().unwrap().0, "ingest");
    assert_eq!(
        puts.last().unwrap().1,
        json!({}),
        "the empty full set clears the strata slot"
    );
}

/// @verify=TSC2.3.1
#[tokio::test]
async fn write_refuses_fields_outside_optional_fields() {
    let e = crate::common::env("ts2-optional-fields").await;
    // image_gen's fields are destination_url, model, optional token and settings.size: provider is refused.
    let (s, ct, b) = put_service(
        &e,
        "image_gen",
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "model": "image-1",
            "token": "t",
            "provider": "acme"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(ct, "application/problem+json");
    assert_eq!(b["type"], "invalid_field", "{b}");
    assert!(
        b["errors"]
            .as_array()
            .expect("errors")
            .iter()
            .any(|f| f["field"] == "provider" && f["code"] == "invalid_field"),
        "{b}"
    );

    // docling has no model field.
    let (s, _, b) = put_service(
        &e,
        "docling",
        json!({"destination_url": "https://93.184.216.34/v1", "model": "m"}),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["type"], "invalid_field", "{b}");
    assert!(
        b["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "model"),
        "{b}"
    );

    // What the admin page legitimately sends is accepted.
    let (s, _, b) = put_service(
        &e,
        "image_gen",
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "/v1/images/generations",
            "model": "image-1",
            "token": "t",
            "settings": {"size": "1024x1024"}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let (s, _, b) = put_service(
        &e,
        "docling",
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "/v1/convert/file",
            "token": "t",
            "settings": {}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
}

/// @verify=TSC2.3.2
#[tokio::test]
async fn draft_probe_validates_closed_provider_and_lengths() {
    let e = crate::common::env("ts2-draft-validation").await;
    // Closed provider set.
    let (s, ct, b) = probe_service(
        &e,
        "video_gen",
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "not-a-dialect",
            "model": "v",
            "token": "t"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(ct, "application/problem+json");
    assert_eq!(b["type"], "invalid_field", "{b}");
    assert!(
        b["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "provider" && f["code"] == "invalid_field"),
        "{b}"
    );

    // Oversized model.
    let (s, _, b) = probe_service(
        &e,
        "llm_medium",
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "m".repeat(201),
            "token": "t"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["type"], "invalid_field", "{b}");
    assert!(
        b["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "model" && f["code"] == "invalid_field"),
        "{b}"
    );

    // Oversized provider.
    let (s, _, b) = probe_service(
        &e,
        "llm_medium",
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "p".repeat(121),
            "api_format": "openai_chat",
            "model": "m",
            "token": "t"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["type"], "invalid_field", "{b}");
    assert!(
        b["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "provider"),
        "{b}"
    );
}

/// @verify=TSC2.4.1
#[tokio::test]
async fn unresolved_host_is_upstream_unavailable() {
    let e = crate::common::env("ts2-unresolved-host").await;
    let owner = crate::common::pool(&e);
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    sqlx::query(
        "INSERT INTO tenant_service_endpoint
             (tenant_id, service, destination_url, provider, api_format, model, settings,
              secret_id, version, updated_by)
         VALUES ($1, 'llm_small', 'https://no-such-host.invalid/v1', 'acme', 'openai_chat', 'm',
                 '{}'::jsonb, $2, 1, 'test')",
    )
    .bind(tenant)
    .bind(Uuid::new_v4())
    .execute(owner)
    .await
    .unwrap();
    let mut st = e.state.clone();
    st.qualifier_override = Arc::new(carebus_api::chat_q::QualifierOverride::none());
    let err = carebus_api::chat_q::qualifier_for(&st, tenant)
        .await
        .unwrap_err();
    let (status, code) = err.status_and_code();
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{err}");
    assert_eq!(code, "upstream_unavailable", "{err}");
    assert_ne!(code, "destination_not_allowed");
}

/// @verify=TSC2.7.1
#[test]
fn chat_request_build_failure_is_an_error_not_empty_post() {
    let ep = carebus_api::research::llm::LlmEndpoint {
        base_url: "https://api.example.com".into(),
        api_format: "no_such_format".into(),
        model: "m".into(),
        token: None,
        client: reqwest::Client::new(),
        provider: Uuid::new_v4(),
    };
    let req = carebus_api::research::llm::ChatRequest {
        messages: vec![json!({"role": "user", "content": "q"})],
        tools: vec![],
        tool_choice: None,
    };
    assert!(
        carebus_api::research::llm::chat_request(&ep, &req).is_err(),
        "a request that cannot be built is an error, never a POST {{}}"
    );
    // Positive control: a supported format still builds the contract request.
    let ok = carebus_api::research::llm::LlmEndpoint {
        api_format: "openai_chat".into(),
        ..ep
    };
    let built = carebus_api::research::llm::chat_request(&ok, &req)
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(
        built.url().as_str(),
        "https://api.example.com/v1/chat/completions"
    );
    // The stale helper and prefix are gone from the source.
    let stale_slot: String = ["SLOT", "_SERVICES"].concat();
    assert!(!include_str!("../../src/services.rs").contains(&stale_slot));
    let stale_prefix: String = ["llm_provider", "_unusable"].concat();
    assert!(!include_str!("../../src/research/runner.rs").contains(&stale_prefix));
}
