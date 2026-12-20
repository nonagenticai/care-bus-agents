//! Provider-specific chat adapters for the tenant-services contract v1 chat formats
//! (`openai_chat`, `inference_router`, `anthropic_messages`, `google_generate_content`).
//!
//! One request normalisation and one reply normalisation serve the research runner, the chat qualifier and the
//! decision model: every provider's reply becomes the OpenAI-style `{role, content, tool_calls}` message plus
//! `finish_reason` and normalised token counts, and `max_tokens` / `temperature` / `tools` / `tool_choice` are
//! translated into each provider's dialect. HTTP/auth failures keep the typed [`ChatError`] classification, so
//! callers map timeouts, retry hints and unreadable bodies without re-parsing.
use std::collections::HashMap;
use std::time::Duration;

use anyhow::Result;
use carebus::interaction::{
    Draft, Extraction, LLM_RETRIES, LlmUsage, PREAMBLE, PromptBudget, QUALIFIER_MAX_TOKENS,
    Qualifier, StartData, extraction_prompt, record_llm_usage,
};
use carebus::spaces::SpaceCatalog;
use serde_json::{Value, json};

use crate::services::format_request_url;

/// The Anthropic Messages API version header sent with `anthropic_messages`.
pub const ANTHROPIC_VERSION: &str = "2023-06-01";
/// Anthropic requires `max_tokens`; used only when a caller leaves it unset (the research runner does).
pub const DEFAULT_MAX_TOKENS: u64 = 4096;
const MAX_REPLY_BYTES: usize = 1 << 20;

/// Whether `api_format` is one of the contract's chat formats.
pub fn is_chat_format(api_format: &str) -> bool {
    matches!(
        api_format,
        "openai_chat" | "inference_router" | "anthropic_messages" | "google_generate_content"
    )
}

/// One chat call's endpoint: the stored service row's `destination_url` plus the contract format and model.
#[derive(Clone, Copy)]
pub struct ChatEndpoint<'a> {
    pub api_format: &'a str,
    pub destination_url: &'a str,
    pub model: &'a str,
    pub token: Option<&'a str>,
}

/// A provider-neutral chat request. Messages are OpenAI-style (`system`, `user`, `assistant` with `tool_calls`,
/// `tool` with `tool_call_id`); tools are OpenAI function-tool entries; `tool_choice` is `auto`/`required`/`none`
/// or `{type:"function", function:{name}}`.
#[derive(Clone, Debug)]
pub struct ChatRequest {
    pub messages: Vec<Value>,
    pub tools: Vec<Value>,
    pub tool_choice: Option<Value>,
    pub max_tokens: Option<u64>,
    pub temperature: Option<f64>,
}

impl ChatRequest {
    pub fn new(messages: Vec<Value>, tools: Vec<Value>, tool_choice: Option<Value>) -> Self {
        Self {
            messages,
            tools,
            tool_choice,
            max_tokens: None,
            temperature: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, PartialEq, Eq)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
}

pub struct ChatReply {
    /// The assistant message as the OpenAI dialect returns it (`role`, `content`, `tool_calls`).
    pub message: Value,
    pub finish_reason: Option<String>,
    pub usage: Usage,
}

/// Why one chat call failed. `Http` carries the upstream status and retry hint; `Timeout`/`Unreachable` are the
/// transport failures; the parse variants mean the upstream answered a body this format cannot read.
#[derive(Debug, thiserror::Error)]
pub enum ChatError {
    #[error("the model did not answer in time")]
    Timeout,
    #[error("the model endpoint is unreachable")]
    Unreachable,
    #[error("the model endpoint answered HTTP {status}: {excerpt}")]
    Http {
        status: u16,
        excerpt: String,
        retry_after: Option<Duration>,
    },
    #[error("the model reply is not JSON")]
    NotJson,
    #[error("the model reply has no message")]
    NoMessage,
    #[error("the model reply is unreadable")]
    BadBody,
    #[error("api_format {0} is not a supported chat format")]
    UnsupportedFormat(String),
}

impl ChatError {
    /// Whether the failure is worth retrying (transport, 408, 429 or 5xx).
    pub fn is_transient(&self) -> bool {
        match self {
            Self::Timeout | Self::Unreachable => true,
            Self::Http { status, .. } => {
                *status == 408 || *status == 429 || (500..600).contains(status)
            }
            _ => false,
        }
    }

    /// The server's pacing hint, when it gave one.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::Http { retry_after, .. } => *retry_after,
            _ => None,
        }
    }
}

/// `format + path` per the contract's base URL rule (the same URL the probe and gates use).
fn request_url(ep: &ChatEndpoint<'_>) -> Result<String, ChatError> {
    format_request_url(ep.destination_url, ep.api_format, Some(ep.model))
        .ok_or_else(|| ChatError::UnsupportedFormat(ep.api_format.to_string()))
}

/// Build the provider-specific request, including the format's auth header and path.
pub fn build_request(
    http: &reqwest::Client,
    ep: &ChatEndpoint<'_>,
    req: &ChatRequest,
) -> Result<reqwest::RequestBuilder, ChatError> {
    let url = request_url(ep)?;
    let body = match ep.api_format {
        "openai_chat" | "inference_router" => openai_body(ep, req),
        "anthropic_messages" => anthropic_body(ep, req),
        "google_generate_content" => google_body(ep, req),
        other => return Err(ChatError::UnsupportedFormat(other.to_string())),
    };
    let mut rb = http.post(&url).json(&body);
    if ep.api_format == "anthropic_messages" {
        rb = rb.header("anthropic-version", ANTHROPIC_VERSION);
    }
    if let Some(token) = ep.token.filter(|t| !t.is_empty()) {
        rb = match ep.api_format {
            "anthropic_messages" => rb.header("x-api-key", token),
            "google_generate_content" => rb.header("x-goog-api-key", token),
            _ => rb.bearer_auth(token),
        };
    }
    Ok(rb)
}

/// Send one chat call through the format's adapter.
pub async fn send(
    http: &reqwest::Client,
    ep: &ChatEndpoint<'_>,
    req: &ChatRequest,
) -> Result<ChatReply, ChatError> {
    let rb = build_request(http, ep, req)?;
    finish(rb, ep.api_format).await
}

/// [`send`] with a per-request timeout (the decision model's budget).
pub async fn send_with_timeout(
    http: &reqwest::Client,
    ep: &ChatEndpoint<'_>,
    req: &ChatRequest,
    timeout: Duration,
) -> Result<ChatReply, ChatError> {
    let rb = build_request(http, ep, req)?.timeout(timeout);
    finish(rb, ep.api_format).await
}

async fn finish(rb: reqwest::RequestBuilder, api_format: &str) -> Result<ChatReply, ChatError> {
    let resp = rb.send().await.map_err(|e| {
        if e.is_timeout() {
            ChatError::Timeout
        } else {
            ChatError::Unreachable
        }
    })?;
    let status = resp.status();
    let retry_after = retry_after_hint(resp.headers());
    let bytes = resp.bytes().await.map_err(|e| {
        if e.is_timeout() {
            ChatError::Timeout
        } else {
            ChatError::Unreachable
        }
    })?;
    if bytes.len() > MAX_REPLY_BYTES {
        return Err(ChatError::BadBody);
    }
    if !status.is_success() {
        let text = String::from_utf8_lossy(&bytes);
        let excerpt: String = text.chars().take(300).collect();
        return Err(ChatError::Http {
            status: status.as_u16(),
            excerpt,
            retry_after,
        });
    }
    parse_reply(api_format, &bytes)
}

/// Parse `Retry-After` — delay-seconds or an HTTP-date — as a wait duration.
pub fn retry_after_hint(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let value = headers
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }
    let when = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    let wait = when.with_timezone(&chrono::Utc) - chrono::Utc::now();
    Some(Duration::from_secs(wait.num_seconds().max(0) as u64))
}

/// Parse a successful reply body for `api_format` into the normalised OpenAI-style message and usage.
pub fn parse_reply(api_format: &str, body: &[u8]) -> Result<ChatReply, ChatError> {
    let v: Value = serde_json::from_slice(body).map_err(|_| ChatError::NotJson)?;
    match api_format {
        "openai_chat" | "inference_router" => parse_openai(&v),
        "anthropic_messages" => parse_anthropic(&v),
        "google_generate_content" => parse_google(&v),
        other => Err(ChatError::UnsupportedFormat(other.to_string())),
    }
}

fn openai_body(ep: &ChatEndpoint<'_>, req: &ChatRequest) -> Value {
    let mut body = json!({"model": ep.model, "messages": req.messages});
    if !req.tools.is_empty() {
        body["tools"] = Value::Array(req.tools.clone());
    }
    if let Some(tc) = &req.tool_choice {
        body["tool_choice"] = tc.clone();
    }
    if let Some(m) = req.max_tokens {
        body["max_tokens"] = json!(m);
    }
    if let Some(t) = req.temperature {
        body["temperature"] = json!(t);
    }
    body
}

fn parse_openai(v: &Value) -> Result<ChatReply, ChatError> {
    let choice = &v["choices"][0];
    let message = choice["message"].clone();
    if !message.is_object() {
        return Err(ChatError::NoMessage);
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

fn parse_anthropic(v: &Value) -> Result<ChatReply, ChatError> {
    let blocks = v["content"].as_array().ok_or(ChatError::NoMessage)?;
    if blocks.is_empty() {
        return Err(ChatError::NoMessage);
    }
    let mut texts: Vec<String> = Vec::new();
    let mut calls: Vec<Value> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        match b["type"].as_str() {
            Some("text") => {
                if let Some(t) = b["text"].as_str().filter(|t| !t.is_empty()) {
                    texts.push(t.to_string());
                }
            }
            Some("tool_use") => {
                let id = b["id"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| format!("call_{i}"));
                let name = b["name"].as_str().unwrap_or("").to_string();
                let input = if b["input"].is_object() {
                    b["input"].clone()
                } else {
                    json!({})
                };
                let args = serde_json::to_string(&input).unwrap_or_else(|_| "{}".into());
                calls.push(json!({
                    "id": id,
                    "type": "function",
                    "function": {"name": name, "arguments": args},
                }));
            }
            _ => {}
        }
    }
    if texts.is_empty() && calls.is_empty() {
        return Err(ChatError::NoMessage);
    }
    let has_calls = !calls.is_empty();
    let content = if texts.is_empty() {
        Value::String(String::new())
    } else {
        Value::String(texts.join(""))
    };
    let mut message = json!({"role": "assistant", "content": content});
    if has_calls {
        message["tool_calls"] = Value::Array(calls);
    }
    let finish = match v["stop_reason"].as_str() {
        Some("end_turn" | "stop_sequence") => Some("stop".to_string()),
        Some("tool_use") => Some("tool_calls".to_string()),
        Some("max_tokens") => Some("length".to_string()),
        Some(other) => Some(other.to_string()),
        None => None,
    };
    let u = &v["usage"];
    let prompt = u["input_tokens"].as_u64().unwrap_or(0);
    let completion = u["output_tokens"].as_u64().unwrap_or(0);
    let total = u["total_tokens"]
        .as_u64()
        .filter(|n| *n > 0)
        .unwrap_or(prompt + completion);
    Ok(ChatReply {
        message,
        finish_reason: finish,
        usage: Usage {
            prompt_tokens: prompt,
            completion_tokens: completion,
            total_tokens: total,
        },
    })
}

fn parse_google(v: &Value) -> Result<ChatReply, ChatError> {
    let candidate = &v["candidates"][0];
    let parts = candidate["content"]["parts"]
        .as_array()
        .ok_or(ChatError::NoMessage)?;
    if parts.is_empty() {
        return Err(ChatError::NoMessage);
    }
    let mut text = String::new();
    let mut calls: Vec<Value> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        if let Some(t) = p["text"].as_str() {
            text.push_str(t);
        }
        if p.get("functionCall").is_some() {
            let fc = &p["functionCall"];
            let name = fc["name"].as_str().unwrap_or("").to_string();
            let args = if fc["args"].is_object() {
                fc["args"].clone()
            } else {
                json!({})
            };
            let args_json = serde_json::to_string(&args).unwrap_or_else(|_| "{}".into());
            let id = fc["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| format!("call_{i}"));
            calls.push(json!({
                "id": id,
                "type": "function",
                "function": {"name": name, "arguments": args_json},
            }));
        }
    }
    if text.is_empty() && calls.is_empty() {
        return Err(ChatError::NoMessage);
    }
    let has_calls = !calls.is_empty();
    let mut message = json!({"role": "assistant", "content": text});
    if has_calls {
        message["tool_calls"] = Value::Array(calls);
    }
    let finish = match candidate["finishReason"].as_str() {
        Some("STOP") => Some(if has_calls { "tool_calls" } else { "stop" }.to_string()),
        Some("MAX_TOKENS") => Some("length".to_string()),
        Some("SAFETY" | "RECITATION" | "PROHIBITED_CONTENT" | "SPII") => {
            Some("content_filter".to_string())
        }
        Some(other) => Some(other.to_ascii_lowercase()),
        None => None,
    };
    let u = &v["usageMetadata"];
    let prompt = u["promptTokenCount"].as_u64().unwrap_or(0);
    let completion = u["candidatesTokenCount"].as_u64().unwrap_or(0);
    let total = u["totalTokenCount"]
        .as_u64()
        .filter(|n| *n > 0)
        .unwrap_or(prompt + completion);
    Ok(ChatReply {
        message,
        finish_reason: finish,
        usage: Usage {
            prompt_tokens: prompt,
            completion_tokens: completion,
            total_tokens: total,
        },
    })
}

/// The text of an OpenAI-style message's `content` (a string or text parts).
pub fn message_text(message: &Value) -> Option<String> {
    match &message["content"] {
        Value::String(s) => Some(s.clone()),
        Value::Array(parts) => {
            let mut out = String::new();
            for part in parts {
                if let Some(s) = part.as_str() {
                    out.push_str(s);
                } else if let Some(s) = part["text"].as_str() {
                    out.push_str(s);
                }
            }
            Some(out)
        }
        _ => None,
    }
}

fn arguments_object(raw: &Value) -> Value {
    match raw {
        Value::String(s) => serde_json::from_str::<Value>(s)
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({})),
        Value::Object(_) => raw.clone(),
        _ => json!({}),
    }
}

fn push_blocks(messages: &mut Vec<Value>, role: &str, blocks: Vec<Value>) {
    if blocks.is_empty() {
        return;
    }
    if let Some(last) = messages.last_mut()
        && last["role"].as_str() == Some(role)
        && let Some(arr) = last["content"].as_array_mut()
    {
        arr.extend(blocks);
        return;
    }
    messages.push(json!({"role": role, "content": Value::Array(blocks)}));
}

fn anthropic_body(ep: &ChatEndpoint<'_>, req: &ChatRequest) -> Value {
    let mut system: Vec<String> = Vec::new();
    for m in &req.messages {
        if m["role"].as_str() == Some("system")
            && let Some(t) = message_text(m)
            && !t.trim().is_empty()
        {
            system.push(t);
        }
    }
    let mut messages: Vec<Value> = Vec::new();
    for m in &req.messages {
        match m["role"].as_str().unwrap_or("user") {
            "system" => {}
            "assistant" => {
                let mut blocks: Vec<Value> = Vec::new();
                if let Some(t) = message_text(m)
                    && !t.is_empty()
                {
                    blocks.push(json!({"type": "text", "text": t}));
                }
                if let Some(calls) = m["tool_calls"].as_array() {
                    for (i, c) in calls.iter().enumerate() {
                        let id = c["id"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .unwrap_or_else(|| format!("call_{i}"));
                        let name = c["function"]["name"].as_str().unwrap_or("");
                        let input = arguments_object(&c["function"]["arguments"]);
                        blocks.push(json!({
                            "type": "tool_use",
                            "id": id,
                            "name": name,
                            "input": input,
                        }));
                    }
                }
                push_blocks(&mut messages, "assistant", blocks);
            }
            "tool" => {
                let id = m["tool_call_id"].as_str().unwrap_or("");
                let content = message_text(m).unwrap_or_default();
                push_blocks(
                    &mut messages,
                    "user",
                    vec![json!({
                        "type": "tool_result",
                        "tool_use_id": id,
                        "content": content,
                    })],
                );
            }
            _ => {
                let mut blocks: Vec<Value> = Vec::new();
                if let Some(t) = message_text(m)
                    && !t.is_empty()
                {
                    blocks.push(json!({"type": "text", "text": t}));
                }
                push_blocks(&mut messages, "user", blocks);
            }
        }
    }
    let mut body = json!({
        "model": ep.model,
        "max_tokens": req.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS),
        "messages": messages,
    });
    if !system.is_empty() {
        body["system"] = json!(system.join("\n\n"));
    }
    if !req.tools.is_empty() {
        let tools: Vec<Value> = req
            .tools
            .iter()
            .filter_map(|t| {
                let f = &t["function"];
                let name = f["name"].as_str()?;
                let parameters = if f["parameters"].is_object() {
                    f["parameters"].clone()
                } else {
                    json!({"type": "object", "properties": {}})
                };
                Some(json!({
                    "name": name,
                    "description": f["description"].as_str().unwrap_or(""),
                    "input_schema": parameters,
                }))
            })
            .collect();
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools);
            if let Some(tc) = &req.tool_choice {
                body["tool_choice"] = anthropic_tool_choice(tc);
            }
        }
    }
    if let Some(t) = req.temperature {
        body["temperature"] = json!(t);
    }
    body
}

fn anthropic_tool_choice(tc: &Value) -> Value {
    match tc {
        Value::String(s) if s == "auto" => json!({"type": "auto"}),
        Value::String(s) if s == "required" => json!({"type": "any"}),
        Value::String(s) if s == "none" => json!({"type": "none"}),
        Value::Object(_) => match tc["function"]["name"]
            .as_str()
            .or_else(|| tc["name"].as_str())
        {
            Some(n) => json!({"type": "tool", "name": n}),
            None => json!({"type": "auto"}),
        },
        _ => json!({"type": "auto"}),
    }
}

fn push_google(contents: &mut Vec<Value>, role: &str, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    if let Some(last) = contents.last_mut()
        && last["role"].as_str() == Some(role)
        && let Some(arr) = last["parts"].as_array_mut()
    {
        arr.extend(parts);
        return;
    }
    contents.push(json!({"role": role, "parts": parts}));
}

fn google_body(_ep: &ChatEndpoint<'_>, req: &ChatRequest) -> Value {
    let mut system: Vec<String> = Vec::new();
    for m in &req.messages {
        if m["role"].as_str() == Some("system")
            && let Some(t) = message_text(m)
            && !t.trim().is_empty()
        {
            system.push(t);
        }
    }
    let mut contents: Vec<Value> = Vec::new();
    let mut names: HashMap<String, String> = HashMap::new();
    for m in &req.messages {
        match m["role"].as_str().unwrap_or("user") {
            "system" => {}
            "assistant" => {
                let mut parts: Vec<Value> = Vec::new();
                if let Some(t) = message_text(m)
                    && !t.is_empty()
                {
                    parts.push(json!({"text": t}));
                }
                if let Some(calls) = m["tool_calls"].as_array() {
                    for c in calls {
                        let id = c["id"].as_str().unwrap_or("");
                        let name = c["function"]["name"].as_str().unwrap_or("");
                        if !id.is_empty() {
                            names.insert(id.to_string(), name.to_string());
                        }
                        let args = arguments_object(&c["function"]["arguments"]);
                        parts.push(json!({
                            "functionCall": {"name": name, "args": args},
                        }));
                    }
                }
                push_google(&mut contents, "model", parts);
            }
            "tool" => {
                let id = m["tool_call_id"].as_str().unwrap_or("");
                let name = m["name"]
                    .as_str()
                    .map(String::from)
                    .or_else(|| names.get(id).cloned())
                    .unwrap_or_else(|| "tool".to_string());
                let content = message_text(m).unwrap_or_default();
                push_google(
                    &mut contents,
                    "user",
                    vec![json!({
                        "functionResponse": {"name": name, "response": {"content": content}},
                    })],
                );
            }
            _ => {
                let mut parts: Vec<Value> = Vec::new();
                if let Some(t) = message_text(m)
                    && !t.is_empty()
                {
                    parts.push(json!({"text": t}));
                }
                push_google(&mut contents, "user", parts);
            }
        }
    }
    let mut body = json!({"contents": contents});
    if !system.is_empty() {
        body["systemInstruction"] = json!({"parts": [{"text": system.join("\n\n")}]});
    }
    if !req.tools.is_empty() {
        let declarations: Vec<Value> = req
            .tools
            .iter()
            .filter_map(|t| {
                let f = &t["function"];
                let name = f["name"].as_str()?;
                let parameters = if f["parameters"].is_object() {
                    f["parameters"].clone()
                } else {
                    json!({"type": "object", "properties": {}})
                };
                Some(json!({
                    "name": name,
                    "description": f["description"].as_str().unwrap_or(""),
                    "parameters": parameters,
                }))
            })
            .collect();
        if !declarations.is_empty() {
            body["tools"] = json!([{"functionDeclarations": declarations}]);
            if let Some(tc) = &req.tool_choice
                && let Some(cfg) = google_tool_config(tc)
            {
                body["toolConfig"] = json!({"functionCallingConfig": cfg});
            }
        }
    }
    let mut generation = serde_json::Map::new();
    if let Some(t) = req.temperature {
        generation.insert("temperature".into(), json!(t));
    }
    if let Some(m) = req.max_tokens {
        generation.insert("maxOutputTokens".into(), json!(m));
    }
    if !generation.is_empty() {
        body["generationConfig"] = Value::Object(generation);
    }
    body
}

fn google_tool_config(tc: &Value) -> Option<Value> {
    match tc {
        Value::String(s) if s == "auto" => Some(json!({"mode": "AUTO"})),
        Value::String(s) if s == "required" => Some(json!({"mode": "ANY"})),
        Value::String(s) if s == "none" => Some(json!({"mode": "NONE"})),
        Value::Object(_) => match tc["function"]["name"]
            .as_str()
            .or_else(|| tc["name"].as_str())
        {
            Some(n) => Some(json!({"mode": "ANY", "allowedFunctionNames": [n]})),
            None => Some(json!({"mode": "AUTO"})),
        },
        _ => None,
    }
}

const EXTRACTION_PREAMBLE: &str = "You are an AI assistant whose purpose is to extract structured data from the provided text.\n\
     You will have access to a `submit` function that defines the structure of the data to extract from the provided text.\n\
     Use the `submit` function to submit the structured data.\n\
     Be sure to fill out every field and ALWAYS CALL THE `submit` function, even with default values!!!.";

/// The model-backed qualifier over any contract chat format. It sends the same `submit` tool schema and
/// extractor prompt as the rig qualifier, normalises the reply through [`parse_reply`], and records the
/// tenant provider's usage. A missing or unreadable `submit` call is retried (`LLM_RETRIES`); a chat turn
/// with no tenant row never reaches it (`chat_q::qualifier_for` returns typed `unconfigured`).
pub struct ProviderQualifier {
    pub http: reqwest::Client,
    pub api_format: String,
    pub destination_url: String,
    pub model: String,
    pub token: Option<String>,
    pub provider_label: String,
    pub budget: Option<PromptBudget>,
}

impl ProviderQualifier {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        http: reqwest::Client,
        api_format: String,
        destination_url: String,
        model: String,
        token: Option<String>,
        provider_label: String,
    ) -> Self {
        Self {
            http,
            api_format,
            destination_url,
            model,
            token,
            provider_label,
            budget: None,
        }
    }

    pub fn with_budget(mut self, budget: PromptBudget) -> Self {
        self.budget = Some(budget);
        self
    }
}

fn extraction_from_reply(message: &Value) -> std::result::Result<Extraction, String> {
    let calls = message["tool_calls"]
        .as_array()
        .ok_or_else(|| "the model did not call submit".to_string())?;
    let call = calls
        .iter()
        .find(|c| c["function"]["name"].as_str() == Some("submit"))
        .or_else(|| calls.first())
        .ok_or_else(|| "the model did not call submit".to_string())?;
    let raw = &call["function"]["arguments"];
    let args: Value = match raw {
        Value::String(s) if s.trim().is_empty() => json!({}),
        Value::String(s) => {
            serde_json::from_str(s).map_err(|e| format!("submit arguments are not JSON: {e}"))?
        }
        Value::Null => json!({}),
        other => other.clone(),
    };
    serde_json::from_value::<Extraction>(args).map_err(|e| e.to_string())
}

impl Qualifier for ProviderQualifier {
    async fn extract(
        &self,
        text: &str,
        draft: Option<&Draft>,
        start: &StartData,
        spaces: &SpaceCatalog,
    ) -> Result<Extraction> {
        self.extract_with(text, draft, start, spaces, None).await
    }

    async fn extract_with(
        &self,
        text: &str,
        draft: Option<&Draft>,
        start: &StartData,
        spaces: &SpaceCatalog,
        job_preamble: Option<&str>,
    ) -> Result<Extraction> {
        let prompt = extraction_prompt(
            text,
            draft,
            start,
            spaces,
            job_preamble,
            self.budget.as_ref(),
        );
        let system = format!(
            "{EXTRACTION_PREAMBLE}\n=============== ADDITIONAL INSTRUCTIONS ===============\n{PREAMBLE}"
        );
        let schema = carebus::interaction::extraction_schema();
        let req = ChatRequest {
            messages: vec![
                json!({"role": "system", "content": system}),
                json!({"role": "user", "content": prompt}),
            ],
            tools: vec![json!({
                "type": "function",
                "function": {
                    "name": "submit",
                    "description": "Submit the structured data you extracted from the provided text.",
                    "parameters": schema,
                },
            })],
            tool_choice: Some(json!("required")),
            max_tokens: Some(QUALIFIER_MAX_TOKENS),
            temperature: None,
        };
        let ep = ChatEndpoint {
            api_format: &self.api_format,
            destination_url: &self.destination_url,
            model: &self.model,
            token: self.token.as_deref(),
        };
        let started = std::time::Instant::now();
        let mut last_err: Option<String> = None;
        let mut input_tokens = 0u64;
        let mut output_tokens = 0u64;
        let mut calls = 0u64;
        for _ in 0..=LLM_RETRIES {
            match send(&self.http, &ep, &req).await {
                Ok(reply) => {
                    calls += 1;
                    input_tokens += reply.usage.prompt_tokens;
                    output_tokens += reply.usage.completion_tokens;
                    match extraction_from_reply(&reply.message) {
                        Ok(ex) => {
                            record_llm_usage(LlmUsage {
                                provider: self.provider_label.clone(),
                                model: self.model.clone(),
                                input_tokens,
                                output_tokens,
                                calls,
                                latency_ms: started.elapsed().as_millis() as u64,
                            });
                            return Ok(ex);
                        }
                        Err(e) => last_err = Some(format!("extraction failed: {e}")),
                    }
                }
                Err(e) => last_err = Some(format!("extraction failed: {e}")),
            }
        }
        anyhow::bail!(
            "{}",
            last_err.unwrap_or_else(|| "extraction failed".to_string())
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint<'a>(
        format: &'a str,
        base: &'a str,
        model: &'a str,
        token: &'a str,
    ) -> ChatEndpoint<'a> {
        ChatEndpoint {
            api_format: format,
            destination_url: base,
            model,
            token: Some(token),
        }
    }

    fn tools() -> Vec<Value> {
        vec![json!({
            "type": "function",
            "function": {
                "name": "lookup",
                "description": "Look something up",
                "parameters": {"type": "object", "properties": {"q": {"type": "string"}}},
            },
        })]
    }

    #[test]
    fn openai_and_inference_router_requests_use_the_contract_paths_and_bearer() {
        let client = reqwest::Client::new();
        for (format, path) in [
            ("openai_chat", "/v1/chat/completions"),
            ("inference_router", "/api/chat/completions"),
        ] {
            let ep = endpoint(format, "https://provider.example", "m1", "tok");
            let req = ChatRequest {
                messages: vec![json!({"role": "user", "content": "hi"})],
                tools: tools(),
                tool_choice: Some(json!("required")),
                max_tokens: Some(50),
                temperature: Some(0.0),
            };
            let built = build_request(&client, &ep, &req).unwrap().build().unwrap();
            assert_eq!(
                built.url().as_str(),
                format!("https://provider.example{path}"),
                "{format}"
            );
            assert_eq!(
                built
                    .headers()
                    .get("authorization")
                    .and_then(|v| v.to_str().ok()),
                Some("Bearer tok")
            );
            let body: Value =
                serde_json::from_slice(built.body().unwrap().as_bytes().unwrap()).unwrap();
            assert_eq!(body["model"], "m1");
            assert_eq!(body["messages"][0]["content"], "hi");
            assert_eq!(body["tools"][0]["function"]["name"], "lookup");
            assert_eq!(body["tool_choice"], "required");
            assert_eq!(body["max_tokens"], 50);
            assert_eq!(body["temperature"], 0.0);
        }
    }

    #[test]
    fn anthropic_request_translates_messages_tools_tool_choice_and_headers() {
        let client = reqwest::Client::new();
        let ep = endpoint(
            "anthropic_messages",
            "https://provider.example",
            "claude-x",
            "tok",
        );
        let req = ChatRequest {
            messages: vec![
                json!({"role": "system", "content": "be terse"}),
                json!({"role": "user", "content": "hi"}),
                json!({
                    "role": "assistant",
                    "content": "",
                    "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "function": {"name": "lookup", "arguments": "{\"q\":\"x\"}"}
                    }]
                }),
                json!({"role": "tool", "tool_call_id": "call_1", "content": "found"}),
            ],
            tools: tools(),
            tool_choice: Some(json!({"type": "function", "function": {"name": "lookup"}})),
            max_tokens: Some(300),
            temperature: Some(0.0),
        };
        let built = build_request(&client, &ep, &req).unwrap().build().unwrap();
        assert_eq!(built.url().as_str(), "https://provider.example/v1/messages");
        assert_eq!(
            built
                .headers()
                .get("x-api-key")
                .and_then(|v| v.to_str().ok()),
            Some("tok")
        );
        assert_eq!(
            built
                .headers()
                .get("anthropic-version")
                .and_then(|v| v.to_str().ok()),
            Some(ANTHROPIC_VERSION)
        );
        assert!(built.headers().get("authorization").is_none());
        let body: Value =
            serde_json::from_slice(built.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body["model"], "claude-x");
        assert_eq!(body["max_tokens"], 300);
        assert_eq!(body["system"], "be terse");
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["messages"][0]["content"][0]["text"], "hi");
        assert_eq!(body["messages"][1]["role"], "assistant");
        assert_eq!(body["messages"][1]["content"][0]["type"], "tool_use");
        assert_eq!(body["messages"][1]["content"][0]["input"]["q"], "x");
        assert_eq!(body["messages"][2]["role"], "user");
        assert_eq!(body["messages"][2]["content"][0]["type"], "tool_result");
        assert_eq!(body["messages"][2]["content"][0]["tool_use_id"], "call_1");
        assert_eq!(body["tools"][0]["name"], "lookup");
        assert!(body["tools"][0]["input_schema"].is_object());
        assert_eq!(
            body["tool_choice"],
            json!({"type": "tool", "name": "lookup"})
        );
    }

    #[test]
    fn google_request_translates_messages_tools_and_headers() {
        let client = reqwest::Client::new();
        let ep = endpoint(
            "google_generate_content",
            "https://provider.example",
            "gemini-x",
            "tok",
        );
        let req = ChatRequest {
            messages: vec![
                json!({"role": "system", "content": "be terse"}),
                json!({"role": "user", "content": "hi"}),
                json!({
                    "role": "assistant",
                    "content": "",
                    "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "function": {"name": "lookup", "arguments": "{\"q\":\"x\"}"}
                    }]
                }),
                json!({"role": "tool", "tool_call_id": "call_1", "content": "found"}),
            ],
            tools: tools(),
            tool_choice: Some(json!("required")),
            max_tokens: Some(300),
            temperature: None,
        };
        let built = build_request(&client, &ep, &req).unwrap().build().unwrap();
        assert_eq!(
            built.url().as_str(),
            "https://provider.example/v1beta/models/gemini-x:generateContent"
        );
        assert_eq!(
            built
                .headers()
                .get("x-goog-api-key")
                .and_then(|v| v.to_str().ok()),
            Some("tok")
        );
        assert!(built.headers().get("authorization").is_none());
        let body: Value =
            serde_json::from_slice(built.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], "be terse");
        assert_eq!(body["contents"][0]["role"], "user");
        assert_eq!(body["contents"][0]["parts"][0]["text"], "hi");
        assert_eq!(body["contents"][1]["role"], "model");
        assert_eq!(
            body["contents"][1]["parts"][0]["functionCall"]["name"],
            "lookup"
        );
        assert_eq!(
            body["contents"][2]["parts"][0]["functionResponse"]["name"],
            "lookup"
        );
        assert_eq!(
            body["tools"][0]["functionDeclarations"][0]["name"],
            "lookup"
        );
        assert_eq!(body["toolConfig"]["functionCallingConfig"]["mode"], "ANY");
        assert_eq!(body["generationConfig"]["maxOutputTokens"], 300);
    }

    #[test]
    fn replies_normalise_to_the_openai_message_shape_with_usage() {
        let anthropic = json!({
            "content": [
                {"type": "text", "text": "hello "},
                {"type": "tool_use", "id": "t1", "name": "lookup", "input": {"q": "x"}}
            ],
            "stop_reason": "tool_use",
            "usage": {"input_tokens": 10, "output_tokens": 4}
        });
        let r = parse_reply("anthropic_messages", anthropic.to_string().as_bytes()).unwrap();
        assert_eq!(r.usage.total_tokens, 14);
        assert_eq!(r.finish_reason.as_deref(), Some("tool_calls"));
        assert_eq!(r.message["content"], "hello ");
        assert_eq!(r.message["tool_calls"][0]["id"], "t1");
        assert_eq!(r.message["tool_calls"][0]["function"]["name"], "lookup");
        assert_eq!(
            r.message["tool_calls"][0]["function"]["arguments"],
            "{\"q\":\"x\"}"
        );

        let google = json!({
            "candidates": [{
                "content": {"parts": [
                    {"text": "answer"},
                    {"functionCall": {"name": "lookup", "args": {"q": "x"}}}
                ]},
                "finishReason": "STOP"
            }],
            "usageMetadata": {"promptTokenCount": 7, "candidatesTokenCount": 3, "totalTokenCount": 10}
        });
        let r = parse_reply("google_generate_content", google.to_string().as_bytes()).unwrap();
        assert_eq!(r.usage.prompt_tokens, 7);
        assert_eq!(r.usage.completion_tokens, 3);
        assert_eq!(r.usage.total_tokens, 10);
        assert_eq!(r.finish_reason.as_deref(), Some("tool_calls"));
        assert_eq!(r.message["content"], "answer");
        assert_eq!(r.message["tool_calls"][0]["function"]["name"], "lookup");
    }

    #[tokio::test]
    async fn provider_qualifier_extracts_through_anthropic_and_google_formats() {
        use carebus::interaction::Qualifier as _;
        use std::sync::{Arc, Mutex};

        let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let log = seen.clone();
        let app = axum::Router::new().fallback(
            move |uri: axum::http::Uri, headers: axum::http::HeaderMap| {
                let log = log.clone();
                async move {
                    let key = headers
                        .get("x-api-key")
                        .or_else(|| headers.get("x-goog-api-key"))
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or_default()
                        .to_string();
                    log.lock().unwrap().push((uri.path().to_string(), key));
                    let body = if uri.path().ends_with("/v1/messages") {
                        json!({
                            "content": [{
                                "type": "tool_use",
                                "id": "t1",
                                "name": "submit",
                                "input": {"request_type": "return", "order_id": "ORD-12345"}
                            }],
                            "stop_reason": "tool_use",
                            "usage": {"input_tokens": 5, "output_tokens": 2}
                        })
                    } else {
                        json!({
                            "candidates": [{
                                "content": {"parts": [{
                                    "functionCall": {
                                        "name": "submit",
                                        "args": {"request_type": "faq", "question": "hello"}
                                    }
                                }]},
                                "finishReason": "STOP"
                            }],
                            "usageMetadata": {
                                "promptTokenCount": 5,
                                "candidatesTokenCount": 2,
                                "totalTokenCount": 7
                            }
                        })
                    };
                    axum::Json(body)
                }
            },
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let start = StartData::default();
        let spaces = SpaceCatalog::bootstrap();

        let q = ProviderQualifier::new(
            reqwest::Client::new(),
            "anthropic_messages".into(),
            base.clone(),
            "m".into(),
            Some("a-key".into()),
            "provider:x".into(),
        );
        let ex = q
            .extract("I want to return my order", None, &start, &spaces)
            .await
            .unwrap();
        assert_eq!(ex.request_type.as_deref(), Some("return"));
        assert_eq!(ex.slots.get("order_id"), Some("ORD-12345"));

        let q = ProviderQualifier::new(
            reqwest::Client::new(),
            "google_generate_content".into(),
            base,
            "m".into(),
            Some("g-key".into()),
            "provider:x".into(),
        );
        let ex = q.extract("How long?", None, &start, &spaces).await.unwrap();
        assert_eq!(ex.request_type.as_deref(), Some("faq"));
        assert_eq!(ex.slots.get("question"), Some("hello"));

        let got = seen.lock().unwrap();
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0], ("/v1/messages".to_string(), "a-key".to_string()));
        assert_eq!(
            got[1],
            (
                "/v1beta/models/m:generateContent".to_string(),
                "g-key".to_string()
            )
        );
    }

    #[test]
    fn malformed_replies_and_unsupported_formats_are_typed() {
        assert!(matches!(
            parse_reply("openai_chat", b"nope"),
            Err(ChatError::NotJson)
        ));
        assert!(matches!(
            parse_reply("anthropic_messages", b"{}"),
            Err(ChatError::NoMessage)
        ));
        assert!(matches!(
            parse_reply("google_generate_content", b"{}"),
            Err(ChatError::NoMessage)
        ));
        assert!(matches!(
            parse_reply("systemone_jev", b"{}"),
            Err(ChatError::UnsupportedFormat(_))
        ));
        let e = ChatError::Http {
            status: 503,
            excerpt: "down".into(),
            retry_after: Some(Duration::from_secs(1)),
        };
        assert!(e.is_transient());
        assert_eq!(e.retry_after(), Some(Duration::from_secs(1)));
        assert!(
            !ChatError::Http {
                status: 400,
                excerpt: String::new(),
                retry_after: None
            }
            .is_transient()
        );
    }
}
