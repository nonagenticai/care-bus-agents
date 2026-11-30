//! `GET/PUT /api/tenant/settings` — the tenant-wide answer language (migration 0041). A job's own `language`
//! setting still wins; this is the fallback a job that sets none inherits. Members read it; only a
//! tenant_admin writes it. No row (or a row with `language` NULL) reads as `null`: no default, English.

use axum::{Json, Router, extract::State, routing::get};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    audit,
    error::{ApiError, ApiJson, ApiResult},
    state::AppState,
    tenancy::{Member, TenantAdmin},
};

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/tenant/settings", get(read).put(write))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    /// A supported language code, or null to clear the default. There is no partial update, so an absent
    /// key means the same as null.
    #[serde(default)]
    language: Option<String>,
}

/// The tenant's default language; `null` when the tenant has none.
async fn read(Member(ctx): Member, State(s): State<AppState>) -> ApiResult<Json<Value>> {
    let mut tx = ctx.begin(&s.db).await?;
    let language: Option<String> = sqlx::query_scalar(
        "SELECT language FROM tenant_settings WHERE tenant_id = app_current_tenant()",
    )
    .fetch_optional(&mut *tx)
    .await?
    .flatten();
    Ok(Json(json!({"language": language})))
}

/// Closed, like the job setting: trim, lowercase, then one of the eight codes; null clears. `" PL "` is
/// stored as `pl`, anything else is a 400 that names the accepted codes and changes nothing.
async fn write(
    TenantAdmin(ctx): TenantAdmin,
    State(s): State<AppState>,
    ApiJson(input): ApiJson<Input>,
) -> ApiResult<Json<Value>> {
    let language = match input.language {
        None => None,
        Some(raw) => {
            let code = raw.trim().to_lowercase();
            if !carebus::language::is_supported(&code) {
                return Err(ApiError::BadRequest(
                    "invalid_setting",
                    format!(
                        "language must be one of {}.",
                        carebus::language::codes().join(", ")
                    ),
                ));
            }
            Some(code)
        }
    };
    let mut tx = ctx.begin(&s.db).await?;
    let stored: Option<String> = sqlx::query_scalar(
        "INSERT INTO tenant_settings (language, updated_at, updated_by)
         VALUES ($1, now(), $2)
         ON CONFLICT (tenant_id) DO UPDATE
            SET language = EXCLUDED.language,
                updated_at = now(),
                updated_by = EXCLUDED.updated_by
         RETURNING language",
    )
    .bind(language.as_deref())
    .bind(&ctx.caller.actor)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut tx,
        &ctx.caller.actor,
        ctx.caller.actor_type(),
        "update",
        "tenant_settings",
        &ctx.tenant.to_string(),
        true,
        json!({"language": stored.clone()}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"language": stored})))
}
