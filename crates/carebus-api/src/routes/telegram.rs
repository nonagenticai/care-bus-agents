//! `POST /api/telegram/webhook`: Telegram delivers the bot's updates here. Public (no JWT): the only credential is the
//! `X-Telegram-Bot-Api-Secret-Token` header, compared in constant time with `TELEGRAM_WEBHOOK_SECRET` (chat-bridge's
//! check, `src/index.ts`). The `update_id` is recorded in Postgres BEFORE the 200 is written, so a Telegram retry or
//! a restart can never run one update's turn twice; only then does the turn run in a spawned task, so a slow model
//! never makes Telegram redeliver. A dedupe store that cannot record the update answers 500 (Telegram retries) rather
//! than acknowledging a turn that would be lost. With Telegram off the route is a 404, like any unknown route.
use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
};
use serde_json::{Value, json};

use crate::{
    error::{ApiError, ApiResult},
    secrets::MAX_JSON_BODY_BYTES,
    state::AppState,
    telegram::{self, Update},
};

pub const SECRET_HEADER: &str = "x-telegram-bot-api-secret-token";

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/telegram/webhook", post(webhook))
}

async fn webhook(
    State(s): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let Some(cfg) = s.cfg.telegram.as_ref() else {
        return Err(ApiError::NotFound("route".into()));
    };
    let presented = headers.get(SECRET_HEADER).map(|v| v.as_bytes());
    if !cfg.secret_matches(presented) {
        return Err(ApiError::Unauthorized);
    }
    let tenant = cfg.scope.tenant;
    if body.len() > MAX_JSON_BODY_BYTES {
        return Err(ApiError::PayloadTooLarge("The request body is too large."));
    }
    // A body we cannot read is acknowledged too: a retry would carry the same body.
    match serde_json::from_slice::<Update>(&body) {
        Ok(update) => {
            let update_id = update.update_id;
            // Persist-before-ack: a duplicate is acknowledged and never dispatched again; a store error is not
            // acknowledged so Telegram retries instead of the turn being lost.
            match telegram::claim_update(&s, tenant, update_id).await {
                Ok(true) => {
                    tokio::spawn(telegram::handle_update(s, update));
                }
                Ok(false) => {
                    tracing::info!(
                        update_id,
                        "duplicate telegram update; acknowledged and skipped"
                    );
                }
                Err(e) => {
                    tracing::error!(
                        update_id,
                        error = %format!("{e:#}"),
                        "telegram update dedupe failed; not acknowledged"
                    );
                    return Err(ApiError::Internal(anyhow::anyhow!(
                        "telegram update dedupe failed"
                    )));
                }
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "unreadable telegram update; acknowledged and dropped")
        }
    }
    Ok((StatusCode::OK, Json(json!({"ok": true}))))
}
