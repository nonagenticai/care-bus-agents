use axum::Router;
use sqlx::PgConnection;

use crate::{
    error::{ApiError, ApiResult},
    state::AppState,
};

pub mod agents;
pub mod analytics;
pub mod cases;
pub mod connectors;
pub mod conversations;
pub mod demo;
pub mod events;
pub mod gates;
pub mod handover;
pub mod health;
pub mod ingest;
pub mod job_settings;
pub mod knowledge;
pub mod knowledge_eval;
pub mod knowledge_stores;
pub mod legal_matters;
pub mod mcp_credentials;
pub mod mcp_tasks;
pub mod ontology;
pub mod overview;
pub mod procedures;
pub mod refinements;
pub mod releases;
pub mod research;
pub mod services;
pub mod settings;
pub mod signups;
pub mod sources;
pub mod streams;
pub mod telegram;
pub mod tenancy;
pub mod tenant_settings;
pub mod tools;
pub mod usage;
pub mod webchat;

/// Job-scoped routes live under `/api/jobs/{job}`; the files below declare their paths RELATIVE to that prefix
/// (`/connectors/{id}`), and their guards (`JobMember`, `JobAdmin`, `ProcedureReader`) read the `{job}` segment.
/// Tenant-level routes keep absolute paths and are merged.
pub fn all() -> Router<AppState> {
    Router::new()
        .nest("/api/jobs/{job}", job_routes())
        .merge(job_settings::internal_routes())
        .merge(gates::internal_routes())
        .merge(handover::internal_routes())
        .merge(knowledge::internal_routes())
        .merge(mcp_credentials::internal_routes())
        .merge(sources::internal_routes())
        .merge(health::routes())
        .merge(crate::audit::routes())
        .merge(ingest::routes())
        .merge(knowledge::routes())
        .merge(knowledge_eval::routes())
        .merge(services::routes())
        .merge(tenant_settings::routes())
        .merge(tenancy::routes())
        .merge(telegram::routes())
        .merge(signups::routes())
        .merge(webchat::public_routes())
}

fn job_routes() -> Router<AppState> {
    Router::new()
        .merge(agents::routes())
        .merge(analytics::routes())
        .merge(cases::routes())
        .merge(connectors::routes())
        .merge(conversations::routes())
        .merge(demo::routes())
        .merge(events::routes())
        .merge(gates::routes())
        .merge(knowledge_stores::routes())
        .merge(legal_matters::routes())
        .merge(mcp_tasks::routes())
        .merge(ontology::routes())
        .merge(overview::routes())
        .merge(procedures::routes())
        .merge(refinements::routes())
        .merge(settings::routes())
        .merge(releases::routes())
        .merge(research::routes())
        .merge(sources::routes())
        .merge(streams::routes())
        .merge(tools::routes())
        .merge(usage::routes())
        .merge(webchat::job_routes())
}

/// Loads the effective-layer row selected by `sql` with `key` bound as `$1`, or returns 404
/// naming the row as `{label} {key}`.
pub(super) async fn load_effective<T>(
    conn: &mut PgConnection,
    sql: String,
    key: &str,
    label: &str,
) -> ApiResult<T>
where
    T: Send + Unpin + for<'r> sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres>,
{
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(key)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| ApiError::NotFound(format!("{label} {key}")))
}

/// Like [`load_effective`], then commits `tx` and returns the loaded row.
pub(super) async fn load_effective_committed<T>(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    sql: String,
    key: &str,
    label: &str,
) -> ApiResult<T>
where
    T: Send + Unpin + for<'r> sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres>,
{
    let row = load_effective(&mut tx, sql, key, label).await?;
    tx.commit().await?;
    Ok(row)
}
