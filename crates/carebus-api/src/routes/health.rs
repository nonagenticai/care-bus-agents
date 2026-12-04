use axum::{Json, Router, extract::State, routing::get};
use serde_json::{Value, json};

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/health", get(health))
}

async fn health(State(s): State<AppState>) -> Json<Value> {
    let redis_ok = redis::cmd("PING")
        .query_async::<String>(&mut s.bus.conn())
        .await
        .is_ok();
    let db_ok = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&s.db)
        .await
        .is_ok();
    // Anonymous endpoint: report the verdict only. The individual
    // redis/db states are internal topology (pentest hardening wave 3,
    // 2026-12-04). HTTP 200 is preserved on both paths: a dependency probe
    // must not evict the pod.
    Json(json!({"status": if redis_ok && db_ok { "ok" } else { "degraded" }}))
}
