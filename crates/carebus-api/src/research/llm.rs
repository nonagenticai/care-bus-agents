//! The research model: an OpenAI-compatible `POST {base_url}/chat/completions` with `tools` (function calling),
//! behind the [`Llm`] trait so tests drive the runner with a scripted fake.
//!
//! Which endpoint a run uses: the tenant's `llm_medium` service row for `research`, and `llm_large` for a forced
//! final turn (`research_write`). Each resolves through `tenant_service_endpoint`, token opened from the sealed
//! keyring, destination checked and pinned by the service destination guard. A missing row is the typed
//! `unconfigured` error; there is no platform fallback and no environment default.
use std::future::Future;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

pub const USE_RESEARCH: &str = "research";
pub const USE_RESEARCH_WRITE: &str = "research_write";

/// Where one model call goes. `base_url` is the OpenAI-compatible base the client appends
/// `/chat/completions` to; it already includes the contract format path's parent prefix.
#[derive(Clone)]
pub struct LlmEndpoint {
    pub base_url: String,
    pub model: String,
    pub token: Option<String>,
    pub client: reqwest::Client,
    /// The service row's `secret_id` (stable per registration; used in the metering provider label).
    pub provider: Option<Uuid>,
}

pub struct ChatRequest {
    pub messages: Vec<Value>,
    pub tools: Vec<Value>,
    /// `"required"` or `{"type":"function","function":{"name":…}}`; `None` = the server's default (`auto`).
    pub tool_choice: Option<Value>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
}

pub struct ChatReply {
    /// The assistant message as returned (`content`, `tool_calls`); the runner normalises it.
    pub message: Value,
    pub finish_reason: Option<String>,
    pub usage: Usage,
}

#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    /// Worth retrying: network, timeout, 429, 5xx. `retry_after` is the server's own pacing hint
    /// (the inference-router now puts one on every 503), so the caller can wait the shed out
    /// instead of guessing with a doubling backoff.
    #[error("{message}")]
    Transient {
        message: String,
        retry_after: Option<std::time::Duration>,
    },
    #[error("{0}")]
    Permanent(String),
}

impl LlmError {
    /// A transient failure with no server hint.
    pub fn transient(message: impl Into<String>) -> Self {
        Self::Transient {
            message: message.into(),
            retry_after: None,
        }
    }

    /// The server's pacing hint, when it gave one.
    pub fn retry_after(&self) -> Option<std::time::Duration> {
        match self {
            Self::Transient { retry_after, .. } => *retry_after,
            Self::Permanent(_) => None,
        }
    }
}

pub trait Llm: Send + Sync + 'static {
    fn chat(
        &self,
        ep: &LlmEndpoint,
        req: &ChatRequest,
    ) -> impl Future<Output = Result<ChatReply, LlmError>> + Send;
}

/// The plain OpenAI chat-completions dialect.
pub struct OpenAiLlm;

impl Llm for OpenAiLlm {
    async fn chat(&self, ep: &LlmEndpoint, req: &ChatRequest) -> Result<ChatReply, LlmError> {
        let resp = chat_request(ep, req).send().await.map_err(|e| {
            LlmError::transient(if e.is_timeout() {
                "the model did not answer in time"
            } else {
                "the model endpoint is unreachable"
            })
        })?;
        let status = resp.status();
        let retry_after = retry_after_hint(resp.headers());
        let text = resp
            .text()
            .await
            .map_err(|_| LlmError::transient("the model reply could not be read"))?;
        if !status.is_success() {
            let excerpt: String = text.chars().take(300).collect();
            let msg = format!(
                "the model endpoint answered HTTP {}: {excerpt}",
                status.as_u16()
            );
            return Err(
                if status.is_server_error() || status.as_u16() == 429 || status.as_u16() == 408 {
                    LlmError::Transient {
                        message: msg,
                        retry_after,
                    }
                } else {
                    LlmError::Permanent(msg)
                },
            );
        }
        parse_reply(&text)
    }
}

/// The server's `Retry-After` — delay-seconds or an HTTP-date — as a wait duration.
fn retry_after_hint(headers: &reqwest::header::HeaderMap) -> Option<std::time::Duration> {
    let value = headers
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(std::time::Duration::from_secs(seconds));
    }
    let when = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    let wait = when.with_timezone(&chrono::Utc) - chrono::Utc::now();
    Some(std::time::Duration::from_secs(
        wait.num_seconds().max(0) as u64
    ))
}

/// `POST {base_url}/chat/completions` for `req`: bearer `ep.token` only. A tenant's model gets
/// none of care-bus' identity headers (contract v1 BYO).
pub fn chat_request(ep: &LlmEndpoint, req: &ChatRequest) -> reqwest::RequestBuilder {
    let url = format!("{}/chat/completions", ep.base_url.trim_end_matches('/'));
    let mut body = json!({"model": ep.model, "messages": req.messages});
    if !req.tools.is_empty() {
        body["tools"] = Value::Array(req.tools.clone());
    }
    if let Some(tc) = &req.tool_choice {
        body["tool_choice"] = tc.clone();
    }
    let mut r = ep.client.post(&url).json(&body);
    if let Some(t) = ep.token.as_deref().filter(|t| !t.is_empty()) {
        r = r.bearer_auth(t);
    }
    r
}

/// `choices[0].message`, its `finish_reason` and `usage` from a chat-completions body.
pub fn parse_reply(text: &str) -> Result<ChatReply, LlmError> {
    let v: Value = serde_json::from_str(text)
        .map_err(|_| LlmError::transient("the model reply is not JSON"))?;
    let choice = &v["choices"][0];
    let message = choice["message"].clone();
    if !message.is_object() {
        return Err(LlmError::transient("the model reply has no message"));
    }
    let u = &v["usage"];
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    let mut usage = Usage {
        prompt_tokens: n("prompt_tokens"),
        completion_tokens: n("completion_tokens"),
        total_tokens: n("total_tokens"),
    };
    if usage.total_tokens == 0 {
        usage.total_tokens = usage.prompt_tokens + usage.completion_tokens;
    }
    Ok(ChatReply {
        message,
        finish_reason: choice["finish_reason"].as_str().map(String::from),
        usage,
    })
}

/// The endpoint for `use_name` in `tenant`: `research` -> `llm_medium`, `research_write` ->
/// `llm_large`. A missing row is the typed `unconfigured` error; there is no fallback.
pub async fn resolve_endpoint(
    db: &PgPool,
    tenant: Uuid,
    use_name: &str,
    secrets: crate::provider_secret::Secrets<'_>,
    allow_loopback: bool,
    timeout: Duration,
) -> Result<LlmEndpoint> {
    let service = match use_name {
        USE_RESEARCH => "llm_medium",
        USE_RESEARCH_WRITE => "llm_large",
        other => anyhow::bail!("unknown research model use {other}"),
    };
    let registration =
        crate::services::load_registration_with(db, tenant, service, secrets).await?;
    let Some(registration) = registration else {
        anyhow::bail!("unconfigured: {service} is not configured for this tenant");
    };
    let Some(destination_url) = registration.destination_url.clone() else {
        anyhow::bail!("unconfigured: {service} has no destination_url");
    };
    let Some(model) = registration.model.clone() else {
        anyhow::bail!("unconfigured: {service} has no model");
    };
    let api_format = registration
        .api_format
        .clone()
        .or_else(|| crate::services::spec(service).and_then(crate::services::default_format));
    let Some(api_format) = api_format else {
        anyhow::bail!("unconfigured: {service} has no api_format");
    };
    let base_url = crate::services::chat_base_for_format(&destination_url, &api_format)
        .map_err(|m| anyhow::anyhow!(m))?;
    let (_, builder) = crate::netguard::service_check_and_pin(&destination_url, allow_loopback)
        .await
        .map_err(|r| {
            anyhow::anyhow!(
                "the {service} destination_url is not callable: {}",
                r.detail()
            )
        })?;
    let client = builder
        .timeout(timeout)
        .build()
        .context("building the model client")?;
    Ok(LlmEndpoint {
        base_url,
        model,
        token: registration.token,
        client,
        provider: Some(registration.secret_id),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retry_after_header_becomes_a_wait() {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::RETRY_AFTER, "30".parse().expect("value"));
        assert_eq!(
            retry_after_hint(&headers),
            Some(std::time::Duration::from_secs(30))
        );

        let when = chrono::Utc::now() + chrono::Duration::seconds(45);
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::RETRY_AFTER,
            when.to_rfc2822().parse().expect("value"),
        );
        let wait = retry_after_hint(&headers).expect("a date parses");
        assert!(
            (40..=45).contains(&wait.as_secs()),
            "got {}",
            wait.as_secs()
        );

        assert_eq!(retry_after_hint(&reqwest::header::HeaderMap::new()), None);
    }

    #[test]
    fn only_a_transient_error_carries_a_hint() {
        let e = LlmError::Transient {
            message: "shed".into(),
            retry_after: Some(std::time::Duration::from_secs(5)),
        };
        assert_eq!(e.retry_after(), Some(std::time::Duration::from_secs(5)));
        assert_eq!(LlmError::transient("x").retry_after(), None);
        assert_eq!(LlmError::Permanent("x".into()).retry_after(), None);
    }

    fn ep(base_url: &str, provider: Option<Uuid>) -> LlmEndpoint {
        LlmEndpoint {
            base_url: base_url.into(),
            model: "m".into(),
            token: None,
            client: reqwest::Client::new(),
            provider,
        }
    }

    #[test]
    fn chat_requests_carry_only_the_bearer() {
        let mut e = ep("https://api.example.com/v1", Some(Uuid::new_v4()));
        e.token = Some("tok".into());
        let req = ChatRequest {
            messages: vec![json!({"role": "user", "content": "q"})],
            tools: vec![],
            tool_choice: None,
        };
        let built = chat_request(&e, &req).build().unwrap();
        assert_eq!(
            built.url().as_str(),
            "https://api.example.com/v1/chat/completions"
        );
        assert_eq!(
            built
                .headers()
                .get("authorization")
                .and_then(|v| v.to_str().ok()),
            Some("Bearer tok")
        );
        for k in [
            "x-app-id",
            "x-project-id",
            "x-actor-id",
            "x-effective-tenant-id",
        ] {
            assert!(built.headers().get(k).is_none(), "{k} never sent");
        }
    }

    #[test]
    fn the_research_service_keys_are_the_two_llm_tiers() {
        assert_eq!(USE_RESEARCH, "research");
        assert_eq!(USE_RESEARCH_WRITE, "research_write");
    }

    #[test]
    fn reply_parsing() {
        let r = parse_reply(
            r#"{"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"id":"c1","type":"function","function":{"name":"x","arguments":"{}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":10,"completion_tokens":5}}"#,
        )
        .unwrap();
        assert_eq!(r.usage.total_tokens, 15);
        assert_eq!(r.finish_reason.as_deref(), Some("tool_calls"));
        assert!(parse_reply("{}").is_err());
        assert!(parse_reply("nope").is_err());
    }
}
