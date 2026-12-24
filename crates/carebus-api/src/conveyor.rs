//! conveyor: uploaded images are stored there as documents at upload time, and the researcher's
//! `drawing_vectorise` tool asks conveyor to vectorise one into an SVG.
//!
//! `POST {CONVEYOR_URL}/api/actions/documents.create/invocations` `{input: {title, content_type,
//! content_base64}}` → 201 `{output: {id}}`. The decoded payload is capped at 10 MiB: a larger upload skips
//! the dual-write (there is no route in care-bus or strata that returns the bytes again, so this is the only
//! moment they are in hand). `POST .../media.generate_svg/invocations` `{input: {document}}` →
//! `{output: {svg, document}}`; it renders one document at a time (~85 s), so its timeout is generous.
//!
//! Both calls act for the run's tenant with that tenant's care-bus licence bearer (the same licence its MCP
//! calls carry; conveyor accepts a licence bearer). [`ConveyorCfg`] is built from `CONVEYOR_URL`; unset means
//! the capability refuses visibly and the upload is unaffected.
use std::time::Duration;

use base64::Engine;
use serde_json::{Value, json};
use uuid::Uuid;

/// The largest decoded document conveyor `documents.create` accepts (10 MiB).
pub const MAX_DOCUMENT_BYTES: usize = 10 * 1024 * 1024;
/// `documents.create` of one 10 MiB image; generous for a slow upload.
const CREATE_TIMEOUT: Duration = Duration::from_secs(120);
/// `media.generate_svg` renders one document at a time (~85 s; a hard render measured
/// 482 s on the 900 s host ceiling). Conveyor's action budget is 1200 s, so this
/// caller waits 1260 s (action + 60 s margin) and receives conveyor's typed timeout
/// instead of cutting the call at the old 330 s.
pub const SVG_TIMEOUT: Duration = Duration::from_secs(1260);

/// conveyor's name as an upstream in log lines and error text.
pub const NAME: &str = "conveyor";

/// `CONVEYOR_URL`, no trailing slash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConveyorCfg {
    pub url: String,
}

impl ConveyorCfg {
    /// `None` when unset (the capability then refuses visibly). A malformed URL is an error naming the
    /// variable, never its value.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> anyhow::Result<Option<Self>> {
        let Some(raw) = get("CONVEYOR_URL")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
        else {
            return Ok(None);
        };
        let ok = reqwest::Url::parse(&raw)
            .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some());
        anyhow::ensure!(ok, "CONVEYOR_URL must be an http(s) URL");
        Ok(Some(Self {
            url: raw.trim_end_matches('/').to_string(),
        }))
    }
}

/// Whether an upload part is stored as a conveyor document: an `image/*` part within the 10 MiB cap.
pub fn is_image_document(content_type: &str, len: usize) -> bool {
    content_type
        .trim()
        .to_ascii_lowercase()
        .starts_with("image/")
        && len <= MAX_DOCUMENT_BYTES
}

/// One action invocation. `Ok` is the parsed 2xx body; anything else is an error message fit for a tool
/// result (the upload path logs it and continues).
async fn invoke(
    http: &reqwest::Client,
    cfg: &ConveyorCfg,
    bearer: &str,
    action: &str,
    input: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let url = format!("{}/api/actions/{action}/invocations", cfg.url);
    let resp = http
        .post(&url)
        .bearer_auth(bearer)
        .timeout(timeout)
        .json(&json!({"input": input}))
        .send()
        .await
        .map_err(|e| format!("{NAME} is unreachable: {e}"))?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(body);
    }
    let detail = axum::http::StatusCode::from_u16(status.as_u16())
        .ok()
        .map(|s| crate::upstream::message(NAME, s, &body))
        .unwrap_or_else(|| format!("{NAME} rejected the request (HTTP {}).", status.as_u16()));
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(format!("{NAME} does not know that id (HTTP 404): {detail}"));
    }
    Err(detail)
}

/// Store `bytes` in conveyor as a document titled `title`; the new document's id.
pub async fn create_document(
    http: &reqwest::Client,
    cfg: &ConveyorCfg,
    bearer: &str,
    title: &str,
    content_type: &str,
    bytes: &[u8],
) -> Result<Uuid, String> {
    let content_base64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    let body = invoke(
        http,
        cfg,
        bearer,
        "documents.create",
        json!({"title": title, "content_type": content_type, "content_base64": content_base64}),
        CREATE_TIMEOUT,
    )
    .await?;
    body["output"]["id"]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| format!("{NAME} answered documents.create without a document id"))
}

/// The SVG conveyor renders for `document`.
pub async fn generate_svg(
    http: &reqwest::Client,
    cfg: &ConveyorCfg,
    bearer: &str,
    document: Uuid,
) -> Result<String, String> {
    let body = invoke(
        http,
        cfg,
        bearer,
        "media.generate_svg",
        json!({"document": document}),
        SVG_TIMEOUT,
    )
    .await?;
    body["output"]["svg"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("{NAME} answered media.generate_svg without an svg"))
}

/// Store every image upload in conveyor as a document; the ids created, in upload order.
///
/// A part that is not an image or is over the cap is skipped with a log line. Any failure (unreachable,
/// refused, malformed) is logged and skipped too: the upload itself never fails because conveyor did.
pub async fn dual_write<'a, I>(
    http: &reqwest::Client,
    cfg: &ConveyorCfg,
    bearer: &str,
    images: I,
) -> Vec<Uuid>
where
    I: IntoIterator<Item = (&'a str, &'a str, &'a [u8])>,
{
    let mut ids = vec![];
    for (title, content_type, bytes) in images {
        if !content_type
            .trim()
            .to_ascii_lowercase()
            .starts_with("image/")
        {
            continue;
        }
        if bytes.len() > MAX_DOCUMENT_BYTES {
            tracing::info!(
                file = title,
                bytes = bytes.len(),
                "upload: file is over conveyor's 10 MiB document cap; not stored in conveyor"
            );
            continue;
        }
        match create_document(http, cfg, bearer, title, content_type, bytes).await {
            Ok(id) => ids.push(id),
            Err(e) => tracing::warn!(
                file = title,
                error = %e,
                "upload: conveyor document not stored; the upload continues"
            ),
        }
    }
    ids
}
