//! `/api/services`: the tenant-owned service endpoints (tenant-services contract v1).
//!
//! `GET /api/services`, `GET/PUT/DELETE /api/services/{service}`, `POST /api/services/{service}/test`.
//! Every route is tenant-scoped and requires `TenantAdmin` (contract: care-bus read/write/test role).
//! Tokens are write-only: no response, probe or audit row carries one; reads expose `token_present`.

use axum::extract::State;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde_json::Value;

use crate::error::{ApiJson, ApiPath, ApiResult};
use crate::services::{self, ServiceListOut, ServiceProbeOut, ServiceView};
use crate::state::AppState;
use crate::tenancy::TenantAdmin;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/services", get(list))
        .route("/api/services/{service}", get(one).put(save).delete(remove))
        .route("/api/services/{service}/test", post(test))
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
