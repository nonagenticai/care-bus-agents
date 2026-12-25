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
use axum::http::HeaderValue;
use axum::http::header::{ALLOW, CONTENT_LENGTH, CONTENT_TYPE};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::Value;

use crate::error::{ApiError, ApiJson, ApiPath, ApiResult, RequestId, problem_value};
use crate::services::{self, ServiceListOut, ServiceProbeOut, ServiceView};
use crate::state::AppState;
use crate::tenancy::TenantAdmin;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/services", get(list))
        .route("/api/services/{service}", get(one).put(save).delete(remove))
        .route("/api/services/{service}/test", post(test))
        // Registered before the layer so axum's 405 fallback runs inside `problem_errors`
        // (the top-level method_not_allowed_fallback would otherwise replace the layered one).
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::from_fn(problem_errors))
}

/// The HTTP-required `Allow` header for a services path's 405.
fn allow_for_path(path: &str) -> &'static str {
    let rest = path.strip_prefix("/api/services").unwrap_or(path);
    let parts: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    match parts.len() {
        0 => "GET",
        1 => "GET, PUT, DELETE",
        2 if parts[1] == "test" => "POST",
        _ => "",
    }
}

/// 405 for a known services route: the RFC-required `Allow` naming the path's methods, in the app
/// envelope so `problem_errors` rewrites it into a problem detail with `Allow` preserved.
async fn method_not_allowed(req: Request) -> Response {
    let allow = allow_for_path(req.uri().path());
    let mut resp = ApiError::MethodNotAllowed.into_response();
    if !allow.is_empty()
        && let Ok(value) = HeaderValue::from_str(allow)
    {
        resp.headers_mut().insert(ALLOW, value);
    }
    resp
}

/// Rewrite the `{error:{code,message,fields}}` envelope produced by `ApiError` into the contract's
/// RFC 9457 problem body for every error response of the services routes (handler errors,
/// extractor rejections and the 405 fallback alike). Original response headers (e.g. `Allow`) are
/// preserved; `instance` is the request path and `request_id` the request's id. Non-error
/// responses pass through untouched.
async fn problem_errors(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let request_id = req.extensions().get::<RequestId>().map(|r| r.0.clone());
    let resp = next.run(req).await;
    let status = resp.status();
    if !status.is_client_error() && !status.is_server_error() {
        return resp;
    }
    let (mut parts, body) = resp.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 1024 * 1024).await else {
        return Response::from_parts(parts, Body::empty());
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    let Some(envelope) = value.get("error").filter(|e| e.is_object()) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    let code = envelope
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("error");
    let title = status.canonical_reason().unwrap_or("Error");
    let detail = envelope
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or(title);
    let problem = problem_value(
        status,
        code,
        detail,
        &path,
        request_id.as_deref(),
        envelope.get("fields").cloned(),
    );
    let out = serde_json::to_vec(&problem).unwrap_or_default();
    parts.headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/problem+json"),
    );
    if let Ok(value) = HeaderValue::from_str(&out.len().to_string()) {
        parts.headers.insert(CONTENT_LENGTH, value);
    }
    Response::from_parts(parts, Body::from(out))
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
