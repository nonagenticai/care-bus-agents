//! `GET/PUT /api/tenant/settings` (migration 0041) and the job settings view's inheritance of it: a job with
//! no `language` of its own takes the tenant default, while a job's base or override language still wins.
//! Members read; only a tenant_admin writes; the value is closed to the eight answer languages and a null
//! clears it. Mirrors tests/it/job_settings.rs and the `common` helpers.

use axum::http::StatusCode;
use serde_json::{Value, json};

fn tenant_get(token: &str) -> axum::http::Request<axum::body::Body> {
    crate::common::get("/api/tenant/settings", Some(token))
}

fn tenant_put(token: &str, body: Value) -> axum::http::Request<axum::body::Body> {
    crate::common::json("PUT", "/api/tenant/settings", Some(token), body)
}

/// The internal faq.ask reply for the bootstrap tenant/job, exactly as the interaction worker reads it.
fn internal_req(job: &str) -> axum::http::Request<axum::body::Body> {
    crate::common::json(
        "POST",
        "/api/internal/job-settings",
        Some("svc-test-token"),
        json!({"tenant_id": crate::common::BOOT_TENANT, "job": job}),
    )
}

/// Writes the tenant row as a migration or an earlier PUT would have, through the owner pool (RLS bypassed).
async fn set_default(e: &crate::common::TestEnv, language: Option<&str>) {
    sqlx::query(
        "INSERT INTO tenant_settings (tenant_id, language, updated_by)
         VALUES ($1::uuid, $2, 'test')
         ON CONFLICT (tenant_id) DO UPDATE
            SET language = EXCLUDED.language, updated_at = now(), updated_by = EXCLUDED.updated_by",
    )
    .bind(crate::common::BOOT_TENANT)
    .bind(language)
    .execute(crate::common::pool(e))
    .await
    .expect("tenant settings fixture");
}

/// The stored value for `tenant`; a missing row reads the same as a NULL value (no default).
async fn stored(e: &crate::common::TestEnv, tenant: &str) -> Option<String> {
    sqlx::query_scalar("SELECT language FROM tenant_settings WHERE tenant_id = $1::uuid")
        .bind(tenant)
        .fetch_optional(crate::common::pool(e))
        .await
        .unwrap()
        .flatten()
}

async fn job_view(e: &crate::common::TestEnv, token: &str) -> (StatusCode, Value) {
    crate::common::send(
        &e.app,
        crate::common::get(&crate::common::j("/settings"), Some(token)),
    )
    .await
}

#[tokio::test]
async fn a_job_without_a_language_inherits_the_tenants_default() {
    let e = crate::common::env("tenant-lang-inherit").await;
    set_default(&e, Some("pl")).await;

    // the internal job-settings reply the interaction worker reads: the tenant default is the effective one
    let (s, body) = crate::common::send(&e.app, internal_req(crate::common::BOOT_JOB)).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(body["settings"]["language"], "pl");

    // the job settings view: effective carries the inherited value, tenant reports where it came from
    let (s, g) = job_view(&e, &crate::common::user()).await;
    assert_eq!(s, StatusCode::OK, "{g}");
    assert_eq!(g["effective"]["language"], "pl");
    assert_eq!(g["tenant"]["language"], "pl");
    assert!(g["base"].get("language").is_none(), "{g}");
    assert!(g["override"].get("language").is_none(), "{g}");
}

#[tokio::test]
async fn a_jobs_own_language_beats_the_tenant_default() {
    let e = crate::common::env("tenant-lang-override").await;
    set_default(&e, Some("pl")).await;
    let (s, b) = crate::common::send(
        &e.app,
        crate::common::json(
            "PUT",
            &crate::common::j("/settings"),
            Some(&crate::common::admin()),
            json!({"language": "en"}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");

    let (s, body) = crate::common::send(&e.app, internal_req(crate::common::BOOT_JOB)).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(body["settings"]["language"], "en");
    let (s, g) = job_view(&e, &crate::common::user()).await;
    assert_eq!(s, StatusCode::OK, "{g}");
    assert_eq!(g["effective"]["language"], "en");
    assert_eq!(
        g["tenant"]["language"], "pl",
        "the tenant default is still reported beside the job's own choice"
    );
}

#[tokio::test]
async fn no_tenant_row_is_a_no_op() {
    let e = crate::common::env("tenant-lang-none").await;
    let (s, body) = crate::common::send(&e.app, tenant_get(&crate::common::user())).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(body, json!({"language": null}));

    let (s, g) = job_view(&e, &crate::common::user()).await;
    assert_eq!(s, StatusCode::OK, "{g}");
    assert!(g["effective"].get("language").is_none(), "{g}");
    assert!(g["tenant"]["language"].is_null(), "{g}");
    let (s, body) = crate::common::send(&e.app, internal_req(crate::common::BOOT_JOB)).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert!(body["settings"]["language"].is_null(), "{body}");
}

#[tokio::test]
async fn only_a_tenant_admin_sets_the_tenant_language() {
    let e = crate::common::env("tenant-lang-admin").await;

    // a member reads; a tenant_user cannot write
    let (s, b) = crate::common::send(&e.app, tenant_get(&crate::common::user())).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b, json!({"language": null}));
    let (s, b) = crate::common::send(
        &e.app,
        tenant_put(&crate::common::user(), json!({"language": "pl"})),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{b}");

    // a tenant_admin writes; the code is trimmed and lowercased, and the member reads it back
    let (s, b) = crate::common::send(
        &e.app,
        tenant_put(&crate::common::admin(), json!({"language": " PL "})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b, json!({"language": "pl"}));
    let (s, b) = crate::common::send(&e.app, tenant_get(&crate::common::user())).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b, json!({"language": "pl"}));

    // "xx" is refused with the accepted codes named, and the stored value is untouched
    let (s, b) = crate::common::send(
        &e.app,
        tenant_put(&crate::common::admin(), json!({"language": "xx"})),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{b}");
    assert_eq!(b["error"]["code"], "invalid_setting");
    let message = b["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("pl") && message.contains("ar"),
        "names the codes: {b}"
    );
    let (s, b) = crate::common::send(&e.app, tenant_get(&crate::common::admin())).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(
        b,
        json!({"language": "pl"}),
        "the refused write changed nothing"
    );

    // null clears the default: the row stays (audited) with a NULL value, and jobs stop inheriting one
    let (s, b) = crate::common::send(
        &e.app,
        tenant_put(&crate::common::admin(), json!({"language": null})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b, json!({"language": null}));
    let (s, b) = crate::common::send(&e.app, tenant_get(&crate::common::user())).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b, json!({"language": null}));
    assert_eq!(stored(&e, crate::common::BOOT_TENANT).await, None);
    let (s, g) = job_view(&e, &crate::common::user()).await;
    assert_eq!(s, StatusCode::OK, "{g}");
    assert!(g["effective"].get("language").is_none(), "{g}");
    assert!(g["tenant"]["language"].is_null(), "{g}");

    // every accepted write is audited under the tenant-level resource; the refused one is not
    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT details FROM audit_events WHERE resource_type = 'tenant_settings' ORDER BY id",
    )
    .fetch_all(crate::common::pool(&e))
    .await
    .unwrap();
    assert_eq!(
        audits,
        [json!({"language": "pl"}), json!({"language": null})]
    );
}

#[tokio::test]
async fn tenant_settings_are_isolated_per_tenant() {
    let e = crate::common::env("tenant-lang-isolation").await;
    let owner = crate::common::pool(&e);
    let other = crate::common::insert_tenant(owner, crate::common::OTHER_TENANT).await;
    sqlx::query(
        "INSERT INTO tenant_settings (tenant_id, language, updated_by) VALUES ($1, 'de', 'test')",
    )
    .bind(other)
    .execute(owner)
    .await
    .expect("the other tenant's default");
    crate::common::insert_job(owner, other, "acme_care").await;

    // the bootstrap tenant has no default; the other tenant has its own, read by a super_admin acting there
    let (s, b) = crate::common::send(&e.app, tenant_get(&crate::common::admin())).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b, json!({"language": null}));
    let (s, b) = crate::common::send(
        &e.app,
        crate::common::with_tenant(
            tenant_get(&crate::common::super_admin()),
            crate::common::OTHER_TENANT,
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b, json!({"language": "de"}));

    // the job settings view joins only the job's own tenant: the other tenant's job inherits "de", ours nothing
    let (s, g) = crate::common::send(
        &e.app,
        crate::common::with_tenant(
            crate::common::get(
                "/api/jobs/acme_care/settings",
                Some(&crate::common::super_admin()),
            ),
            crate::common::OTHER_TENANT,
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{g}");
    assert_eq!(g["effective"]["language"], "de");
    assert_eq!(g["tenant"]["language"], "de");
    let (s, g) = job_view(&e, &crate::common::admin()).await;
    assert_eq!(s, StatusCode::OK, "{g}");
    assert!(g["effective"].get("language").is_none(), "{g}");
    assert!(g["tenant"]["language"].is_null(), "{g}");

    // writing ours leaves theirs alone
    let (s, _) = crate::common::send(
        &e.app,
        tenant_put(&crate::common::admin(), json!({"language": "pl"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        stored(&e, crate::common::BOOT_TENANT).await.as_deref(),
        Some("pl")
    );
    assert_eq!(
        stored(&e, crate::common::OTHER_TENANT).await.as_deref(),
        Some("de")
    );
}
