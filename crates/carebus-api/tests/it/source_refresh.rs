//! `POST /api/internal/knowledge/sources/{id}/resync`: the publish trigger. A site's deploy pipeline starts one
//! re-sync of a named source once its deploy is green, so a newly published page is ingested with no manual step.
//!
//! - `KNOWLEDGE_REFRESH_KEY` unset → 503 `refresh_not_configured` (the seam is closed until an operator opens it).
//! - A wrong bearer → 401; no `X-Active-Tenant-Id` → 400 (a source id names no tenant, and `sources` is
//!   row-level secured per tenant).
//! - A right one starts the run through the re-sync button's own path: 202, `started_by`
//!   `service:carebus-api-source-refresh`, audit `source.resync`.
//! - An unknown source is 404 `source_not_found`; a disabled one is 409 `source_disabled` — the same refusals the
//!   interactive route gives.
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};

use crate::common::{self, fakes};

const KEY: &str = "refresh-key-0123456789abcdefghij";
const WRONG: &str = "refresh-key-xxxxxxxxxxxxxxxxxxxxxxxx";
const SRC: &str = "/api/internal/knowledge/sources/{id}/resync";
const RUN: &str = "/api/internal/knowledge/sources/{id}/run";

fn set_key(c: &mut carebus_api::config::Config) {
    c.knowledge_refresh = carebus_api::config::RefreshKey::new(KEY);
}

/// One request to `uri` with `bearer` and the tenant header, either of which may be absent.
async fn call(
    e: &common::TestEnv,
    method: &str,
    uri: String,
    bearer: Option<&str>,
    tenant: Option<&str>,
) -> (StatusCode, Value) {
    let mut b = Request::builder().method(method).uri(uri);
    if let Some(t) = bearer {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    if let Some(t) = tenant {
        b = b.header("x-active-tenant-id", t);
    }
    common::send(&e.app, b.body(Body::empty()).unwrap()).await
}

fn website(name: &str, enabled: bool) -> Value {
    json!({"name": name, "type": "website", "target_store_id": fakes::LEAF, "enabled": enabled,
           "config": {"urls": ["https://help.example.nl/returns"]}})
}

async fn create(e: &common::TestEnv, body: Value) -> String {
    let admin = common::admin();
    let (s, b) = common::send(
        &e.app,
        common::json("POST", &common::j("/sources"), Some(&admin), body),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    b["id"].as_str().unwrap().to_string()
}

/// The trigger: `bearer` replaces the person token, and `tenant` is the `X-Active-Tenant-Id` header.
async fn trigger(
    e: &common::TestEnv,
    id: &str,
    bearer: Option<&str>,
    tenant: Option<&str>,
) -> (StatusCode, Value) {
    call(e, "POST", SRC.replace("{id}", id), bearer, tenant).await
}

/// The read half: the newest run of the source, refreshed before it is answered.
async fn read_run(
    e: &common::TestEnv,
    id: &str,
    bearer: Option<&str>,
    tenant: Option<&str>,
) -> (StatusCode, Value) {
    call(e, "GET", RUN.replace("{id}", id), bearer, tenant).await
}

#[tokio::test]
async fn unset_key_503_refresh_not_configured() {
    let (e, _fake) = fakes::sources_env("refresh-unset").await;
    let id = create(&e, website("Help centre", true)).await;
    let (s, b) = trigger(&e, &id, Some(KEY), Some(common::BOOT_TENANT)).await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE, "{b}");
    assert_eq!(b["error"]["code"], "refresh_not_configured", "{b}");
}

#[tokio::test]
async fn wrong_key_401_and_no_run() {
    let (e, _fake) = fakes::sources_env_with("refresh-wrong", set_key).await;
    let id = create(&e, website("Help centre", true)).await;
    let (s, b) = trigger(&e, &id, Some(WRONG), Some(common::BOOT_TENANT)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{b}");
    // no bearer at all is the same refusal, never a 500
    let (s, _) = trigger(&e, &id, None, Some(common::BOOT_TENANT)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let runs: i64 = sqlx::query_scalar("SELECT count(*) FROM source_runs WHERE source_id = $1")
        .bind(uuid::Uuid::parse_str(&id).unwrap())
        .fetch_one(&e.owner)
        .await
        .unwrap();
    assert_eq!(runs, 0, "a refused trigger starts nothing");
}

#[tokio::test]
async fn no_tenant_header_400() {
    let (e, _fake) = fakes::sources_env_with("refresh-notenant", set_key).await;
    let id = create(&e, website("Help centre", true)).await;
    let (s, b) = trigger(&e, &id, Some(KEY), None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{b}");
    assert_eq!(b["error"]["code"], "invalid_active_tenant", "{b}");
}

#[tokio::test]
async fn right_key_starts_one_run_as_the_publish_actor() {
    let (e, fake) = fakes::sources_env_with("refresh-ok", set_key).await;
    let id = create(&e, website("Help centre", true)).await;
    let (s, run) = trigger(&e, &id, Some(KEY), Some(common::BOOT_TENANT)).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{run}");
    assert_eq!(run["status"], "running");

    let started_by: String =
        sqlx::query_scalar("SELECT started_by FROM source_runs WHERE source_id = $1")
            .bind(uuid::Uuid::parse_str(&id).unwrap())
            .fetch_one(&e.owner)
            .await
            .unwrap();
    assert_eq!(started_by, "service:carebus-api-source-refresh");

    // exactly one request to strata_ingest, and the audit names the publish trigger
    assert_eq!(
        fake.lock().unwrap().job_requests.len(),
        1,
        "one ingest job per trigger"
    );
    let details: String = sqlx::query_scalar(
        "SELECT details::text FROM audit_events WHERE action_type = 'resync' \
          ORDER BY timestamp DESC LIMIT 1",
    )
    .fetch_one(&e.owner)
    .await
    .unwrap();
    assert!(details.contains("publish"), "{details}");
}

#[tokio::test]
async fn unknown_source_404() {
    let (e, _fake) = fakes::sources_env_with("refresh-unknown", set_key).await;
    let (s, b) = trigger(
        &e,
        &uuid::Uuid::new_v4().to_string(),
        Some(KEY),
        Some(common::BOOT_TENANT),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{b}");
}

#[tokio::test]
async fn disabled_source_409_source_disabled() {
    let (e, _fake) = fakes::sources_env_with("refresh-disabled", set_key).await;
    let id = create(&e, website("Help centre", false)).await;
    let (s, b) = trigger(&e, &id, Some(KEY), Some(common::BOOT_TENANT)).await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["error"]["code"], "source_disabled", "{b}");
}

#[tokio::test]
async fn run_read_requires_the_key_and_the_tenant() {
    let (e, _fake) = fakes::sources_env_with("run-read-auth", set_key).await;
    let id = create(&e, website("Help centre", true)).await;
    let (s, b) = read_run(&e, &id, Some(WRONG), Some(common::BOOT_TENANT)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{b}");
    // the key alone is not enough: a source id names no tenant
    let (s, b) = read_run(&e, &id, Some(KEY), None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{b}");
    assert_eq!(b["error"]["code"], "invalid_active_tenant", "{b}");
    let (s, b) = read_run(
        &e,
        &uuid::Uuid::new_v4().to_string(),
        Some(KEY),
        Some(common::BOOT_TENANT),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{b}");
}

#[tokio::test]
async fn run_read_follows_the_run_to_its_outcome() {
    let (e, fake) = fakes::sources_env_with("run-read-follow", set_key).await;
    let id = create(&e, website("Help centre", true)).await;
    let (s, run) = trigger(&e, &id, Some(KEY), Some(common::BOOT_TENANT)).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{run}");

    // Nothing has finished in strata_ingest yet: the run is still running.
    let (s, r) = read_run(&e, &id, Some(KEY), Some(common::BOOT_TENANT)).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["id"], run["id"]);
    assert_eq!(r["status"], "running");

    // The ingest jobs complete: the read settles the row and reports the outcome, with the documents it produced.
    for j in run["ingest_job_ids"].as_array().unwrap() {
        fakes::complete(&fake, j.as_str().unwrap(), &[fakes::doc_id(1)]);
    }
    let (s, r) = read_run(&e, &id, Some(KEY), Some(common::BOOT_TENANT)).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "completed", "{r}");
    assert_eq!(r["document_ids"], json!([fakes::doc_id(1)]), "{r}");
}
