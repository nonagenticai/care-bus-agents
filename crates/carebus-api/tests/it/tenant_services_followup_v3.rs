//! Tenant-services follow-ups 3 (#191): the amended contract v2 pins, the destination policy
//! convergence, RFC 9457 problem bodies with `instance`/`request_id` and 405 `Allow` + preserved
//! headers, unknown services subpaths as problems, strata probe policy precedence, blank-destination
//! `required_any_of`, `media_discovery` catalogue parity and the fixture/source cleanup checks.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::{Json, Router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use uuid::Uuid;

use crate::common::{admin, assert_fields, get, json as http_json, send};

const CATALOGUE: &str =
    include_str!("../../../../docs/contracts/tenant-services/v1/catalogue.json");
const DESTINATION_POLICY: &str =
    include_str!("../../../../docs/contracts/tenant-services/v1/destination-policy.json");
const CONTRACT_MD: &str = include_str!("../../../../docs/contracts/tenant-services/v1/contract.md");

fn sha256_hex(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    hex::encode(h.finalize())
}

/// Send `req` and return `(status, response headers, parsed JSON body)`.
async fn raw(app: &Router, req: Request<Body>) -> (StatusCode, HeaderMap, Value) {
    let resp = app
        .clone()
        .oneshot(req)
        .await
        .expect("router is infallible");
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, headers, body)
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
}

fn content_type(headers: &HeaderMap) -> &str {
    header_str(headers, "content-type")
}

/// Assert the RFC 9457 problem body's type, title, status code and instance.
fn assert_problem(body: &Value, typ: &str, title: &str, status: u64, instance: &str) {
    assert_eq!(body["type"], typ, "{body}");
    assert_eq!(body["title"], title, "{body}");
    assert_eq!(body["status"], status, "{body}");
    assert_eq!(body["instance"], instance, "{body}");
}

/// @verify=TSC3.1.1
#[test]
fn contract_v2_files_are_pinned() {
    assert_eq!(
        sha256_hex(CATALOGUE),
        "2693128a1813a4e67dbeae6c94f044424b2e96984b03ccca041296c9415db909"
    );
    assert_eq!(
        sha256_hex(DESTINATION_POLICY),
        "dbc6f095fb67fb3c70e08a050d7e4c97c9e8642db2d876ebc7ccc4ffcaa14f0f"
    );
    assert_eq!(
        sha256_hex(CONTRACT_MD),
        "1bdab2519c8321ebea5f265fb0dab355e2ff661851607fcf30849b5ef072c9a6"
    );
    let cat: Value = serde_json::from_str(CATALOGUE).unwrap();
    let services = cat["services"].as_array().expect("services array");
    let keys: Vec<&str> = services
        .iter()
        .map(|s| s["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys.len(), 18, "the canonical catalogue has 18 keys");
    assert_eq!(keys[15], "media_discovery");
    assert_eq!(keys[16], "strata_rag");
    assert_eq!(keys[17], "strata_ingest");
    let policy: Value = serde_json::from_str(DESTINATION_POLICY).unwrap();
    assert_eq!(policy["schema_version"], "v1");
    assert!(policy["policy"]["refuse_hosts"].is_array());
    assert!(policy["reason_codes"]["not_public"].is_string());
}

/// @verify=TSC3.3.1
#[tokio::test]
async fn problem_carries_instance_request_id_and_echo() {
    let e = crate::common::env("ts3-problem-fields").await;
    let mut req = http_json(
        "PUT",
        "/api/services/llm_medium",
        Some(&admin()),
        json!({
            "destination_url": "https://93.184.216.34/v1",
            "api_format": "openai_chat",
            "model": "m",
            "token": "t"
        }),
    );
    req.headers_mut()
        .insert("x-request-id", "req-abc-123".parse().unwrap());
    let (status, headers, body) = raw(&e.app, req).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(content_type(&headers), "application/problem+json");
    assert_problem(
        &body,
        "missing_required_field",
        "Unprocessable Entity",
        422,
        "/api/services/llm_medium",
    );
    assert_eq!(body["request_id"], "req-abc-123");
    assert_eq!(header_str(&headers, "x-request-id"), "req-abc-123");

    // No inbound id: a UUID is minted, echoed and carried in the problem body.
    let (status, headers, body) = raw(
        &e.app,
        http_json(
            "PUT",
            "/api/services/llm_medium",
            Some(&admin()),
            json!({
                "destination_url": "https://93.184.216.34/v1",
                "api_format": "openai_chat",
                "model": "m",
                "token": "t"
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let minted = header_str(&headers, "x-request-id").to_string();
    assert_eq!(minted.len(), 36, "a minted UUID: {minted}");
    assert_eq!(body["request_id"], minted.as_str());
    assert_eq!(body["instance"], "/api/services/llm_medium");

    // An invalid inbound id is replaced by a minted UUID.
    let mut req = http_json(
        "PUT",
        "/api/services/llm_medium",
        Some(&admin()),
        json!({"destination_url": "https://93.184.216.34/v1"}),
    );
    req.headers_mut()
        .insert("x-request-id", "bad id!".parse().unwrap());
    let (_, headers, body) = raw(&e.app, req).await;
    let echoed = header_str(&headers, "x-request-id");
    assert_ne!(echoed, "bad id!");
    assert_eq!(echoed.len(), 36, "a minted UUID: {echoed}");
    assert_eq!(body["request_id"], echoed);
}

/// @verify=TSC3.3.2
#[tokio::test]
async fn services_405_is_problem_with_allow() {
    let e = crate::common::env("ts3-405-allow").await;
    // /api/services -> Allow: GET
    let mut req = Request::post("/api/services").body(Body::empty()).unwrap();
    req.headers_mut()
        .insert("x-request-id", "req-405".parse().unwrap());
    let (status, headers, body) = raw(&e.app, req).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{body}");
    assert_eq!(content_type(&headers), "application/problem+json");
    assert_problem(
        &body,
        "method_not_allowed",
        "Method Not Allowed",
        405,
        "/api/services",
    );
    assert_eq!(body["request_id"], "req-405");
    assert_eq!(header_str(&headers, "x-request-id"), "req-405");
    assert_eq!(header_str(&headers, "allow"), "GET");

    // /api/services/{service} -> Allow: GET, PUT, DELETE
    let req = Request::post("/api/services/llm_medium")
        .body(Body::empty())
        .unwrap();
    let (status, headers, body) = raw(&e.app, req).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{body}");
    assert_eq!(content_type(&headers), "application/problem+json");
    assert_eq!(body["type"], "method_not_allowed", "{body}");
    assert_eq!(body["instance"], "/api/services/llm_medium");
    assert_eq!(header_str(&headers, "allow"), "GET, PUT, DELETE");
    assert!(!header_str(&headers, "x-request-id").is_empty());

    // /api/services/{service}/test -> Allow: POST
    let req = Request::get("/api/services/llm_medium/test")
        .body(Body::empty())
        .unwrap();
    let (status, headers, body) = raw(&e.app, req).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{body}");
    assert_eq!(content_type(&headers), "application/problem+json");
    assert_eq!(body["type"], "method_not_allowed", "{body}");
    assert_eq!(body["instance"], "/api/services/llm_medium/test");
    assert_eq!(header_str(&headers, "allow"), "POST");
    assert!(!header_str(&headers, "x-request-id").is_empty());
}

/// @verify=TSC3.3.3
#[tokio::test]
async fn unknown_services_subpath_is_problem_404() {
    let e = crate::common::env("ts3-404-problem").await;
    let mut req = get("/api/services/llm_medium/extra", Some(&admin()));
    req.headers_mut()
        .insert("x-request-id", "req-404".parse().unwrap());
    let (status, headers, body) = raw(&e.app, req).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(content_type(&headers), "application/problem+json");
    assert_problem(
        &body,
        "not_found",
        "Not Found",
        404,
        "/api/services/llm_medium/extra",
    );
    assert_eq!(body["request_id"], "req-404");
    assert_eq!(header_str(&headers, "x-request-id"), "req-404");

    // Outside /api/services* the 404 stays the app-wide envelope.
    let (status, body) = send(&e.app, get("/api/nope", None)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found", "{body}");
}

/// @verify=TSC3.4.1
#[tokio::test]
async fn strata_probe_policy_before_token() {
    let e = crate::common::env("ts3-strata-probe-policy").await;
    // A refused strata draft destination with no token is destination_not_allowed, not unconfigured.
    let (status, _, body) = raw(
        &e.app,
        http_json(
            "POST",
            "/api/services/strata_rag/test",
            Some(&admin()),
            json!({"destination_url": "http://example.test/v1"}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["state"], "destination_not_allowed", "{body}");
    assert_eq!(body["source"], "draft");
    assert_ne!(body["state"], "unconfigured");

    // A refused stored override URL without a tenant token is destination_not_allowed too.
    let owner = crate::common::pool(&e);
    let tenant: Uuid = crate::common::BOOT_TENANT.parse().unwrap();
    sqlx::query(
        "INSERT INTO tenant_service_endpoint
             (tenant_id, service, destination_url, api_format, model, settings, secret_id,
              version, updated_by)
         VALUES ($1, 'strata_rag', 'http://example.test/v1', 'native', NULL, '{}'::jsonb, $2, 1, 'test')",
    )
    .bind(tenant)
    .bind(Uuid::new_v4())
    .execute(owner)
    .await
    .unwrap();
    let (status, _, body) = raw(
        &e.app,
        http_json(
            "POST",
            "/api/services/strata_rag/test",
            Some(&admin()),
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["state"], "destination_not_allowed", "{body}");
    assert_eq!(body["source"], "tenant");

    // A policy-passing tenant URL with no token still hits the token short-circuit: unconfigured.
    let (status, _, body) = raw(
        &e.app,
        http_json(
            "POST",
            "/api/services/strata_rag/test",
            Some(&admin()),
            json!({"destination_url": "https://93.184.216.34/v1"}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["state"], "unconfigured", "{body}");
}

/// @verify=TSC3.4.2
#[tokio::test]
async fn blank_destination_does_not_satisfy_required_any_of() {
    let e = crate::common::env("ts3-blank-destination").await;
    for body in [
        json!({"destination_url": ""}),
        json!({"destination_url": null}),
        json!({}),
    ] {
        let (status, headers, b) = raw(
            &e.app,
            http_json("PUT", "/api/services/strata_rag", Some(&admin()), body),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
        assert_eq!(content_type(&headers), "application/problem+json");
        assert_eq!(b["type"], "missing_required_field", "{b}");
        assert!(
            b["errors"]
                .as_array()
                .expect("errors")
                .iter()
                .any(|f| f["field"] == "destination_url" && f["code"] == "missing_required_field"),
            "{b}"
        );
    }

    // Store an override URL + token, then a token-only PUT clears the stored destination_url.
    let (s, b) = send(
        &e.app,
        http_json(
            "PUT",
            "/api/services/strata_rag",
            Some(&admin()),
            json!({"destination_url": "https://93.184.216.34/v1", "token": "tenant-tok-1"}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["destination_url"], "https://93.184.216.34/v1");
    assert_eq!(b["token_present"], true);

    let (s, b) = send(
        &e.app,
        http_json(
            "PUT",
            "/api/services/strata_rag",
            Some(&admin()),
            json!({"token": "tenant-tok-2"}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["destination_url"], Value::Null);
    assert_eq!(b["token_present"], true);
    assert_eq!(b["source"], "tenant");

    // A blank destination together with a token clears the stored URL too.
    let (s, b) = send(
        &e.app,
        http_json(
            "PUT",
            "/api/services/strata_rag",
            Some(&admin()),
            json!({"destination_url": "https://93.184.216.34/v1"}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["destination_url"], "https://93.184.216.34/v1");
    let (s, b) = send(
        &e.app,
        http_json(
            "PUT",
            "/api/services/strata_rag",
            Some(&admin()),
            json!({"destination_url": "", "token": "tenant-tok-3"}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["destination_url"], Value::Null);
    assert_eq!(b["token_present"], true);

    // DELETE removes the override and restores standard_dependency.
    let (s, b) = send(
        &e.app,
        http_json(
            "DELETE",
            "/api/services/strata_rag",
            Some(&admin()),
            json!({}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["source"], "standard_dependency");
    assert_eq!(b["destination_url"], Value::Null);
    assert_eq!(b["token_present"], false);
}

/// @verify=TSC3.5.1
#[tokio::test]
async fn media_discovery_registers_lists_and_probes() {
    let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let log = seen.clone();
    let stub_app = Router::new().route(
        "/health",
        axum::routing::get(move |method: axum::http::Method, h: HeaderMap| {
            let log = log.clone();
            async move {
                let auth = h
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                log.lock().unwrap().push((method.to_string(), auth));
                Json(json!({"status": "ok"}))
            }
        }),
    );
    let stub = crate::common::fakes::serve(stub_app).await;
    let e = crate::common::env_with("ts3-media-discovery", |c| {
        c.source_fetch_allow_loopback = true;
    })
    .await;

    // Listed in catalogue order; absent is unconfigured and a probe sends nothing.
    let (s, list) = send(&e.app, get("/api/services", Some(&admin()))).await;
    assert_eq!(s, StatusCode::OK, "{list}");
    let keys: Vec<&str> = list["services"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["service"].as_str().unwrap())
        .collect();
    assert_eq!(keys.len(), 18);
    assert_eq!(keys[15], "media_discovery");
    let row = list["services"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v.get("service").and_then(Value::as_str) == Some("media_discovery"))
        .expect("media_discovery row");
    assert_eq!(row["source"], "unconfigured");
    let (s, _, b) = raw(
        &e.app,
        http_json(
            "POST",
            "/api/services/media_discovery/test",
            Some(&admin()),
            json!({}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "unconfigured", "{b}");
    assert!(seen.lock().unwrap().is_empty());

    // destination_url and token are both required.
    let (s, _, b) = raw(
        &e.app,
        http_json(
            "PUT",
            "/api/services/media_discovery",
            Some(&admin()),
            json!({"destination_url": stub.clone()}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["type"], "token_required", "{b}");

    let (s, b) = send(
        &e.app,
        http_json(
            "PUT",
            "/api/services/media_discovery",
            Some(&admin()),
            json!({"destination_url": stub.clone(), "token": "media-tok"}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_fields(
        &b,
        &[
            ("service", "media_discovery"),
            ("source", "tenant"),
            ("api_format", "native"),
        ],
    );
    assert_eq!(b["token_present"], true);
    assert!(!b.to_string().contains("media-tok"), "{b}");

    let (s, list) = send(&e.app, get("/api/services", Some(&admin()))).await;
    assert_eq!(s, StatusCode::OK, "{list}");
    let row = list["services"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v.get("service").and_then(Value::as_str) == Some("media_discovery"))
        .expect("media_discovery row");
    assert_eq!(row["source"], "tenant");
    assert_eq!(row["destination_url"], stub.as_str());

    // By default the probe uses the service's first declared format (`native`) -> GET /health.
    let (s, _, b) = raw(
        &e.app,
        http_json(
            "POST",
            "/api/services/media_discovery/test",
            Some(&admin()),
            json!({}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["state"], "reachable", "{b}");
    assert_eq!(b["http_status"], 200);
    assert_eq!(b["source"], "tenant");
    assert_eq!(b["destination_url"], stub.as_str());
    let got = seen.lock().unwrap().clone();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, "GET");
    assert_eq!(got[0].1, "Bearer media-tok");
}

/// @verify=TSC3.6.1
#[test]
fn services_fixtures_match_server_text() {
    // The web service_error fixture's detail is the server's own policy message (and the contract
    // reason code text).
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../web/src/lib/api/fixtures/services/service_error.json"
    ))
    .unwrap();
    let denied = carebus_api::netguard::service_ip_decision(
        IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254)),
        false,
    )
    .expect_err("169.254.169.254 is link-local");
    assert_eq!(denied.reason_code, "link_local");
    let detail = denied.detail();
    assert_eq!(fixture["detail"].as_str(), Some(detail.as_str()));
    assert_eq!(
        fixture["errors"][0]["detail"].as_str(),
        Some(detail.as_str())
    );
    assert_eq!(fixture["type"], "destination_not_allowed");
    assert_eq!(fixture["status"], 422);
    let policy: Value = serde_json::from_str(DESTINATION_POLICY).unwrap();
    assert_eq!(
        policy["reason_codes"]["link_local"].as_str(),
        Some(detail.as_str())
    );

    // Dead helpers are gone / test-gated and FormatDef.probe_method is dropped.
    let services_src = include_str!("../../src/services.rs");
    for (needle, note) in [
        ("fn is_canonical", "is_canonical is removed"),
        ("probe_method", "FormatDef.probe_method is dropped"),
    ] {
        assert!(!services_src.contains(needle), "{note}");
    }
    let chat_pos = services_src
        .find("pub fn chat_base_for_format")
        .expect("chat_base_for_format exists (test-gated)");
    assert!(
        services_src[..chat_pos]
            .trim_end()
            .ends_with("#[cfg(test)]"),
        "chat_base_for_format is test-gated"
    );

    // The root README health example shows the status-only body.
    let readme = include_str!("../../../../README.md");
    assert!(
        readme.contains("{\"status\":\"ok\"}"),
        "README health example is current"
    );
    assert!(!readme.contains("{\"redis\":\"ok\",\"db\":\"ok\"}"));
}
