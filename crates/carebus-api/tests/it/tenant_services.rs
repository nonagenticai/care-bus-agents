//! Issue #136 scenarios and the tenant-services contract v1, plus the #143 post-cutover drop:
//! - no llm_small row -> typed unconfigured, no upstream call;
//! - migration 0044 backfills the four model tiers with credentials preserved;
//! - migration 0045 drops the legacy provider tables while keeping tenant_service_endpoint and its
//!   legacy secret_enc reader;
//! - the services API is TenantAdmin-only, write-only for tokens and guards destinations;
//! - strata remains a standard dependency with an optional tenant row override;
//! - slot sync carries each synced slot's stored token as api_key and skips non-public or
//!   strata-inadmissible rows without poisoning the owner's full-set PUT.

use std::sync::{Arc, Mutex};

use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::{Json, Router, routing::post};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::common::{admin, get, json as http_json, send, user};

const CATALOGUE: &str =
    include_str!("../../../../docs/contracts/tenant-services/v1/catalogue.json");
const DESTINATION_POLICY: &str =
    include_str!("../../../../docs/contracts/tenant-services/v1/destination-policy.json");

fn sha256_hex(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    hex::encode(h.finalize())
}

#[test]
fn contract_files_are_byte_pinned() {
    assert_eq!(
        sha256_hex(CATALOGUE),
        "2693128a1813a4e67dbeae6c94f044424b2e96984b03ccca041296c9415db909"
    );
    assert_eq!(
        sha256_hex(DESTINATION_POLICY),
        "dbc6f095fb67fb3c70e08a050d7e4c97c9e8642db2d876ebc7ccc4ffcaa14f0f"
    );
}

async fn services_get(e: &crate::common::TestEnv, service: &str) -> (StatusCode, Value) {
    send(
        &e.app,
        get(&format!("/api/services/{service}"), Some(&admin())),
    )
    .await
}

async fn services_put(
    e: &crate::common::TestEnv,
    service: &str,
    token: &str,
    body: Value,
) -> (StatusCode, Value) {
    send(
        &e.app,
        http_json(
            "PUT",
            &format!("/api/services/{service}"),
            Some(token),
            body,
        ),
    )
    .await
}

async fn services_test(
    e: &crate::common::TestEnv,
    service: &str,
    body: Value,
) -> (StatusCode, Value) {
    send(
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

#[tokio::test]
async fn a_tenant_without_an_llm_small_row_is_typed_unconfigured() {
    let e = crate::common::env("ts-unconfigured").await;
    // Clear the test-only fixed-qualifier hook so resolution reads the service table.
    let mut st = e.state.clone();
    st.qualifier_override = Arc::new(carebus_api::chat_q::QualifierOverride::none());
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    let err = carebus_api::chat_q::qualifier_for(&st, tenant)
        .await
        .unwrap_err();
    let (status, code) = err.status_and_code();
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(code, "unconfigured");
    // The view agrees: no row, unconfigured source, no token.
    let (s, v) = services_get(&e, "llm_small").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["source"], "unconfigured");
    assert_eq!(v["token_present"], false);
}

#[tokio::test]
async fn the_services_api_is_admin_only_write_only_and_validated() {
    let e = crate::common::env("ts-api").await;
    // Roles: read/write/test are TenantAdmin for care-bus.
    assert_eq!(
        send(&e.app, get("/api/services", Some(&user()))).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(&e.app, get("/api/services", None)).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (s, list) = send(&e.app, get("/api/services", Some(&admin()))).await;
    assert_eq!(s, StatusCode::OK, "{list}");
    let keys: Vec<&str> = list["services"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["service"].as_str().unwrap())
        .collect();
    assert_eq!(keys.len(), 18);
    assert_eq!(keys[0], "llm_small");
    assert_eq!(keys[15], "media_discovery");
    assert_eq!(keys[17], "strata_ingest");
    assert_eq!(list["services"][0]["source"], "unconfigured");
    assert_eq!(list["services"][15]["source"], "unconfigured");
    assert_eq!(list["services"][16]["source"], "standard_dependency");

    let token = "tok-write-only-7c1d";
    let body = json!({
        "destination_url": "https://93.184.216.34",
        "provider": "acme",
        "api_format": "openai_chat",
        "model": "m1",
        "token": token,
        "settings": {}
    });
    let (s, b) = services_put(&e, "llm_small", &user(), body.clone()).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{b}");
    let (s, v) = services_put(&e, "llm_small", &admin(), body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["service"], "llm_small");
    assert_eq!(v["source"], "tenant");
    assert_eq!(v["token_present"], true);
    assert_eq!(v["destination_url"], "https://93.184.216.34");
    assert_eq!(v["model"], "m1");
    assert!(!v.to_string().contains(token), "{v}");

    // Stored sealed, never clear; opens under the tenant + secret_id AAD.
    let owner = crate::common::pool(&e);
    let (sealed, enc, fpr, secret_id): (Option<String>, Option<String>, Option<String>, Uuid) =
        sqlx::query_as(
            "SELECT secret_sealed, secret_enc, secret_fpr, secret_id
               FROM tenant_service_endpoint WHERE service = 'llm_small'",
        )
        .fetch_one(owner)
        .await
        .unwrap();
    let sealed = sealed.expect("a v2 secret");
    assert!(sealed.starts_with("v2:"));
    assert!(enc.is_none());
    assert!(fpr.is_some());
    assert!(!sealed.contains(token));
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    assert_eq!(
        carebus_api::provider_secret::open(
            e.state.cfg.secrets(),
            tenant,
            secret_id,
            Some(&sealed),
            None
        )
        .unwrap()
        .as_deref(),
        Some(token)
    );

    // Omitted/blank token preserves the stored secret; reading back never echoes it.
    for body in [
        json!({"destination_url": "https://93.184.216.34", "provider": "acme",
               "api_format": "openai_chat", "model": "m2"}),
        json!({"destination_url": "https://93.184.216.34", "provider": "acme",
               "api_format": "openai_chat", "model": "m3", "token": "   "}),
    ] {
        let (s, v) = services_put(&e, "llm_small", &admin(), body).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["token_present"], true);
        assert!(!v.to_string().contains(token));
    }
    let (_, got) = services_get(&e, "llm_small").await;
    assert_eq!(got["model"], "m3");
    assert_eq!(got["token_present"], true);
    assert!(!got.to_string().contains(token));

    // clear_token conflict and clear.
    let (s, b) = services_put(
        &e,
        "llm_small",
        &admin(),
        json!({"destination_url": "https://93.184.216.34", "provider": "acme",
               "api_format": "openai_chat", "model": "m", "token": "new",
               "clear_token": true}),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["type"], "clear_token_conflict");
    let (s, b) = services_put(
        &e,
        "llm_small",
        &admin(),
        json!({"destination_url": "https://93.184.216.34", "provider": "acme",
               "api_format": "openai_chat", "model": "m", "clear_token": true}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["token_present"], false);

    // Validation errors use the contract codes.
    let cases: Vec<(&str, Value, &str)> = vec![
        (
            "llm_small",
            json!({"destination_url": "https://93.184.216.34", "provider": "acme",
                   "api_format": "openai_chat", "model": "m", "token": "t", "bogus": 1}),
            "invalid_field",
        ),
        (
            "llm_small",
            json!({"destination_url": "https://93.184.216.34", "api_format": "openai_chat",
                   "model": "m", "token": "t"}),
            "missing_required_field",
        ),
        (
            "llm_small",
            json!({"destination_url": "https://93.184.216.34", "provider": "acme",
                   "api_format": "no_such_format", "model": "m", "token": "t"}),
            "invalid_format",
        ),
        (
            "llm_small",
            json!({"destination_url": "https://93.184.216.34", "provider": "acme",
                   "api_format": "openai_chat", "model": "m"}),
            "token_required",
        ),
        (
            "embedding",
            json!({"destination_url": "https://93.184.216.34", "model": "e",
                   "token": "t", "settings": {"bogus": 1}}),
            "unknown_setting",
        ),
        (
            "embedding",
            json!({"destination_url": "https://93.184.216.34", "model": "e",
                   "token": "t", "settings": {"dimensions": 0}}),
            "invalid_setting",
        ),
        (
            "video_gen",
            json!({"destination_url": "https://93.184.216.34", "provider": "not-a-dialect",
                   "model": "v", "token": "t"}),
            "invalid_field",
        ),
        (
            "llm_small",
            json!({"destination_url": "http://93.184.216.34", "provider": "acme",
                   "api_format": "openai_chat", "model": "m", "token": "t"}),
            "destination_not_allowed",
        ),
        (
            "llm_small",
            json!({"destination_url": "https://127.0.0.1/v1", "provider": "acme",
                   "api_format": "openai_chat", "model": "m", "token": "t"}),
            "destination_not_allowed",
        ),
        (
            "llm_small",
            json!({"destination_url": "https://169.254.169.254/latest", "provider": "acme",
                   "api_format": "openai_chat", "model": "m", "token": "t"}),
            "destination_not_allowed",
        ),
        (
            "llm_small",
            json!({"destination_url": "https://user:pw@93.184.216.34/v1", "provider": "acme",
                   "api_format": "openai_chat", "model": "m", "token": "t"}),
            "destination_not_allowed",
        ),
    ];
    for (service, body, code) in cases {
        let (s, b) = services_put(&e, service, &admin(), body).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{service} {code}: {b}");
        assert_eq!(b["type"], code, "{service}: {b}");
    }
    let (s, b) = services_get(&e, "not_a_service").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["type"], "unknown_service");

    // Allowed destinations (the full policy vector set lives in netguard's unit test).
    for dest in [
        "https://10.0.0.5/v1",
        "https://[fd12:3456::10]/v1",
        "https://api.nonagentic.ai/v1",
    ] {
        let (s, b) = services_put(
            &e,
            "llm_small",
            &admin(),
            json!({"destination_url": dest, "provider": "acme", "api_format": "openai_chat",
                   "model": "m", "token": "t"}),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{dest}: {b}");
    }

    // No audit row carries the token.
    let audit: String = sqlx::query_scalar(
        "SELECT coalesce(string_agg(to_jsonb(a)::text, ' '), '') FROM audit_events a",
    )
    .fetch_one(owner)
    .await
    .unwrap();
    assert!(!audit.contains(token), "audit leaked token: {audit}");
}

#[tokio::test]
async fn strata_is_a_standard_dependency_with_an_optional_override() {
    type Seen = Arc<Mutex<Vec<(String, String, String)>>>;
    async fn rag_stub() -> (String, Seen) {
        let seen: Seen = Arc::default();
        let log = seen.clone();
        let app = Router::new().route(
            "/api/stores",
            post(move |h: HeaderMap, Json(_body): Json<Value>| {
                let log = log.clone();
                async move {
                    let auth = h
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    let tenant = h
                        .get("x-tenant-id")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    log.lock().unwrap().push((
                        "POST".into(),
                        "/api/stores".into(),
                        format!("{auth}|{tenant}"),
                    ));
                    (
                        StatusCode::CREATED,
                        Json(json!({
                            "id": crate::common::fakes::NEW_STORE,
                            "parent_id": null,
                            "kind": "leaf",
                            "name": "warranty",
                            "description": "",
                            "children": []
                        })),
                    )
                        .into_response()
                }
            }),
        );
        (crate::common::fakes::serve(app).await, seen)
    }
    let (deployment_url, deployment_seen) = rag_stub().await;
    let (override_url, override_seen) = rag_stub().await;
    let e = crate::common::env_with("ts-strata", |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(deployment_url.clone());
        c.strata_rag_token = Some(crate::common::fakes::RAG_TOKEN.into());
    })
    .await;
    let create = || {
        http_json(
            "POST",
            "/api/knowledge/stores",
            Some(&admin()),
            json!({"kind": "leaf", "name": "warranty"}),
        )
    };
    let (s, b) = send(&e.app, create()).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    {
        let got = deployment_seen.lock().unwrap();
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(
            got[0].2,
            format!(
                "Bearer {}|{}",
                crate::common::fakes::RAG_TOKEN,
                crate::common::BOOT_TENANT
            )
        );
    }
    assert!(override_seen.lock().unwrap().is_empty());

    // A tenant override: URL + token together.
    let (s, v) = services_put(
        &e,
        "strata_rag",
        &admin(),
        json!({"destination_url": override_url, "token": "tenant-strata-token"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["source"], "tenant");
    assert_eq!(v["token_present"], true);
    assert!(!v.to_string().contains("tenant-strata-token"));

    let (s, b) = send(&e.app, create()).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    {
        let got = override_seen.lock().unwrap();
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(
            got[0].2,
            format!("Bearer tenant-strata-token|{}", crate::common::BOOT_TENANT)
        );
    }
    assert_eq!(deployment_seen.lock().unwrap().len(), 1);

    // DELETE restores the standard dependency.
    let (s, v) = send(
        &e.app,
        http_json(
            "DELETE",
            "/api/services/strata_rag",
            Some(&admin()),
            json!({}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["source"], "standard_dependency");
    let (s, _) = send(&e.app, create()).await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(deployment_seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn probe_states_are_typed_and_draft_values_are_never_echoed_or_stored() {
    // Strict destination policy (default): loopback and plain HTTP are destination_not_allowed.
    let e = crate::common::env("ts-probe-strict").await;
    let (s, b) = services_test(
        &e,
        "llm_small",
        json!({
            "destination_url": "http://127.0.0.1:1/v1",
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "m",
            "token": "draft-secret-9a"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "destination_not_allowed");
    assert_eq!(b["source"], "draft");
    assert!(!b.to_string().contains("draft-secret-9a"), "{b}");
    // No row was written.
    let (_, v) = services_get(&e, "llm_small").await;
    assert_eq!(v["source"], "unconfigured");

    // Empty test for a model service is unconfigured and makes no request.
    let (s, b) = services_test(&e, "llm_small", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "unconfigured");
    assert_eq!(b["source"], "unconfigured");

    // A loopback stub with the test-only allowance exercises the HTTP outcome mapping.
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let s2 = seen.clone();
    let ok = Router::new().route(
        "/ok/v1/models",
        axum::routing::get(move |h: HeaderMap| {
            let s2 = s2.clone();
            async move {
                let auth = h
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                s2.lock().unwrap().push(auth);
                (StatusCode::OK, Json(json!({"data": []})))
            }
        }),
    );
    let addr = crate::common::fakes::serve(ok).await;
    let routes = Router::new()
        .route(
            "/unauth/v1/models",
            axum::routing::get(|| async { StatusCode::UNAUTHORIZED }),
        )
        .route(
            "/redirect/v1/models",
            axum::routing::get(|| async {
                (
                    StatusCode::FOUND,
                    [(axum::http::header::LOCATION, "/elsewhere")],
                )
            }),
        )
        .route(
            "/err/v1/models",
            axum::routing::get(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
        );
    let base = crate::common::fakes::serve(routes).await;
    let e2 =
        crate::common::env_with("ts-probe-loop", |c| c.source_fetch_allow_loopback = true).await;
    let draft = |dest: String| {
        json!({
            "destination_url": dest,
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "m",
            "token": "draft-secret-9a"
        })
    };
    let (s, b) = services_test(&e2, "llm_small", draft(format!("{addr}/ok"))).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "reachable", "{b}");
    assert_eq!(b["http_status"], 200);
    assert_eq!(b["status_class"], "2xx");
    assert!(!b.to_string().contains("draft-secret-9a"));
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert_eq!(seen.lock().unwrap()[0].as_str(), "Bearer draft-secret-9a");

    for (dest, want_state, want_status) in [
        (format!("{base}/unauth"), "unauthorized", json!(401)),
        (format!("{base}/redirect"), "unexpected_status", json!(302)),
        (format!("{base}/err"), "unexpected_status", json!(500)),
    ] {
        let (s, b) = services_test(&e2, "llm_small", draft(dest)).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert_eq!(b["state"], want_state, "{b}");
        assert_eq!(b["http_status"], want_status, "{b}");
        assert!(!b.to_string().contains("draft-secret-9a"));
    }
    let (s, b) = services_test(&e2, "llm_small", draft("http://127.0.0.1:1".to_string())).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "unreachable", "{b}");
}

#[tokio::test]
async fn strata_probe_uses_the_invocation_target_and_auth_resolution() {
    type Seen = Arc<Mutex<Vec<[String; 4]>>>;
    async fn health_stub() -> (String, Seen) {
        let seen: Seen = Arc::default();
        let log = seen.clone();
        let app = Router::new().route(
            "/health",
            axum::routing::get(move |h: HeaderMap| {
                let log = log.clone();
                async move {
                    let hdr = |k: &str| {
                        h.get(k)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or_default()
                            .to_string()
                    };
                    log.lock().unwrap().push([
                        hdr("authorization"),
                        hdr("x-tenant-id"),
                        hdr("x-app-id"),
                        hdr("x-actor-id"),
                    ]);
                    StatusCode::OK
                }
            }),
        );
        (crate::common::fakes::serve(app).await, seen)
    }
    let (deployment_url, deployment_seen) = health_stub().await;
    let (override_url, override_seen) = health_stub().await;
    let e = crate::common::env_with("ts-strata-probe", |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(deployment_url.clone());
        c.strata_rag_token = Some("deployment-token".into());
    })
    .await;

    // No override row: the deployment URL and the deployment static token.
    let (s, b) = services_test(&e, "strata_rag", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "reachable", "{b}");
    assert_eq!(b["source"], "standard_dependency");
    assert_eq!(b["destination_url"].as_str(), Some(deployment_url.as_str()));
    {
        let got = deployment_seen.lock().unwrap();
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0][0], "Bearer deployment-token");
        assert_eq!(got[0][1], crate::common::BOOT_TENANT);
        assert_eq!(got[0][2], "care-bus");
        assert!(got[0][3].is_empty(), "no service actor configured");
    }

    // URL-only override: the deployment/minted token must not reach a tenant-chosen host.
    // Both probe and invocation report typed unconfigured and send nothing.
    let (s, v) = services_put(
        &e,
        "strata_rag",
        &admin(),
        json!({"destination_url": override_url.clone()}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    let err = carebus_api::services::strata_target(
        &e.state,
        tenant,
        carebus_api::strata_tokens::StrataApp::Rag,
    )
    .await
    .unwrap_err();
    assert_eq!(err.code(), "unconfigured");
    let (s, b) = services_test(&e, "strata_rag", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "unconfigured", "{b}");
    assert_eq!(b["source"], "tenant");
    assert!(
        override_seen.lock().unwrap().is_empty(),
        "the deployment token must never reach a tenant-chosen host"
    );
    assert_eq!(deployment_seen.lock().unwrap().len(), 1);

    // Token-only override: the deployment URL with the tenant token, not unconfigured.
    let (s, v) = send(
        &e.app,
        http_json(
            "DELETE",
            "/api/services/strata_rag",
            Some(&admin()),
            json!({}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = services_put(&e, "strata_rag", &admin(), json!({"token": "tenant-token"})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["destination_url"], Value::Null);
    let (s, b) = services_test(&e, "strata_rag", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "reachable", "{b}");
    assert_eq!(b["source"], "tenant");
    assert_eq!(b["destination_url"].as_str(), Some(deployment_url.as_str()));
    {
        let got = deployment_seen.lock().unwrap();
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[1][0], "Bearer tenant-token");
        assert_eq!(got[1][1], crate::common::BOOT_TENANT);
        assert_eq!(got[1][2], "care-bus");
    }
    assert!(override_seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn local_slot_sync_carries_the_stored_api_key_on_every_put() {
    let puts: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let p = puts.clone();
    let app = Router::new().route(
        "/api/tenant/providers",
        axum::routing::put(move |h: HeaderMap, Json(body): Json<Value>| {
            let p = p.clone();
            async move {
                let auth = h
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                p.lock().unwrap().push((auth, body));
                Json(json!({}))
            }
        }),
    );
    let rag = crate::common::fakes::serve(app).await;
    let e = crate::common::env_with("ts-slot-sync", |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(rag);
        c.strata_rag_token = Some(crate::common::fakes::RAG_TOKEN.into());
    })
    .await;

    let (s, v) = services_put(
        &e,
        "embedding",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "openai_embeddings",
            "model": "embed-1",
            "token": "emb-secret",
            "settings": {"dimensions": 1024}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    {
        let got = puts.lock().unwrap();
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(
            got[0].0,
            format!("Bearer {}", crate::common::fakes::RAG_TOKEN)
        );
        let body = &got[0].1;
        let embed = &body["embed"];
        assert_eq!(embed["base_url"], "https://93.184.216.34/v1");
        assert_eq!(embed["dialect"], "openai");
        assert_eq!(embed["model"], "embed-1");
        assert_eq!(embed["dims"], 1024);
        assert_eq!(embed["api_key"], "emb-secret");
    }

    // Update without a token: the preserved stored token is still attached as api_key.
    let (s, v) = services_put(
        &e,
        "embedding",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "openai_embeddings",
            "model": "embed-2",
            "settings": {"dimensions": 1024}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["token_present"], true);
    {
        let got = puts.lock().unwrap();
        assert_eq!(got.len(), 2, "{got:?}");
        let body = &got[1].1;
        let embed = &body["embed"];
        assert_eq!(embed["model"], "embed-2");
        assert_eq!(embed["api_key"], "emb-secret");
    }

    // A chat-tier save carries the full set: both slots carry their stored api_key.
    let (s, v) = services_put(
        &e,
        "llm_medium",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "chat-1",
            "token": "chat-secret"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    {
        let got = puts.lock().unwrap();
        assert_eq!(got.len(), 3, "{got:?}");
        let body = &got[2].1;
        assert_eq!(body["chat"]["model"], "chat-1");
        assert_eq!(body["chat"]["api_key"], "chat-secret");
        assert_eq!(body["embed"]["model"], "embed-2");
        assert_eq!(body["embed"]["api_key"], "emb-secret", "{body}");
    }

    // DELETE removes the slot from the full set; the sibling keeps its stored api_key.
    let (s, v) = send(
        &e.app,
        http_json(
            "DELETE",
            "/api/services/embedding",
            Some(&admin()),
            json!({}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["source"], "unconfigured");
    {
        let got = puts.lock().unwrap();
        assert_eq!(got.len(), 4, "{got:?}");
        assert!(got[3].1.get("embed").is_none(), "{:?}", got[3].1);
        assert_eq!(got[3].1["chat"]["api_key"], "chat-secret");
    }
}

/// A strata_rag stub recording every `PUT /api/tenant/providers` as `(authorization, body)`.
async fn providers_stub() -> (String, Arc<Mutex<Vec<(String, Value)>>>) {
    let puts: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let p = puts.clone();
    let app = Router::new().route(
        "/api/tenant/providers",
        axum::routing::put(move |h: HeaderMap, Json(body): Json<Value>| {
            let p = p.clone();
            async move {
                let auth = h
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                p.lock().unwrap().push((auth, body));
                Json(json!({}))
            }
        })
        .get(|| async { Json(json!({})) }),
    );
    (crate::common::fakes::serve(app).await, puts)
}

/// An internal destination is never pushed to strata (`provider_host_not_allowed`); the other slots
/// of the same owner still sync and the full-set PUT omits the skipped slot.
#[tokio::test]
async fn local_slot_sync_skips_internal_destinations() {
    let (rag, puts) = providers_stub().await;
    let e = crate::common::env_with("ts-slot-skip", |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(rag);
        c.strata_rag_token = Some(crate::common::fakes::RAG_TOKEN.into());
    })
    .await;

    for dest in [
        "https://api.nonagentic.ai:8443/embedding/v1",
        "https://10.0.0.5/v1",
    ] {
        let (s, v) = services_put(
            &e,
            "embedding",
            &admin(),
            json!({
                "destination_url": dest,
                "api_format": "openai_embeddings",
                "model": "embed-internal",
                "token": "emb-secret",
                "settings": {"dimensions": 1024}
            }),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{dest}: {v}");
        for (_, body) in puts.lock().unwrap().iter() {
            assert!(
                body.get("embed").is_none(),
                "{dest} pushed the skipped slot: {body}"
            );
        }
    }

    // A public slot in the same owner still syncs, and its PUT omits the skipped embed slot.
    let (s, v) = services_put(
        &e,
        "reranker",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "cohere_rerank",
            "model": "rerank-1",
            "token": "rerank-secret"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let got = puts.lock().unwrap();
    let (auth, body) = got.last().expect("the reranker sync put");
    assert_eq!(auth, &format!("Bearer {}", crate::common::fakes::RAG_TOKEN));
    assert_eq!(body["rerank"]["dialect"], "cohere");
    assert_eq!(body["rerank"]["model"], "rerank-1");
    assert_eq!(body["rerank"]["api_key"], "rerank-secret");
    assert!(body.get("embed").is_none(), "{body}");
}

/// TSCF.1.1: strata_rag's chat client posts `{base_url}/chat/completions`, so only `openai_chat` is
/// pushed as the `openai` chat dialect. This test previously asserted that every contract chat
/// format mapped to `openai`; the #183 audit changed that intentionally: the other chat formats are
/// skipped instead of being pushed wrong.
#[tokio::test]
async fn local_slot_sync_maps_only_openai_chat_to_the_openai_dialect() {
    let (rag, puts) = providers_stub().await;
    let e = crate::common::env_with("ts-slot-chat-dialect", |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(rag);
        c.strata_rag_token = Some(crate::common::fakes::RAG_TOKEN.into());
    })
    .await;

    let (s, v) = services_put(
        &e,
        "llm_medium",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "chat-1",
            "token": "chat-secret"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    {
        let got = puts.lock().unwrap();
        let (_, body) = got.last().expect("the openai_chat sync put");
        assert_eq!(body["chat"]["dialect"], "openai", "{body}");
        assert_eq!(body["chat"]["model"], "chat-1", "{body}");
        assert_eq!(body["chat"]["api_key"], "chat-secret", "{body}");
    }

    for (api_format, model) in [
        ("inference_router", "router-1"),
        ("anthropic_messages", "claude-1"),
        ("google_generate_content", "gemini-1"),
    ] {
        let before = puts.lock().unwrap().len();
        let (s, v) = services_put(
            &e,
            "llm_medium",
            &admin(),
            json!({
                "destination_url": "https://93.184.216.34/v1",
                "provider": "acme",
                "api_format": api_format,
                "model": model,
                "token": "chat-secret"
            }),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{api_format}: {v}");
        let got = puts.lock().unwrap();
        for (_, body) in got.iter().skip(before) {
            assert!(
                body.get("chat").is_none(),
                "{api_format} must not be pushed as a chat slot: {body}"
            );
        }
    }
}

/// @verify=TSCF.1.1
#[tokio::test]
async fn local_slot_sync_skips_non_openai_chat_formats() {
    let (rag, puts) = providers_stub().await;
    let e = crate::common::env_with("ts-slot-chat-skip", |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(rag);
        c.strata_rag_token = Some(crate::common::fakes::RAG_TOKEN.into());
    })
    .await;

    let (s, v) = services_put(
        &e,
        "embedding",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "openai_embeddings",
            "model": "embed-1",
            "token": "emb-secret",
            "settings": {"dimensions": 1024}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    // Each non-OpenAI chat format is skipped; the tenant's public embedding slot still syncs,
    // and each save pushes the owner's set exactly once.
    for (api_format, model) in [
        ("anthropic_messages", "claude-1"),
        ("google_generate_content", "gemini-1"),
        ("inference_router", "router-1"),
    ] {
        let before = puts.lock().unwrap().len();
        let (s, v) = services_put(
            &e,
            "llm_medium",
            &admin(),
            json!({
                "destination_url": "https://93.184.216.34/v1",
                "provider": "acme",
                "api_format": api_format,
                "model": model,
                "token": "chat-secret"
            }),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{api_format}: {v}");
        let got = puts.lock().unwrap();
        assert_eq!(
            got.len(),
            before + 1,
            "{api_format}: one save must push exactly one provider PUT"
        );
        let (_, body) = got.get(before).expect("the owner's full-set put");
        assert!(
            body.get("chat").is_none(),
            "{api_format} was pushed as chat: {body}"
        );
        assert_eq!(body["embed"]["model"], "embed-1", "{api_format}: {body}");
        assert_eq!(
            body["embed"]["api_key"], "emb-secret",
            "{api_format}: {body}"
        );
    }
}

/// @verify=TSCF.2.1
#[tokio::test]
async fn malformed_destination_is_skipped() {
    let hits: Arc<Mutex<Vec<Value>>> = Arc::default();
    let log = hits.clone();
    let app = Router::new().route(
        "/api/tenant/providers",
        axum::routing::put(move |Json(body): Json<Value>| {
            let log = log.clone();
            async move {
                log.lock().unwrap().push(body);
                Json(json!({}))
            }
        }),
    );
    let ingest = crate::common::fakes::serve(app).await;
    let e = crate::common::env_with("ts-slot-malformed-dest", |c| {
        c.service_allow_loopback = true;
        c.strata_ingest_url = Some(ingest);
        c.strata_ingest_token = Some(crate::common::fakes::INGEST_TOKEN.into());
    })
    .await;
    let owner = crate::common::pool(&e);
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();

    for bad in [
        "not a url",
        "http://93.184.216.34/v1",
        "file:///tmp/ocr",
        "https://user:pw@93.184.216.34/v1",
    ] {
        assert_eq!(
            carebus_api::services::slot_sync_skip_reason(bad)
                .await
                .map(|(reason, _)| reason),
            Some("invalid_destination"),
            "{bad}"
        );
    }

    // The write API refuses a malformed/non-https destination, so seed the row directly: the
    // slot-sync path itself must fail closed and send no strata PUT.
    sqlx::query(
        "INSERT INTO tenant_service_endpoint
             (tenant_id, service, destination_url, api_format, model, settings, secret_id,
              version, updated_by)
         VALUES ($1, 'ocr', 'not a url', '/v1/ocr', 'ocr-1', '{}'::jsonb, $2, 1, 'test')",
    )
    .bind(tenant)
    .bind(Uuid::new_v4())
    .execute(owner)
    .await
    .unwrap();
    carebus_api::services::drain_slot_sync(&e.state, tenant)
        .await
        .expect("drain");
    assert!(
        hits.lock().unwrap().is_empty(),
        "no strata PUT for an unparseable destination"
    );

    for bad in [
        "http://93.184.216.34/v1",
        "file:///tmp/ocr",
        "https://user:pw@93.184.216.34/v1",
    ] {
        sqlx::query(
            "UPDATE tenant_service_endpoint SET destination_url = $1 WHERE service = 'ocr'",
        )
        .bind(bad)
        .execute(owner)
        .await
        .unwrap();
        carebus_api::services::drain_slot_sync(&e.state, tenant)
            .await
            .expect("drain");
        assert!(hits.lock().unwrap().is_empty(), "no strata PUT for {bad}");
    }

    // Positive control: a valid public destination does push the ocr slot.
    sqlx::query(
        "UPDATE tenant_service_endpoint
            SET destination_url = 'https://93.184.216.34/v1'
          WHERE service = 'ocr'",
    )
    .execute(owner)
    .await
    .unwrap();
    carebus_api::services::drain_slot_sync(&e.state, tenant)
        .await
        .expect("drain");
    let got = hits.lock().unwrap().clone();
    assert_eq!(
        got.len(),
        1,
        "the valid row must push exactly once: {got:?}"
    );
    assert_eq!(got[0]["ocr"]["base_url"], "https://93.184.216.34/v1");
    assert_eq!(got[0]["ocr"]["dialect"], "mistral");
}

/// @verify=TSCF.3.1
#[tokio::test]
async fn strata_ingest_requests_are_bearer_only() {
    type Req = (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let seen: Arc<Mutex<Vec<Req>>> = Arc::default();
    let log = seen.clone();
    let app = Router::new().fallback(
        move |method: axum::http::Method, uri: axum::http::Uri, h: HeaderMap| {
            let log = log.clone();
            async move {
                let hdr = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
                log.lock().unwrap().push((
                    method.to_string(),
                    uri.path().to_string(),
                    hdr("authorization"),
                    hdr("x-tenant-id"),
                    hdr("x-app-id"),
                    hdr("x-actor-id"),
                ));
                match uri.path() {
                    "/api/ingest/jobs" => Json(json!({"jobs": [], "next": null})).into_response(),
                    _ => Json(json!({})).into_response(),
                }
            }
        },
    );
    let stub = crate::common::fakes::serve(app).await;
    let e = crate::common::env_with("ts-ingest-bearer", |c| {
        c.service_allow_loopback = true;
        c.strata_ingest_url = Some(stub.clone());
        c.strata_ingest_token = Some(crate::common::fakes::INGEST_TOKEN.into());
        c.strata_rag_url = Some(stub.clone());
        c.strata_rag_token = Some(crate::common::fakes::RAG_TOKEN.into());
    })
    .await;

    // 1. An ingest call.
    let (s, b) = send(&e.app, get("/api/ingest/jobs", Some(&admin()))).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    // 2. An ingest probe.
    let (s, b) = services_test(&e, "strata_ingest", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "reachable", "{b}");
    // 3. An ingest slot sync (ocr -> strata_ingest.ocr).
    let (s, v) = services_put(
        &e,
        "ocr",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "/v1/ocr",
            "model": "ocr-1",
            "token": "ocr-secret"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    // 4. A strata_rag probe and slot sync still carry X-Tenant-Id + X-App-Id.
    let (s, b) = services_test(&e, "strata_rag", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "reachable", "{b}");
    let (s, v) = services_put(
        &e,
        "embedding",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "openai_embeddings",
            "model": "embed-1",
            "token": "emb-secret",
            "settings": {"dimensions": 1024}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let got = seen.lock().unwrap().clone();
    let ingest_auth = format!("Bearer {}", crate::common::fakes::INGEST_TOKEN);
    let rag_auth = format!("Bearer {}", crate::common::fakes::RAG_TOKEN);
    let ingest_calls: Vec<&Req> = got
        .iter()
        .filter(|r| r.2.as_deref() == Some(ingest_auth.as_str()))
        .collect();
    assert!(
        ingest_calls.len() >= 3,
        "ingest call, probe and slot sync reached strata_ingest: {got:?}"
    );
    let paths: Vec<&str> = ingest_calls.iter().map(|r| r.1.as_str()).collect();
    assert!(paths.contains(&"/api/ingest/jobs"), "{got:?}");
    assert!(paths.contains(&"/health"), "{got:?}");
    assert!(paths.contains(&"/api/tenant/providers"), "{got:?}");
    for r in &ingest_calls {
        assert_eq!(r.3, None, "no X-Tenant-Id on strata_ingest: {r:?}");
        assert_eq!(r.4, None, "no X-App-Id on strata_ingest: {r:?}");
        assert_eq!(r.5, None, "no X-Actor-Id on strata_ingest: {r:?}");
    }
    let rag_calls: Vec<&Req> = got
        .iter()
        .filter(|r| r.2.as_deref() == Some(rag_auth.as_str()))
        .collect();
    assert!(
        rag_calls.len() >= 2,
        "probe and slot sync reached strata_rag: {got:?}"
    );
    for r in &rag_calls {
        assert_eq!(
            r.3.as_deref(),
            Some(crate::common::BOOT_TENANT),
            "X-Tenant-Id on strata_rag: {r:?}"
        );
        assert_eq!(
            r.4.as_deref(),
            Some("care-bus"),
            "X-App-Id on strata_rag: {r:?}"
        );
    }
}

/// @verify=TSCF.4.1
#[tokio::test]
async fn slot_sync_failure_is_queued_and_retried() {
    let (e, fake) = crate::common::fakes::sources_env("ts-slot-outbox").await;
    fake.lock().unwrap().rag_down = true;
    let (s, v) = services_put(
        &e,
        "llm_medium",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "chat-1",
            "token": "chat-secret-outbox"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let owner = crate::common::pool(&e);
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    let row: Option<(String, i32, Option<String>)> = sqlx::query_as(
        "SELECT status, attempts, last_error FROM slot_sync_outbox
          WHERE tenant_id = $1 AND service = 'llm_medium'",
    )
    .bind(tenant)
    .fetch_optional(owner)
    .await
    .unwrap();
    let (status, attempts, last_error) = row.expect("the failed sync persists in the outbox");
    assert_eq!(status, "failed");
    assert_eq!(attempts, 1);
    let err = last_error.expect("a failed row keeps its last error");
    assert!(
        !err.contains("chat-secret-outbox"),
        "no token in the outbox error: {err}"
    );
    let backed_off: bool = sqlx::query_scalar(
        "SELECT next_attempt_at > now() FROM slot_sync_outbox
          WHERE tenant_id = $1 AND service = 'llm_medium'",
    )
    .bind(tenant)
    .fetch_one(owner)
    .await
    .unwrap();
    assert!(backed_off, "a failed sync waits for its backoff");
    assert!(
        fake.lock().unwrap().provider_puts.is_empty(),
        "strata was down: no PUT reached it"
    );

    // Strata recovers; the backoff elapses (simulated) and the ticker drains through its SQL
    // tenant-entry point (carebus_slot_sync_due_tenants).
    fake.lock().unwrap().rag_down = false;
    sqlx::query(
        "UPDATE slot_sync_outbox SET next_attempt_at = now() - interval '1 second'
          WHERE tenant_id = $1 AND service = 'llm_medium'",
    )
    .bind(tenant)
    .execute(owner)
    .await
    .unwrap();
    carebus_api::services::drain_due_slot_sync(&e.state)
        .await
        .expect("drain due tenants");
    let (status, attempts, last_error): (String, i32, Option<String>) = sqlx::query_as(
        "SELECT status, attempts, last_error FROM slot_sync_outbox
          WHERE tenant_id = $1 AND service = 'llm_medium'",
    )
    .bind(tenant)
    .fetch_one(owner)
    .await
    .unwrap();
    assert_eq!(status, "succeeded");
    assert!(attempts >= 2, "attempts counted: {attempts}");
    assert_eq!(last_error, None);
    let puts = fake.lock().unwrap().provider_puts.clone();
    let (service, body) = puts.last().expect("the retried provider push");
    assert_eq!(service.as_str(), "rag");
    assert_eq!(body["chat"]["model"], "chat-1");
    assert_eq!(body["chat"]["dialect"], "openai");
    assert_eq!(body["chat"]["base_url"], "https://93.184.216.34/v1");
    assert_eq!(body["chat"]["api_key"], "chat-secret-outbox");
}

/// A stalled drain of two due rows must not hold a DB transaction or row lock across the provider
/// HTTP call: a concurrent save for the same tenant completes while the drain is blocked on its
/// first push, and the drain still converges every outbox row to succeeded with the new state.
#[tokio::test]
async fn slot_sync_drain_does_not_block_a_concurrent_save() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;

    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let calls = Arc::new(AtomicUsize::new(0));
    let log: Arc<Mutex<Vec<Value>>> = Arc::default();
    let (s_started, s_release, s_calls, s_log) =
        (started.clone(), release.clone(), calls.clone(), log.clone());
    let app = Router::new().route(
        "/api/tenant/providers",
        axum::routing::put(move |Json(body): Json<Value>| {
            let (started, release, calls, log) = (
                s_started.clone(),
                s_release.clone(),
                s_calls.clone(),
                s_log.clone(),
            );
            async move {
                log.lock().unwrap().push(body);
                if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    started.notify_one();
                    release.notified().await;
                }
                Json(json!({}))
            }
        }),
    );
    let rag = crate::common::fakes::serve(app).await;
    let e = crate::common::env_with("ts-slot-drain-concurrent", |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(rag);
        c.strata_rag_token = Some(crate::common::fakes::RAG_TOKEN.into());
    })
    .await;
    let owner = crate::common::pool(&e);
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    // Two due rows (embedding and reranker); each trigger insert enqueues one pending outbox row.
    for (service, api_format, model, settings) in [
        (
            "embedding",
            "openai_embeddings",
            "embed-1",
            json!({"dimensions": 1024}),
        ),
        ("reranker", "cohere_rerank", "rerank-1", json!({})),
    ] {
        sqlx::query(
            "INSERT INTO tenant_service_endpoint
                 (tenant_id, service, destination_url, api_format, model, settings, secret_id,
                  version, updated_by)
             VALUES ($1, $2, 'https://93.184.216.34/v1', $3, $4, $5, $6, 1, 'test')",
        )
        .bind(tenant)
        .bind(service)
        .bind(api_format)
        .bind(model)
        .bind(settings)
        .bind(Uuid::new_v4())
        .execute(owner)
        .await
        .unwrap();
    }
    let due: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM slot_sync_outbox WHERE tenant_id = $1 AND status <> 'succeeded'",
    )
    .bind(tenant)
    .fetch_one(owner)
    .await
    .unwrap();
    assert_eq!(due, 2, "two due outbox rows");

    let drain_state = e.state.clone();
    let drain =
        tokio::spawn(async move { carebus_api::services::drain_due_slot_sync(&drain_state).await });
    tokio::time::timeout(std::time::Duration::from_secs(5), started.notified())
        .await
        .expect("the drain reached its first provider push");

    // The drain is stalled on the first push; a save for the same tenant/service must complete
    // promptly (no row lock or pool connection is held across the HTTP call).
    let admin_token = admin();
    let save = services_put(
        &e,
        "embedding",
        &admin_token,
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "openai_embeddings",
            "model": "embed-2",
            "token": "emb-key",
            "settings": {"dimensions": 1024}
        }),
    );
    let (s, v) = tokio::time::timeout(std::time::Duration::from_secs(5), save)
        .await
        .expect("a concurrent save must not wait on the stalled drain");
    assert_eq!(s, StatusCode::OK, "{v}");

    release.notify_one();
    tokio::time::timeout(std::time::Duration::from_secs(10), drain)
        .await
        .expect("the drain finishes once the push is released")
        .expect("drain task")
        .expect("drain result");
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM slot_sync_outbox WHERE tenant_id = $1 AND status <> 'succeeded'",
    )
    .bind(tenant)
    .fetch_one(owner)
    .await
    .unwrap();
    assert_eq!(active, 0, "every outbox row converges to succeeded");
    let puts = log.lock().unwrap().clone();
    assert!(puts.len() >= 2, "the drain pushed the owner set: {puts:?}");
    let last = puts.last().expect("the final provider push");
    assert_eq!(
        last["embed"]["model"], "embed-2",
        "the final push carries the concurrent save's state"
    );
}

/// @verify=TSCF.4.2
#[tokio::test]
async fn slot_sync_drift_is_detected_repaired_and_cleared() {
    let (e, fake) = crate::common::fakes::sources_env("ts-slot-drift").await;
    let (s, v) = services_put(
        &e,
        "llm_medium",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "chat-local",
            "token": "chat-secret-drift"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    // Strata's current chat slot drifted to another registration.
    fake.lock().unwrap().rag_providers.insert(
        "chat".into(),
        json!({
            "source": "tenant",
            "base_url": "https://stale.example/v1",
            "dialect": "openai",
            "model": "chat-stale",
            "has_api_key": true
        }),
    );
    let report = carebus_api::services::reconcile_slot_sync(&e.state)
        .await
        .unwrap();
    assert_eq!(report.drift_found, 1, "{report:?}");
    let owner = crate::common::pool(&e);
    let drift: Option<(String, Value, Value)> = sqlx::query_as(
        "SELECT slot, expected, observed FROM slot_sync_drift WHERE service = 'llm_medium'",
    )
    .fetch_optional(owner)
    .await
    .unwrap();
    let (slot, expected, observed) = drift.expect("drift recorded");
    assert_eq!(slot, "chat");
    for (key, want) in [
        ("source", "tenant"),
        ("base_url", "https://93.184.216.34/v1"),
        ("model", "chat-local"),
    ] {
        assert_eq!(expected[key], want, "expected.{key}");
    }
    assert_eq!(observed["model"], "chat-stale");
    assert_eq!(observed["base_url"], "https://stale.example/v1");

    // The reconcile enqueued the repair; draining pushes the local registration.
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    let drained = carebus_api::services::drain_slot_sync(&e.state, tenant)
        .await
        .unwrap();
    assert_eq!(drained.succeeded, 1, "{drained:?}");
    let puts = fake.lock().unwrap().provider_puts.clone();
    let (_, body) = puts.last().expect("the repair push");
    assert_eq!(body["chat"]["model"], "chat-local");
    assert_eq!(body["chat"]["base_url"], "https://93.184.216.34/v1");
    assert_eq!(body["chat"]["dialect"], "openai");

    // A second reconcile sees the repaired provider set and clears the drift record.
    let report = carebus_api::services::reconcile_slot_sync(&e.state)
        .await
        .unwrap();
    assert_eq!(report.drift_cleared, 1, "{report:?}");
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM slot_sync_drift")
        .fetch_one(owner)
        .await
        .unwrap();
    assert_eq!(left, 0, "drift cleared once aligned");
    // The reconcile rotation cursor advanced for the visited tenant.
    let cursor: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM slot_sync_reconcile WHERE tenant_id = $1 AND last_reconciled_at IS NOT NULL",
    )
    .bind(tenant)
    .fetch_one(owner)
    .await
    .unwrap();
    assert_eq!(cursor, 1, "the reconcile rotation cursor records the visit");
}

/// The estate gateway's registrations validate and are pushed with the registration's own token.
#[tokio::test]
async fn estate_gateway_registrations_are_pushed() {
    let (e, fake) = crate::common::fakes::sources_env("ts-slot-gateway").await;
    for (service, app, slot, url) in [
        (
            "embedding",
            "rag",
            "embed",
            "https://api.nonagentic.ai/embedding/v1",
        ),
        (
            "reranker",
            "rag",
            "rerank",
            "https://api.nonagentic.ai/embedding/v1",
        ),
        ("ocr", "ingest", "ocr", "https://api.nonagentic.ai/ocr/v1"),
    ] {
        let (s, v) = services_put(
            &e,
            service,
            &admin(),
            json!({"destination_url": url, "model": "m-1", "token": "gateway-secret"}),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{service}: {v}");
        let puts = fake.lock().unwrap().provider_puts.clone();
        let (owner, body) = puts.last().expect("the save's push");
        assert_eq!(owner, app, "{service}");
        assert_eq!(body[slot]["base_url"], url, "{body}");
        assert_eq!(body[slot]["api_key"], "gateway-secret", "{body}");
    }
}

/// strata's provider routes as both services serve them: a `PUT` is taken or refused as a whole and a
/// slot left out is deleted. Every entry is validated, its host resolved and a left-out `api_key`
/// filled from the stored one; only an entry that then differs from the stored one is probed.
/// A URL with `gone` does not resolve; a key with `expired` or `garbled` and a model with `down`
/// fail the probe.
#[derive(Default)]
struct StrictStrata {
    held: serde_json::Map<String, Value>,
    puts: Vec<(StatusCode, Value)>,
    /// `base_url`s whose host does not resolve now.
    unresolved: Vec<String>,
}

impl StrictStrata {
    /// `entry` as strata stores it, or its answer: (status, message).
    fn checked(&self, slot: &str, entry: &Value) -> Result<Value, (u16, String)> {
        let url = entry["base_url"].as_str().unwrap_or("");
        let canonical = reqwest::Url::parse(url)
            .is_ok_and(|u| u.as_str().trim_end_matches('/') == url.trim_end_matches('/'));
        if !canonical {
            return Err((422, format!("{slot}: base_url must be in canonical form")));
        }
        if url.contains("gone") || self.unresolved.iter().any(|u| u == url) {
            return Err((422, format!("{slot}: base_url host does not resolve")));
        }
        let held = self.held.get(slot);
        let mut stored = json!({
            "source": "tenant", "model_id": null, "timeout_ms": 30000, "concurrency": 4
        });
        for (k, v) in entry.as_object().unwrap() {
            stored[k] = v.clone();
        }
        if entry.get("api_key").is_none() {
            let Some(held) = held.filter(|h| h["base_url"] == entry["base_url"]) else {
                return Err((422, format!("{slot}: base_url changed; send api_key")));
            };
            if held["api_key"] == "undecryptable" {
                return Err((503, "the stored key does not decrypt".into()));
            }
            stored["api_key"] = held["api_key"].clone();
        }
        if held == Some(&stored) {
            return Ok(stored);
        }
        let key = stored["api_key"].as_str().unwrap_or("");
        let class = if key.contains("expired") {
            "auth"
        } else if key.contains("garbled") {
            "invalid_response"
        } else if stored["model"].as_str().unwrap_or("").contains("down") {
            "timeout"
        } else {
            return Ok(stored);
        };
        Err((
            422,
            format!("{slot}: the provider probe failed with error class {class}"),
        ))
    }
}

async fn strict_strata() -> (String, Arc<Mutex<StrictStrata>>) {
    let state: Arc<Mutex<StrictStrata>> = Arc::default();
    let (g, p) = (state.clone(), state.clone());
    let app = Router::new().route(
        "/api/tenant/providers",
        axum::routing::get(move || {
            let mut held = g.lock().unwrap().held.clone();
            for v in held.values_mut() {
                let v = v.as_object_mut().unwrap();
                v.remove("api_key");
                v.insert("has_api_key".into(), json!(true));
            }
            async move { Json(Value::Object(held)) }
        })
        .put(move |Json(body): Json<Value>| {
            let mut s = p.lock().unwrap();
            let set: Result<serde_json::Map<String, Value>, _> = body
                .as_object()
                .unwrap()
                .iter()
                .map(|(slot, v)| Ok((slot.clone(), s.checked(slot, v)?)))
                .collect();
            let answer = match set {
                Ok(set) => {
                    s.held = set;
                    (StatusCode::OK, Json(json!({})))
                }
                Err((status, text)) => (
                    StatusCode::from_u16(status).unwrap(),
                    Json(json!({"error": {"code": "refused", "message": text}})),
                ),
            };
            s.puts.push((answer.0, body));
            async move { answer }
        }),
    );
    (crate::common::fakes::serve(app).await, state)
}

async fn strict_env(test: &str) -> (crate::common::TestEnv, Arc<Mutex<StrictStrata>>) {
    let (rag, state) = strict_strata().await;
    let e = crate::common::env_with(test, |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(rag);
        c.strata_rag_token = Some(crate::common::fakes::RAG_TOKEN.into());
    })
    .await;
    (e, state)
}

const GATEWAY: &str = "https://api.nonagentic.ai/embedding/v1";

async fn save(e: &crate::common::TestEnv, service: &str, url: &str, model: &str, token: &str) {
    let body = json!({"destination_url": url, "model": model, "token": token});
    let (s, v) = services_put(e, service, &admin(), body).await;
    assert_eq!(s, StatusCode::OK, "{service}: {v}");
}

/// The newest outbox row of `service`: (status, attempts, last_error).
async fn outbox(e: &crate::common::TestEnv, service: &str) -> (String, i32, Option<String>) {
    sqlx::query_as(
        "SELECT status, attempts, last_error FROM slot_sync_outbox
          WHERE service = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(service)
    .fetch_one(crate::common::pool(e))
    .await
    .unwrap()
}

async fn delete(e: &crate::common::TestEnv, service: &str) {
    let uri = format!("/api/services/{service}");
    let (s, v) = send(&e.app, http_json("DELETE", &uri, Some(&admin()), json!({}))).await;
    assert_eq!(s, StatusCode::OK, "{service}: {v}");
}

/// Every failed row is due now, as if it had failed `attempts` times, and is pushed again.
async fn push_again(e: &crate::common::TestEnv, attempts: i32) {
    sqlx::query(
        "UPDATE slot_sync_outbox SET attempts = $1, next_attempt_at = now()
          WHERE status <> 'succeeded'",
    )
    .bind(attempts)
    .execute(crate::common::pool(e))
    .await
    .unwrap();
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    carebus_api::services::drain_slot_sync(&e.state, tenant)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_gateway_url_is_pushed_in_stratas_canonical_form() {
    let (e, strata) = strict_env("ts-slot-canonical").await;
    for (service, slot, url) in [
        (
            "embedding",
            "embed",
            "https://api.nonagentic.ai:443/embedding/v1",
        ),
        (
            "reranker",
            "rerank",
            "https://API.nonagentic.ai/embedding/v1",
        ),
    ] {
        save(&e, service, url, "m-1", "gateway-secret").await;
        assert_eq!(outbox(&e, service).await.0, "succeeded");
        assert_eq!(strata.lock().unwrap().held[slot]["base_url"], GATEWAY);
    }
    let report = carebus_api::services::reconcile_slot_sync(&e.state)
        .await
        .unwrap();
    assert_eq!(report.drift_found, 0, "the same registration: {report:?}");
}

#[tokio::test]
async fn a_refused_gateway_row_does_not_hold_back_a_good_sibling() {
    let (e, strata) = strict_env("ts-slot-refused-sibling").await;
    save(&e, "reranker", GATEWAY, "r-1", "expired-secret").await;
    assert_eq!(outbox(&e, "reranker").await.0, "failed");

    save(&e, "embedding", GATEWAY, "e-1", "gateway-secret").await;
    assert_eq!(outbox(&e, "embedding").await.0, "succeeded");
    {
        let s = strata.lock().unwrap();
        assert_eq!(s.held["embed"]["model"], "e-1");
        assert!(!s.held.contains_key("rerank"), "{:?}", s.held);
    }
    // The refused slot stays visible, with strata's reason and never its token.
    let (status, _, error) = outbox(&e, "reranker").await;
    assert_eq!(status, "failed");
    let error = error.unwrap();
    assert!(error.contains("error class auth"), "{error}");
    assert!(!error.contains("expired-secret"), "{error}");

    // A new token repairs it, and the sibling stays.
    save(&e, "reranker", GATEWAY, "r-1", "fresh-secret").await;
    assert_eq!(outbox(&e, "reranker").await.0, "succeeded");
    let s = strata.lock().unwrap();
    assert!(s.held.contains_key("embed") && s.held.contains_key("rerank"));
}

/// Left out of the set, the slot would be deleted, and the tenant would silently use the deployment's
/// own provider. Whatever strata refuses a change for, the registration it holds stays until the
/// tenant deletes it, and the siblings' changes and deletions arrive.
#[tokio::test]
async fn a_refused_change_never_removes_the_registration_strata_holds() {
    let (e, strata) = strict_env("ts-slot-refused-change").await;
    let gone = "https://api.nonagentic.ai/gone/v1";
    for (case, url, model, token) in [
        ("host does not resolve", gone, "r-2", "gateway-secret"),
        ("class auth", GATEWAY, "r-2", "expired-secret"),
        ("class invalid_response", GATEWAY, "r-2", "garbled-secret"),
        ("class timeout", GATEWAY, "r-down", "gateway-secret"),
    ] {
        let kept = |at: &str| {
            let s = strata.lock().unwrap();
            assert_eq!(s.held["rerank"]["model"], "r-1", "{case}, {at}");
            assert_eq!(
                s.held["rerank"]["api_key"], "gateway-secret",
                "{case}, {at}"
            );
            let (status, body) = s.puts.last().unwrap();
            assert_eq!(*status, StatusCode::OK, "{case}, {at}");
            assert_eq!(body["rerank"]["model"], "r-1", "{case}, {at}: {body}");
            assert!(body["rerank"].get("api_key").is_none(), "{case}, {at}");
        };
        save(&e, "reranker", GATEWAY, "r-1", "gateway-secret").await;
        save(&e, "embedding", GATEWAY, "e-1", "gateway-secret").await;
        save(&e, "reranker", url, model, token).await;
        kept("the refused change");
        let (status, _, error) = outbox(&e, "reranker").await;
        assert_eq!(status, "failed", "{case}");
        let error = error.unwrap();
        assert!(error.contains(case), "{case}: {error}");
        assert!(!error.contains(token), "{case}: {error}");

        push_again(&e, 1000).await;
        kept("after many attempts");

        save(&e, "embedding", GATEWAY, "e-2", "gateway-secret").await;
        assert_eq!(outbox(&e, "embedding").await.0, "succeeded", "{case}");
        kept("a sibling's change");
        assert_eq!(strata.lock().unwrap().held["embed"]["model"], "e-2");

        delete(&e, "embedding").await;
        kept("a sibling's deletion");
        assert!(!strata.lock().unwrap().held.contains_key("embed"), "{case}");

        delete(&e, "reranker").await;
        assert!(
            strata.lock().unwrap().held.is_empty(),
            "{case}: the tenant's own deletion removes it"
        );
    }
}

/// A row that cannot be sent at all is no deletion either.
#[tokio::test]
async fn a_change_that_cannot_be_pushed_keeps_the_registration_strata_holds() {
    let (e, strata) = strict_env("ts-slot-unpushable-change").await;
    save(&e, "reranker", GATEWAY, "r-1", "gateway-secret").await;
    save(&e, "reranker", "https://10.0.0.5/v1", "r-2", "other-secret").await;
    let (status, _, error) = outbox(&e, "reranker").await;
    assert_eq!(status, "failed");
    let error = error.unwrap();
    assert!(error.contains("non_public_destination"), "{error}");
    save(&e, "embedding", GATEWAY, "e-1", "gateway-secret").await;
    assert_eq!(outbox(&e, "embedding").await.0, "succeeded");
    {
        let s = strata.lock().unwrap();
        assert_eq!(s.held["embed"]["model"], "e-1");
        assert_eq!(s.held["rerank"]["model"], "r-1");
    }
    let report = carebus_api::services::reconcile_slot_sync(&e.state)
        .await
        .unwrap();
    assert_eq!(report.drift_found, 0, "kept on purpose: {report:?}");
    delete(&e, "reranker").await;
    assert!(!strata.lock().unwrap().held.contains_key("rerank"));
}

/// strata refuses the registration it holds itself: nothing is dropped, the push fails and says which.
#[tokio::test]
async fn a_held_registration_strata_refuses_fails_the_push_by_name() {
    let (e, strata) = strict_env("ts-slot-held-refused").await;
    let other = "https://api.nonagentic.ai/other/v1";
    save(&e, "reranker", GATEWAY, "r-1", "gateway-secret").await;
    strata.lock().unwrap().unresolved.push(GATEWAY.into());
    save(&e, "embedding", other, "e-1", "gateway-secret").await;
    push_again(&e, 1000).await;
    let (status, _, error) = outbox(&e, "embedding").await;
    assert_eq!(status, "failed");
    let error = error.unwrap();
    assert!(error.contains("reranker"), "{error}");
    assert!(error.contains("does not resolve"), "{error}");
    assert_eq!(strata.lock().unwrap().held["rerank"]["model"], "r-1");

    // The host is back: the waiting push lands.
    strata.lock().unwrap().unresolved.clear();
    push_again(&e, 1).await;
    assert_eq!(outbox(&e, "embedding").await.0, "succeeded");

    // The stored key cannot be opened, and the change is refused too.
    strata.lock().unwrap().held["rerank"]["api_key"] = json!("undecryptable");
    save(&e, "reranker", GATEWAY, "r-2", "expired-secret").await;
    let (status, _, error) = outbox(&e, "reranker").await;
    assert_eq!(status, "failed");
    let error = error.unwrap();
    assert!(error.contains("reranker"), "{error}");
    let s = strata.lock().unwrap();
    assert_eq!(s.held["rerank"]["model"], "r-1");
    assert_eq!(s.held["embed"]["model"], "e-1");
}

#[tokio::test]
async fn a_refused_gateway_row_does_not_hold_back_a_deleted_sibling() {
    let (e, strata) = strict_env("ts-slot-refused-delete").await;
    save(&e, "embedding", GATEWAY, "e-1", "gateway-secret").await;
    save(&e, "reranker", GATEWAY, "r-1", "expired-secret").await;
    assert!(strata.lock().unwrap().held.contains_key("embed"));
    let (s, v) = send(
        &e.app,
        http_json(
            "DELETE",
            "/api/services/embedding",
            Some(&admin()),
            json!({}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    {
        let s = strata.lock().unwrap();
        assert!(s.held.is_empty(), "the deletion arrived: {:?}", s.held);
        assert_eq!(s.puts.last().unwrap(), &(StatusCode::OK, json!({})));
    }
    assert_eq!(outbox(&e, "embedding").await.0, "succeeded");
    assert_eq!(outbox(&e, "reranker").await.0, "failed");
}

/// A gateway registration saved while slot sync skipped that host: its outbox row is `succeeded`,
/// nothing was pushed and strata holds no registration. The reconcile pass queues it.
#[tokio::test]
async fn a_previously_skipped_gateway_registration_is_queued_by_the_reconcile() {
    let (e, fake) = crate::common::fakes::sources_env("ts-slot-gateway-requeue").await;
    let owner = crate::common::pool(&e);
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    let url = "https://api.nonagentic.ai/embedding/v1";
    for (service, format, dest) in [
        ("embedding", "openai_embeddings", url),
        ("reranker", "cohere_rerank", "https://10.0.0.5/v1"),
    ] {
        sqlx::query(
            "INSERT INTO tenant_service_endpoint
                 (tenant_id, service, destination_url, api_format, model, settings, secret_id,
                  version, updated_by)
             VALUES ($1, $2, $3, $4, 'm-1', '{}'::jsonb, $5, 1, 'test')",
        )
        .bind(tenant)
        .bind(service)
        .bind(dest)
        .bind(format)
        .bind(Uuid::new_v4())
        .execute(owner)
        .await
        .unwrap();
    }
    sqlx::query("UPDATE slot_sync_outbox SET status = 'succeeded', attempts = 1")
        .execute(owner)
        .await
        .unwrap();
    let drained = carebus_api::services::drain_slot_sync(&e.state, tenant)
        .await
        .unwrap();
    assert_eq!(drained.succeeded, 0, "nothing is due by itself");
    assert!(fake.lock().unwrap().provider_puts.is_empty());

    let report = carebus_api::services::reconcile_slot_sync(&e.state)
        .await
        .unwrap();
    assert_eq!(report.drift_found, 1, "only the gateway row: {report:?}");
    let due: Vec<String> =
        sqlx::query_scalar("SELECT service FROM slot_sync_outbox WHERE status <> 'succeeded'")
            .fetch_all(owner)
            .await
            .unwrap();
    assert_eq!(due, ["embedding"]);
    carebus_api::services::drain_slot_sync(&e.state, tenant)
        .await
        .unwrap();
    let puts = fake.lock().unwrap().provider_puts.clone();
    assert_eq!(puts.len(), 1, "{puts:?}");
    assert_eq!(puts[0].1["embed"]["base_url"], url, "{puts:?}");
    assert!(puts[0].1.get("rerank").is_none(), "{puts:?}");
}

/// @verify=TSCF.5.1
#[tokio::test]
async fn anthropic_probe_sends_version_header() {
    type Seen = Arc<Mutex<Vec<(Option<String>, Option<String>)>>>;
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let app = Router::new().route(
        "/v1/models",
        axum::routing::get(move |h: HeaderMap| {
            let log = log.clone();
            async move {
                let hdr = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
                log.lock()
                    .unwrap()
                    .push((hdr("x-api-key"), hdr("anthropic-version")));
                Json(json!({"data": []}))
            }
        }),
    );
    let stub = crate::common::fakes::serve(app).await;
    let e = crate::common::env_with("ts-anthropic-probe", |c| {
        c.source_fetch_allow_loopback = true;
    })
    .await;
    let (s, v) = services_put(
        &e,
        "llm_medium",
        &admin(),
        json!({
            "destination_url": stub,
            "provider": "acme",
            "api_format": "anthropic_messages",
            "model": "claude-1",
            "token": "anthropic-secret"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, b) = services_test(&e, "llm_medium", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "reachable", "{b}");
    let got = seen.lock().unwrap().clone();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0.as_deref(), Some("anthropic-secret"));
    assert_eq!(got[0].1.as_deref(), Some("2023-06-01"));
}

/// G3 + G2: every synced slot carries its stored api_key (first sync with a sibling row and a
/// changed base_url without re-sending the token), and a non-public destination is skipped while
/// public siblings still sync.
#[tokio::test]
async fn local_slot_sync_skips_resolved_nonpublic_and_keeps_key() {
    let (rag, puts) = providers_stub().await;
    let e = crate::common::env_with("ts-slot-key-skip", |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(rag);
        c.strata_rag_token = Some(crate::common::fakes::RAG_TOKEN.into());
    })
    .await;

    // First sync with a sibling row: saving the chat tier sends the full set including the
    // embedding row's stored token as api_key.
    let (s, v) = services_put(
        &e,
        "embedding",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "openai_embeddings",
            "model": "embed-1",
            "token": "emb-key",
            "settings": {"dimensions": 1024}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = services_put(
        &e,
        "llm_medium",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "chat-1",
            "token": "chat-key"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    {
        let got = puts.lock().unwrap();
        let body = &got.last().expect("the chat sync put").1;
        assert_eq!(body["embed"]["api_key"], "emb-key", "{body}");
        assert_eq!(body["chat"]["api_key"], "chat-key", "{body}");
    }

    // Changed base_url without a new token keeps the stored local token and attaches it as api_key.
    let (s, v) = services_put(
        &e,
        "embedding",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.35/v1",
            "api_format": "openai_embeddings",
            "model": "embed-2",
            "settings": {"dimensions": 1024}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    {
        let got = puts.lock().unwrap();
        let body = &got.last().expect("the changed-base-url sync put").1;
        assert_eq!(body["embed"]["base_url"], "https://93.184.216.35/v1");
        assert_eq!(body["embed"]["api_key"], "emb-key", "{body}");
    }

    // A non-public destination is omitted from the full set while the public chat sibling syncs.
    let (s, v) = services_put(
        &e,
        "embedding",
        &admin(),
        json!({
            "destination_url": "https://10.0.0.5/v1",
            "api_format": "openai_embeddings",
            "model": "embed-3",
            "settings": {"dimensions": 1024}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    {
        let got = puts.lock().unwrap();
        let body = &got.last().expect("the skipped-destination sync put").1;
        assert!(body.get("embed").is_none(), "{body}");
        assert_eq!(body["chat"]["api_key"], "chat-key", "{body}");
    }
}

/// G4: strata rejects embedding dims != 1024 and a model containing '@' by refusing the whole
/// full-set PUT; those rows are skipped with a logged reason while valid siblings still sync.
#[tokio::test]
async fn local_slot_sync_strata_admission_does_not_poison() {
    let (rag, puts) = providers_stub().await;
    let e = crate::common::env_with("ts-slot-admission", |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(rag);
        c.strata_rag_token = Some(crate::common::fakes::RAG_TOKEN.into());
    })
    .await;

    // dims 768 is accepted by the contract settings schema (minimum 1) but strata rejects it.
    let (s, v) = services_put(
        &e,
        "embedding",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "openai_embeddings",
            "model": "embed-bad",
            "token": "emb-key",
            "settings": {"dimensions": 768}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "dimensions 768 must stay saveable: {v}");
    // A skipped row that was never pushed sends no provider PUT at all.
    assert!(
        puts.lock().unwrap().is_empty(),
        "an embedding with dims 768 must not be sent to strata"
    );

    // A valid sibling still syncs (and its api_key is carried).
    let (s, v) = services_put(
        &e,
        "reranker",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "cohere_rerank",
            "model": "rerank-1",
            "token": "rerank-key"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    {
        let puts_guard = puts.lock().unwrap();
        let body = &puts_guard.last().unwrap().1;
        assert!(body.get("embed").is_none(), "{body}");
        assert_eq!(body["rerank"]["api_key"], "rerank-key", "{body}");
    }

    // A model containing '@' is skipped too; valid siblings keep syncing.
    let (s, v) = services_put(
        &e,
        "embedding",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "openai_embeddings",
            "model": "acme@v1",
            "settings": {"dimensions": 1024}
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = services_put(
        &e,
        "llm_medium",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "chat-1",
            "token": "chat-key"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    {
        let puts_guard = puts.lock().unwrap();
        let body = &puts_guard.last().unwrap().1;
        assert!(body.get("embed").is_none(), "{body}");
        assert_eq!(body["chat"]["api_key"], "chat-key", "{body}");
        assert_eq!(body["rerank"]["api_key"], "rerank-key", "{body}");
    }
}

/// G5: a token-only strata PUT clears a previously stored destination_url; resolution then uses
/// the deployment URL with the tenant token.
#[tokio::test]
async fn token_only_strata_put_clears_url() {
    async fn stub() -> (String, Arc<Mutex<Vec<String>>>) {
        let seen: Arc<Mutex<Vec<String>>> = Arc::default();
        let log = seen.clone();
        let app = Router::new().fallback(move |h: HeaderMap| {
            let log = log.clone();
            async move {
                let auth = h
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                log.lock().unwrap().push(auth);
                (
                    StatusCode::OK,
                    Json(json!({"id": crate::common::fakes::NEW_STORE})),
                )
            }
        });
        (crate::common::fakes::serve(app).await, seen)
    }
    let (deployment_url, deployment_seen) = stub().await;
    let (override_url, override_seen) = stub().await;
    let e = crate::common::env_with("ts-strata-clear", |c| {
        c.source_fetch_allow_loopback = true;
        c.strata_rag_url = Some(deployment_url.clone());
        c.strata_rag_token = Some("deployment-token".into());
    })
    .await;

    let (s, v) = services_put(
        &e,
        "strata_rag",
        &admin(),
        json!({"destination_url": override_url.clone(), "token": "tenant-token-1"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["destination_url"].as_str(), Some(override_url.as_str()));

    let (s, v) = services_put(
        &e,
        "strata_rag",
        &admin(),
        json!({"token": "tenant-token-2"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["destination_url"], Value::Null);
    assert_eq!(v["token_present"], true);

    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    let (base, _) = carebus_api::services::strata_target(
        &e.state,
        tenant,
        carebus_api::strata_tokens::StrataApp::Rag,
    )
    .await
    .unwrap()
    .expect("a stratum target");
    assert_eq!(base, deployment_url);

    let (s, b) = send(
        &e.app,
        http_json(
            "POST",
            "/api/knowledge/stores",
            Some(&admin()),
            json!({"kind": "leaf", "name": "warranty"}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    assert_eq!(
        *deployment_seen.lock().unwrap(),
        vec!["Bearer tenant-token-2".to_string()]
    );
    assert!(
        override_seen.lock().unwrap().is_empty(),
        "the cleared tenant URL must not be called"
    );
}

/// G6: a query-bearing public https destination is allowed and preserved.
#[tokio::test]
async fn query_bearing_destination_is_allowed() {
    let e = crate::common::env("ts-query-url").await;
    let dest = "https://93.184.216.34/v1?api-version=2024-01-01";
    let (s, v) = services_put(
        &e,
        "llm_small",
        &admin(),
        json!({
            "destination_url": dest,
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "m",
            "token": "t"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["destination_url"].as_str(), Some(dest));
    let (s, got) = services_get(&e, "llm_small").await;
    assert_eq!(s, StatusCode::OK, "{got}");
    assert_eq!(got["destination_url"].as_str(), Some(dest));
}

/// Path and query seen by the stub for a query-bearing destination probe.
type SeenPaths = Arc<Mutex<Vec<(String, Option<String>)>>>;

/// A query-bearing destination probes URL-aware: the request path is `/v1/models` and the
/// destination query stays a query (the path is not appended into the query string).
#[tokio::test]
async fn query_bearing_destination_probe_keeps_path_and_query_apart() {
    let seen: SeenPaths = Arc::default();
    let log = seen.clone();
    let app = Router::new().route(
        "/v1/models",
        axum::routing::get(move |uri: axum::http::Uri| {
            let log = log.clone();
            async move {
                log.lock()
                    .unwrap()
                    .push((uri.path().to_string(), uri.query().map(str::to_string)));
                Json(json!({"data": []}))
            }
        }),
    );
    let stub = crate::common::fakes::serve(app).await;
    let e = crate::common::env_with("ts-query-probe", |c| {
        c.source_fetch_allow_loopback = true;
    })
    .await;
    let dest = format!("{stub}/v1?api-version=2024-01-01");
    let (s, v) = services_put(
        &e,
        "llm_small",
        &admin(),
        json!({
            "destination_url": dest.clone(),
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "m",
            "token": "t"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["destination_url"].as_str(), Some(dest.as_str()));

    let (s, b) = services_test(&e, "llm_small", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "reachable", "{b}");
    assert_eq!(b["http_status"], 200);
    let got = seen.lock().unwrap();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, "/v1/models");
    assert_eq!(got[0].1.as_deref(), Some("api-version=2024-01-01"));
}

/// G7: over-long provider/model/api_format return 422 invalid_field naming each field, not 500.
#[tokio::test]
async fn overlong_write_fields_are_422_invalid_field() {
    let e = crate::common::env("ts-overlong").await;
    let (s, b) = services_put(
        &e,
        "llm_small",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "p".repeat(121),
            "api_format": "f".repeat(65),
            "model": "m".repeat(201),
            "token": "t"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["type"], "invalid_field", "{b}");
    let mut fields: Vec<&str> = b["errors"]
        .as_array()
        .expect("field issues")
        .iter()
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    fields.sort();
    assert_eq!(fields, ["api_format", "model", "provider"], "{b}");
    assert!(
        b["errors"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["code"] == "invalid_field"),
        "{b}"
    );
}

/// G9: a jeveration row saved without api_format still probes the catalogue /health path.
#[tokio::test]
async fn jeveration_probe_without_stored_format() {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    let app = Router::new().route(
        "/health",
        axum::routing::get(move |h: HeaderMap| {
            let log = log.clone();
            async move {
                let auth = h
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                log.lock().unwrap().push(auth);
                StatusCode::OK
            }
        }),
    );
    let stub = crate::common::fakes::serve(app).await;
    let e = crate::common::env_with("ts-jeveration-probe", |c| {
        c.source_fetch_allow_loopback = true;
    })
    .await;
    let (s, v) = services_put(
        &e,
        "jeveration",
        &admin(),
        json!({"destination_url": stub, "token": "jev-token"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["api_format"], Value::Null);
    assert_eq!(v["token_present"], true);
    let (s, b) = services_test(&e, "jeveration", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "reachable", "{b}");
    assert_eq!(b["http_status"], 200);
    assert_eq!(b["source"], "tenant");
    assert_eq!(*seen.lock().unwrap(), vec!["Bearer jev-token".to_string()]);
}

/// G1: a strata override answering 302 to another host is not followed and fails closed as
/// destination_not_allowed (both strata_rag and strata_ingest paths).
#[tokio::test]
async fn strata_override_refuses_redirect_and_pins_dns() {
    let target_hits: Arc<Mutex<usize>> = Arc::default();
    let th = target_hits.clone();
    let target_app = Router::new().fallback(move || {
        let th = th.clone();
        async move {
            *th.lock().unwrap() += 1;
            (StatusCode::OK, Json(json!({})))
        }
    });
    let target_url = crate::common::fakes::serve(target_app).await;
    let location =
        axum::http::header::HeaderValue::from_str(&format!("{target_url}/api/stores")).unwrap();

    let redirect_hits: Arc<Mutex<usize>> = Arc::default();
    let rh = redirect_hits.clone();
    let loc = location.clone();
    let redirect_app = Router::new().fallback(move || {
        let rh = rh.clone();
        let loc = loc.clone();
        async move {
            *rh.lock().unwrap() += 1;
            (StatusCode::FOUND, [(axum::http::header::LOCATION, loc)]).into_response()
        }
    });
    let redirect_url = crate::common::fakes::serve(redirect_app).await;
    let e = crate::common::env_with("ts-strata-redirect", |c| {
        c.source_fetch_allow_loopback = true;
    })
    .await;

    let (s, v) = services_put(
        &e,
        "strata_rag",
        &admin(),
        json!({"destination_url": redirect_url.clone(), "token": "rag-tenant-token"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, b) = send(
        &e.app,
        http_json(
            "POST",
            "/api/knowledge/stores",
            Some(&admin()),
            json!({"kind": "leaf", "name": "warranty"}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["error"]["code"], "destination_not_allowed", "{b}");
    assert_eq!(*redirect_hits.lock().unwrap(), 1);
    assert_eq!(
        *target_hits.lock().unwrap(),
        0,
        "the redirect target must not be followed"
    );

    let (s, v) = services_put(
        &e,
        "strata_ingest",
        &admin(),
        json!({"destination_url": redirect_url.clone(), "token": "ingest-tenant-token"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, b) = send(&e.app, get("/api/ingest/jobs", Some(&admin()))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["error"]["code"], "destination_not_allowed", "{b}");
    assert_eq!(*redirect_hits.lock().unwrap(), 2);
    assert_eq!(
        *target_hits.lock().unwrap(),
        0,
        "the redirect target must not be followed"
    );
}

#[tokio::test]
async fn migration_0044_backfills_and_0045_drops_legacy_provider_tables() {
    // Initialise the shared test server + role, then take a fresh database.
    let _init = crate::common::env("ts-migrate-init").await;
    let url = crate::common::fresh_database().await;
    let pool = sqlx::PgPool::connect(&url).await.unwrap();

    // Apply migrations 0001..0043 from a copy (same bytes/checksums).
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let tmp = std::env::temp_dir().join(format!("ts-mig-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    for entry in std::fs::read_dir(&src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.as_str() < "0044" && name.ends_with(".sql") {
            std::fs::copy(entry.path(), tmp.join(&name)).unwrap();
        }
    }
    sqlx::migrate::Migrator::new(tmp.as_path())
        .await
        .unwrap()
        .run(&pool)
        .await
        .unwrap();

    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    let source_key = crate::common::source_key();
    let keyring = crate::common::test_keyring();
    let (p1, p2) = (Uuid::new_v4(), Uuid::new_v4());
    let s1 = keyring.seal(
        &carebus_api::provider_keyring::provider_scope(tenant, p1),
        "openai-secret",
    );
    // p2 carries only the pre-0031 legacy envelope (secret_enc), as a real pre-0031 row can.
    let p2_enc = carebus_api::provider_secret::seal_token(&source_key, p2, "laya-secret");
    sqlx::query(
        "INSERT INTO llm_providers
             (tenant_id, id, name, kind, base_url, secret_sealed, secret_fpr, secret_updated_at,
              version, updated_by)
         VALUES ($1, $2, 'Acme', 'openai', 'https://acme.example.com/v1', $3, $4, now(), 3, 'test')",
    )
    .bind(tenant)
    .bind(p1)
    .bind(s1.sealed.as_str())
    .bind(s1.fingerprint.as_str())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO llm_providers
             (tenant_id, id, name, kind, base_url, secret_enc, version, updated_by)
         VALUES ($1, $2, 'Laya', 'laya', 'https://laya.example.com/laya', $3, 5, 'test')",
    )
    .bind(tenant)
    .bind(p2)
    .bind(p2_enc.as_str())
    .execute(&pool)
    .await
    .unwrap();
    for (use_name, provider, model) in [
        ("qualify", p1, "small-m"),
        ("research", p1, "medium-m"),
        ("research_write", p1, "large-m"),
        ("gates", p2, "jev-latest"),
    ] {
        sqlx::query(
            "INSERT INTO llm_provider_uses (tenant_id, \"use\", provider_id, model, updated_by)
             VALUES ($1, $2, $3, $4, 'test')",
        )
        .bind(tenant)
        .bind(use_name)
        .bind(provider)
        .bind(model)
        .execute(&pool)
        .await
        .unwrap();
    }

    // The full migration set applies 0044 (backfill) and 0045 (contract drop).
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();

    type Row = (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Uuid,
        Option<String>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT service, destination_url, provider, api_format, model, secret_id, secret_sealed,
                secret_enc
           FROM tenant_service_endpoint ORDER BY service",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 4, "{rows:?}");
    type Expected<'a> = (
        &'a str,
        &'a str,
        &'a str,
        &'a str,
        &'a str,
        Uuid,
        Option<&'a str>,
        Option<&'a str>,
        &'a str,
    );
    let expect: [Expected<'_>; 4] = [
        (
            "decision_model",
            "https://laya.example.com/laya",
            "Laya",
            "systemone_jev",
            "jev-latest",
            p2,
            None,
            Some(p2_enc.as_str()),
            "laya-secret",
        ),
        (
            "llm_large",
            "https://acme.example.com/v1",
            "Acme",
            "openai_chat",
            "large-m",
            p1,
            Some(s1.sealed.as_str()),
            None,
            "openai-secret",
        ),
        (
            "llm_medium",
            "https://acme.example.com/v1",
            "Acme",
            "openai_chat",
            "medium-m",
            p1,
            Some(s1.sealed.as_str()),
            None,
            "openai-secret",
        ),
        (
            "llm_small",
            "https://acme.example.com/v1",
            "Acme",
            "openai_chat",
            "small-m",
            p1,
            Some(s1.sealed.as_str()),
            None,
            "openai-secret",
        ),
    ];
    let secrets = carebus_api::provider_secret::Secrets {
        source_key: Some(&source_key),
        keyring: Some(&keyring),
    };
    for (row, exp) in rows.iter().zip(expect.iter()) {
        assert_eq!(row.0.as_str(), exp.0);
        assert_eq!(row.1.as_deref(), Some(exp.1));
        assert_eq!(row.2.as_deref(), Some(exp.2));
        assert_eq!(row.3.as_deref(), Some(exp.3));
        assert_eq!(row.4.as_deref(), Some(exp.4));
        assert_eq!(row.5, exp.5);
        assert_eq!(row.6.as_deref(), exp.6);
        assert_eq!(row.7.as_deref(), exp.7);
        let opened = carebus_api::provider_secret::open(
            secrets,
            tenant,
            row.5,
            row.6.as_deref(),
            row.7.as_deref(),
        )
        .unwrap();
        assert_eq!(opened.as_deref(), Some(exp.8));
    }
    let rls: bool = sqlx::query_scalar(
        "SELECT relrowsecurity FROM pg_class WHERE relname = 'tenant_service_endpoint'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(rls);
    let policy: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_policies
          WHERE schemaname = 'public' AND tablename = 'tenant_service_endpoint'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(policy, 1);
    let grants: (bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('carebus_app', 'tenant_service_endpoint', 'SELECT'),
                has_table_privilege('carebus_app', 'tenant_service_endpoint', 'INSERT'),
                has_table_privilege('carebus_app', 'tenant_service_endpoint', 'UPDATE'),
                has_table_privilege('carebus_app', 'tenant_service_endpoint', 'DELETE')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(grants, (true, true, true, true));
    for table in [
        "llm_providers",
        "llm_provider_uses",
        "tenant_llm_settings",
        "platform_llm_default",
    ] {
        let exists: bool = sqlx::query_scalar("SELECT to_regclass($1::text) IS NOT NULL")
            .bind(table)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(!exists, "{table} must be dropped by migration 0045");
    }
    pool.close().await;
    let _ = std::fs::remove_dir_all(tmp);
}

/// The contract drop keeps `tenant_service_endpoint.secret_enc` and its `CAREBUS_SOURCE_KEY` reader
/// because backfilled rows may carry only the pre-0031 legacy envelope. The services reader path
/// (`load_registration` -> `provider_secret::open`) must still open such a row.
#[tokio::test]
async fn legacy_secret_enc_row_still_opens_through_the_services_reader() {
    let e = crate::common::env("ts-legacy-secret-enc").await;
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    let secret_id = Uuid::new_v4();
    let enc = carebus_api::provider_secret::seal_token(
        &crate::common::source_key(),
        secret_id,
        "legacy-enc-token",
    );
    sqlx::query(
        "INSERT INTO tenant_service_endpoint
             (tenant_id, service, destination_url, provider, api_format, model, settings,
              secret_enc, secret_id, version, updated_by)
         VALUES ($1, 'llm_small', 'https://93.184.216.34/v1', 'acme', 'openai_chat', 'small-1',
                 '{}'::jsonb, $2, $3, 1, 'test')",
    )
    .bind(tenant)
    .bind(&enc)
    .bind(secret_id)
    .execute(crate::common::pool(&e))
    .await
    .unwrap();
    let registration = carebus_api::services::load_registration(&e.state, tenant, "llm_small")
        .await
        .unwrap()
        .expect("the row exists");
    assert_eq!(registration.token.as_deref(), Some("legacy-enc-token"));
    let (s, v) = services_get(&e, "llm_small").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["token_present"], true);
    assert!(!v.to_string().contains("legacy-enc-token"));
}

#[tokio::test]
async fn qualify_resolves_the_tenants_llm_small_row() {
    let e = crate::common::env("ts-qualify-row").await;
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    let (s, v) = services_put(
        &e,
        "llm_small",
        &admin(),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "provider": "acme",
            "api_format": "openai_chat",
            "model": "small-1",
            "token": "tok-qualify"
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let q = carebus_api::chat_q::qualifier_for(&e.state, tenant)
        .await
        .expect("llm_small resolves");
    assert!(matches!(*q, carebus_api::chat_q::AnyQualifier::Provider(_)));
}

/// Contract drop (#143): the legacy provider tables are gone, and the removed platform/env
/// fallbacks are still not resurrection paths. With no `tenant_service_endpoint` row the qualifier
/// and the services view stay typed `unconfigured`.
#[tokio::test]
async fn legacy_provider_tables_are_dropped_and_no_platform_fallback_remains() {
    let e = crate::common::env("ts-legacy-dropped").await;
    let owner = crate::common::pool(&e);
    for table in [
        "llm_providers",
        "llm_provider_uses",
        "tenant_llm_settings",
        "platform_llm_default",
    ] {
        let exists: bool = sqlx::query_scalar("SELECT to_regclass($1::text) IS NOT NULL")
            .bind(table)
            .fetch_one(owner)
            .await
            .unwrap();
        assert!(!exists, "{table} must be dropped by migration 0045");
    }
    let mut st = e.state.clone();
    st.qualifier_override = Arc::new(carebus_api::chat_q::QualifierOverride::none());
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    let err = carebus_api::chat_q::qualifier_for(&st, tenant)
        .await
        .unwrap_err();
    assert_eq!(err.code(), "unconfigured");
    let (s, v) = services_get(&e, "llm_small").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["source"], "unconfigured");
    assert_eq!(v["token_present"], false);
}
