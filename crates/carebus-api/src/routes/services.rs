//! `/api/services`: the tenant-owned service endpoints (tenant-services contract v1).
//!
//! `GET /api/services`, `GET/PUT/DELETE /api/services/{service}`, `POST /api/services/{service}/test`.
//! Every route is tenant-scoped and requires `TenantAdmin` (contract: care-bus read/write/test role).
//! Tokens are write-only: no response, probe or audit row carries one; reads expose `token_present`.
//! Errors on these routes are RFC 9457 problem details (`application/problem+json`): `{type: code,
//! title, status, detail, errors: fields}`; every other route keeps the app-wide `{error:{...}}`
//! envelope.

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{CONTENT_TYPE, HeaderValue};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::error::{ApiJson, ApiPath, ApiResult};
use crate::services::{self, ServiceListOut, ServiceProbeOut, ServiceView};
use crate::state::AppState;
use crate::tenancy::TenantAdmin;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/services", get(list))
        .route("/api/services/{service}", get(one).put(save).delete(remove))
        .route("/api/services/{service}/test", post(test))
        .layer(middleware::from_fn(problem_errors))
}

/// Rewrite the `{error:{code,message,fields}}` envelope produced by `ApiError` into the contract's
/// RFC 9457 problem body for every response of the five services routes (handler errors and
/// extractor rejections alike). Non-error responses pass through untouched.
async fn problem_errors(req: Request, next: Next) -> Response {
    let resp = next.run(req).await;
    let status = resp.status();
    if !status.is_client_error() && !status.is_server_error() {
        return resp;
    }
    let (parts, body) = resp.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 1024 * 1024).await else {
        return Response::from_parts(parts, Body::empty());
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    let Some(envelope) = value.get("error").filter(|e| e.is_object()) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    let title = status.canonical_reason().unwrap_or("Error");
    let code = envelope
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("error");
    let detail = envelope
        .get("message")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| title.to_string());
    let mut problem = json!({
        "type": code,
        "title": title,
        "status": status.as_u16(),
        "detail": detail,
    });
    if let Some(fields) = envelope.get("fields") {
        problem["errors"] = fields.clone();
    }
    let mut out = (status, Json(problem)).into_response();
    out.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/problem+json"),
    );
    out
}

async fn list(
    TenantAdmin(ctx): TenantAdmin,
    State(s): State<AppState>,
) -> ApiResult<Json<ServiceListOut>> {
    let mut tx = ctx.begin(&s.db).await?;
    let services = services::list_in(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(ServiceListOut { services }))
}

async fn one(
    TenantAdmin(ctx): TenantAdmin,
    State(s): State<AppState>,
    ApiPath(service): ApiPath<String>,
) -> ApiResult<Json<ServiceView>> {
    let mut tx = ctx.begin(&s.db).await?;
    let view = services::view_of_in(&mut tx, &service).await?;
    tx.commit().await?;
    Ok(Json(view))
}

async fn save(
    TenantAdmin(ctx): TenantAdmin,
    State(s): State<AppState>,
    ApiPath(service): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> ApiResult<Json<ServiceView>> {
    let view = services::set(&s, &ctx, &service, body).await?;
    Ok(Json(view))
}

async fn remove(
    TenantAdmin(ctx): TenantAdmin,
    State(s): State<AppState>,
    ApiPath(service): ApiPath<String>,
) -> ApiResult<Json<ServiceView>> {
    let view = services::delete(&s, &ctx, &service).await?;
    Ok(Json(view))
}

async fn test(
    TenantAdmin(ctx): TenantAdmin,
    State(s): State<AppState>,
    ApiPath(service): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> ApiResult<Json<ServiceProbeOut>> {
    let out = services::test(&s, &ctx, &service, body).await?;
    Ok(Json(out))
}
