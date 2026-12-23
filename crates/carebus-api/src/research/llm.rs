//! The research model: a contract chat call with `tools` (function calling), behind the [`Llm`] trait so tests drive
//! the runner with a scripted fake. The provider-specific request/response formats (`openai_chat`,
//! `inference_router`, `anthropic_messages`, `google_generate_content`) all go through
//! [`crate::chat_format`], the same adapter the qualifier and decision model use.
//!
//! Which endpoint a run uses: the tenant's `llm_medium` service row for `research`, and `llm_large` for a forced
//! final turn (`research_write`). Each resolves through `tenant_service_endpoint`, token opened from the sealed
//! keyring, destination checked and pinned by the service destination guard. A missing row is the typed
//! `unconfigured` error; there is no platform fallback and no environment default.
use std::future::Future;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

pub use crate::chat_format::{ChatReply, Usage};

pub const USE_RESEARCH: &str = "research";
pub const USE_RESEARCH_WRITE: &str = "research_write";

/// Where one model call goes. `base_url` is the stored registration's `destination_url`; the format
/// adapter appends the contract format path (with `{model}` substituted) to it.
#[derive(Clone)]
pub struct LlmEndpoint {
    pub base_url: String,
    pub api_format: String,
    pub model: String,
    pub token: Option<String>,
    pub client: reqwest::Client,
    /// The service row's `secret_id` (stable per registration; used in the metering provider label).
    /// BYO: every research model call resolves a tenant `llm_medium`/`llm_large` row, so there is
    /// always a tenant provider id and no platform fallback.
    pub provider: Uuid,
}

pub struct ChatRequest {
    pub messages: Vec<Value>,
    pub tools: Vec<Value>,
    /// `"required"` or `{"type":"function","function":{"name":…}}`; `None` = the server's default (`auto`).
    pub tool_choice: Option<Value>,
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

impl From<crate::chat_format::ChatError> for LlmError {
    fn from(e: crate::chat_format::ChatError) -> Self {
        let message = e.to_string();
        if e.is_transient() {
            LlmError::Transient {
                message,
                retry_after: e.retry_after(),
            }
        } else {
            LlmError::Permanent(message)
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

/// The contract-format adapter behind the research [`Llm`] trait (the name predates the multi-format adapter;
/// all four contract chat formats are supported through `crate::chat_format`).
pub struct OpenAiLlm;

impl Llm for OpenAiLlm {
    async fn chat(&self, ep: &LlmEndpoint, req: &ChatRequest) -> Result<ChatReply, LlmError> {
        let endpoint = crate::chat_format::ChatEndpoint {
            api_format: &ep.api_format,
            destination_url: &ep.base_url,
            model: &ep.model,
            token: ep.token.as_deref(),
        };
        let request = crate::chat_format::ChatRequest {
            messages: req.messages.clone(),
            tools: req.tools.clone(),
            tool_choice: req.tool_choice.clone(),
            max_tokens: None,
            temperature: None,
        };
        crate::chat_format::send(&ep.client, &endpoint, &request)
            .await
            .map_err(LlmError::from)
    }
}

/// The contract-format request for `req`: the format's path and auth header, and no care-bus identity
/// headers (contract v1 BYO). Kept for callers/tests that build a request directly.
pub fn chat_request(ep: &LlmEndpoint, req: &ChatRequest) -> reqwest::RequestBuilder {
    let endpoint = crate::chat_format::ChatEndpoint {
        api_format: &ep.api_format,
        destination_url: &ep.base_url,
        model: &ep.model,
        token: ep.token.as_deref(),
    };
    let request = crate::chat_format::ChatRequest {
        messages: req.messages.clone(),
        tools: req.tools.clone(),
        tool_choice: req.tool_choice.clone(),
        max_tokens: None,
        temperature: None,
    };
    crate::chat_format::build_request(&ep.client, &endpoint, &request).unwrap_or_else(|_| {
        ep.client
            .post(format!("{}/", ep.base_url.trim_end_matches('/')))
            .json(&json!({}))
    })
}

/// Parse an OpenAI-compatible chat-completions body through the shared adapter.
pub fn parse_reply(text: &str) -> Result<ChatReply, LlmError> {
    crate::chat_format::parse_reply("openai_chat", text.as_bytes()).map_err(LlmError::from)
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
    if !crate::chat_format::is_chat_format(&api_format) {
        anyhow::bail!("unconfigured: {service} api_format {api_format} is not a chat format");
    }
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
        base_url: destination_url,
        api_format,
        model,
        token: registration.token,
        client,
        provider: registration.secret_id,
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
            crate::chat_format::retry_after_hint(&headers),
            Some(std::time::Duration::from_secs(30))
        );

        let when = chrono::Utc::now() + chrono::Duration::seconds(45);
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::RETRY_AFTER,
            when.to_rfc2822().parse().expect("value"),
        );
        let wait = crate::chat_format::retry_after_hint(&headers).expect("a date parses");
        assert!(
            (40..=45).contains(&wait.as_secs()),
            "got {}",
            wait.as_secs()
        );

        assert_eq!(
            crate::chat_format::retry_after_hint(&reqwest::header::HeaderMap::new()),
            None
        );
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

    fn ep(base_url: &str, provider: Uuid) -> LlmEndpoint {
        LlmEndpoint {
            base_url: base_url.into(),
            api_format: "openai_chat".into(),
            model: "m".into(),
            token: None,
            client: reqwest::Client::new(),
            provider,
        }
    }

    #[test]
    fn chat_requests_carry_only_the_bearer() {
        let mut e = ep("https://api.example.com", Uuid::new_v4());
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
