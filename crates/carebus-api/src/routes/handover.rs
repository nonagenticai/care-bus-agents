//! Internal handover between the website chat and Telegram.
//!
//! `POST /api/internal/handover` (service token) opens a forum topic in the support supergroup
//! for one conversation, records the `(chat_id, thread_id) -> conversation` mapping, posts the
//! opening note and takes the long human-mode lock so the agent stops answering.
//! `POST /api/internal/handover/reply` accepts an operator's message for a topic: it writes the
//! text to the conversation log as a `human` event (the web channel replays it to the visitor)
//! and supports `/auto` and `/close`. The web channel's own door
//! (`POST /api/channel/webchat/{key}/handover/reply`, authenticated by the channel secret) is the
//! same reply, with the caller's scope checked against the topic's.
//!
//! The bot is the existing @nonagenticaibot (one bot, one webhook: chat-bridge owns the webhook
//! and relays an unknown topic's message here), so nothing here registers a second bot.

use axum::{Json, Router, extract::State, routing::post};
use redis::AsyncCommands;
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::LazyLock;
use uuid::Uuid;

use carebus::Scope;
use carebus::chat::{self, ChatEvent};

use crate::{
    auth::{Caller, CallerKind},
    error::{ApiError, ApiJson, ApiResult},
    handover::{HandoverConfig, ReplyInput, conv_topic_key, topic_key},
    state::AppState,
};

/// The human-mode lock outlives a per-turn lock: an operator may take an hour to answer.
const HUMAN_LOCK_SECS: u64 = 24 * 3600;
const OPENING_MAX: usize = 3_500;
/// The oldest end is dropped first past this many events, so a long chat still opens with its tail.
const TRANSCRIPT_MAX: usize = 40;
/// Telegram's own topic-title cap.
const TOPIC_NAME_MAX: usize = 128;
const SEPARATOR: &str = "——————————";
/// The operator's commands, in the first thing he reads in a new topic.
const FOOTER: &str = "Reply here to take over (the LLM pauses automatically). /auto hands it back · /close finishes and deletes this topic · /block bans this visitor.";
const REDACTED_LINK: &str = "[download link shown in the chat]";

/// Every URL carrying a `token` query parameter — the one-time book download's shape. The same rule
/// chat-bridge applies to every operator-facing write (`src/book-links.ts`): the note is a Telegram
/// message, so it must never carry a link the visitor was given once.
static TOKEN_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\bhttps?://[^\s<>"']*[?&]token=[^\s<>"']+"#).expect("token-url regex")
});

fn redact(text: &str) -> String {
    TOKEN_URL.replace_all(text, REDACTED_LINK).into_owned()
}

/// The visitor facts the web channel stored beside the conversation (empty = the front end did not
/// send them; the caller then keeps the legacy note).
#[derive(Default)]
struct VisitorFacts {
    title: Option<String>,
    header: Option<String>,
    presence: Option<String>,
    intel: Option<String>,
    ip: Option<String>,
}

fn nonempty(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// The conversation's last `limit` events as operator lines: 💬 the visitor, 🤖 the assistant, a
/// person bare — the prefixes chat-bridge's seed used. Unreadable events and other roles are skipped,
/// and the one-time download link is redacted on every line.
async fn transcript(bus: &carebus::Bus, conv: &str, limit: usize) -> Vec<String> {
    let log = chat::log_key(bus, conv);
    let mut c = bus.conn();
    let len: usize = c.llen(&log).await.unwrap_or(0);
    if len == 0 {
        return Vec::new();
    }
    let start = len.saturating_sub(limit);
    let raw: Vec<String> = c.lrange(&log, start as isize, -1).await.unwrap_or_default();
    raw.iter()
        .filter_map(|raw| serde_json::from_str::<ChatEvent>(raw).ok())
        .filter_map(|ev| {
            let text = redact(ev.text.trim());
            if text.is_empty() {
                return None;
            }
            Some(match ev.role.as_str() {
                "customer" => format!("💬 {text}"),
                "agent" => format!("🤖 {text}"),
                "human" => text,
                _ => return None,
            })
        })
        .collect()
}

/// The topic's opening note: the front end's header/presence/intel replayed verbatim, the reason,
/// the transcript and the command legend. Oldest transcript lines are dropped first so the note fits
/// [`OPENING_MAX`], with a warning line when anything was dropped. No header (a channel that sends no
/// facts) keeps the legacy `Website chat <conv>` opening.
fn opening_note(conv: &str, reason: &str, facts: &VisitorFacts, lines: &[String]) -> String {
    let legacy = nonempty(facts.header.clone()).is_none();
    let mut head = nonempty(facts.header.clone()).unwrap_or_else(|| format!("Website chat {conv}"));
    head.push_str(&format!("\nReason: {}", reason.trim()));
    if let Some(p) = nonempty(facts.presence.clone()) {
        head.push('\n');
        head.push_str(&p);
    }
    if let Some(x) = nonempty(facts.intel.clone()) {
        head.push('\n');
        if legacy {
            head.push_str("Intel: ");
        }
        head.push_str(&x);
    } else if let Some(x) = nonempty(facts.ip.clone()) {
        head.push_str(&format!("\nIP: {x}"));
    }

    if lines.is_empty() {
        head.push('\n');
        head.push_str(SEPARATOR);
        head.push('\n');
        head.push_str(FOOTER);
        return head.chars().take(OPENING_MAX).collect();
    }

    let build = |shown: usize, trimmed: bool| {
        let mut note = head.clone();
        if trimmed {
            note.push_str(&format!(
                "\n⚠️ Showing the last {shown} messages — {} earlier ones did not fit.",
                lines.len() - shown
            ));
        }
        note.push('\n');
        note.push_str(SEPARATOR);
        for line in &lines[lines.len() - shown..] {
            note.push('\n');
            note.push_str(line);
        }
        note.push('\n');
        note.push_str(SEPARATOR);
        note.push('\n');
        note.push_str(FOOTER);
        note
    };

    let mut shown = lines.len();
    let mut note = build(shown, false);
    while shown > 1 && note.chars().count() > OPENING_MAX {
        shown -= 1;
        note = build(shown, true);
    }
    note.chars().take(OPENING_MAX).collect()
}

pub fn internal_routes() -> Router<AppState> {
    Router::new()
        .route("/api/internal/handover", post(open))
        .route("/api/internal/handover/reply", post(reply))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenInput {
    tenant_id: Uuid,
    job: String,
    conversation_id: String,
    /// The visitor's own words, for the topic's opening note.
    reason: String,
}

fn service_only(caller: &Caller) -> ApiResult<()> {
    if matches!(caller.kind, CallerKind::Service) {
        Ok(())
    } else {
        Err(ApiError::Forbidden("service token"))
    }
}

/// The handover door's configuration; a deployment without it refuses with a named 503.
fn cfg(s: &AppState) -> ApiResult<&HandoverConfig> {
    s.cfg
        .handover
        .as_ref()
        .ok_or(ApiError::NotConfigured("handover_not_configured"))
}

/// One Bot API call. The token is never logged; a Telegram refusal is a 500 with its description.
async fn telegram(
    s: &AppState,
    cfg: &HandoverConfig,
    method: &str,
    body: Value,
) -> ApiResult<Value> {
    let url = format!("{}/bot{}/{method}", cfg.api_url, cfg.bot_token);
    let resp = s
        .http
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|e| ApiError::Internal(anyhow::anyhow!("telegram {method}: {e}")))?;
    let status = resp.status();
    let payload: Value = resp.json().await.unwrap_or(Value::Null);
    if !status.is_success() || payload.get("ok").and_then(Value::as_bool) != Some(true) {
        let why = payload
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("no description");
        return Err(ApiError::Internal(anyhow::anyhow!(
            "telegram {method} refused: {why}"
        )));
    }
    Ok(payload.get("result").cloned().unwrap_or(Value::Null))
}

async fn open(
    caller: Caller,
    State(s): State<AppState>,
    ApiJson(i): ApiJson<OpenInput>,
) -> ApiResult<Json<Value>> {
    service_only(&caller)?;
    let cfg = cfg(&s)?;
    let job = i.job.trim();
    let conv = i.conversation_id.trim();
    if i.tenant_id.is_nil()
        || job.is_empty()
        || job.len() > 63
        || conv.is_empty()
        || conv.len() > 64
    {
        return Err(ApiError::BadRequest(
            "invalid_body",
            "tenant_id, job and conversation_id are required.".into(),
        ));
    }
    let scope = Scope::parse(&format!("{}/{}", i.tenant_id.hyphenated(), job))
        .map_err(ApiError::Internal)?;
    let bus = s.bus.scoped(&scope);
    let alive: bool = bus
        .conn()
        .exists(chat::conv_key(&bus, conv))
        .await
        .map_err(|e| ApiError::Internal(anyhow::anyhow!(e)))?;
    if !alive {
        return Err(ApiError::NotFound(format!("conversation {conv}")));
    }
    let chat_id = cfg.chat_id;
    // Visitor facts live beside the conversation, never in the transcript. Read before the topic
    // exists: the title is the front end's, and the note is composed from them below.
    let conv_key = chat::conv_key(&bus, conv);
    let facts = {
        let mut c = bus.conn();
        VisitorFacts {
            title: c
                .hget(&conv_key, "web_visitor_title")
                .await
                .unwrap_or_default(),
            header: c
                .hget(&conv_key, "web_visitor_header")
                .await
                .unwrap_or_default(),
            presence: c
                .hget(&conv_key, "web_visitor_presence")
                .await
                .unwrap_or_default(),
            intel: c.hget(&conv_key, "web_intel").await.unwrap_or_default(),
            ip: c.hget(&conv_key, "web_ip").await.unwrap_or_default(),
        }
    };
    let name: String = nonempty(facts.title.clone())
        .unwrap_or_else(|| format!("chat {}", &conv[..conv.len().min(12)]))
        .chars()
        .take(TOPIC_NAME_MAX)
        .collect();
    let topic = telegram(
        &s,
        cfg,
        "createForumTopic",
        json!({"chat_id": chat_id, "name": name}),
    )
    .await?;
    let thread = topic
        .get("message_thread_id")
        .and_then(Value::as_i64)
        .ok_or_else(|| ApiError::Internal(anyhow::anyhow!("createForumTopic: no thread id")))?;
    let mapping = json!({"tenant_id": i.tenant_id, "job": job, "conversation_id": conv});
    let reverse = json!({"chat_id": chat_id, "thread_id": thread});
    let mut c = bus.conn();
    let _: () = c
        .set_ex(
            // The root bus, not the scoped one: the reply route finds the scope from this mapping, so the key
            // carries the deployment prefix only.
            topic_key(&s.bus, chat_id, thread),
            mapping.to_string(),
            chat::TTL_SECS,
        )
        .await
        .map_err(|e| ApiError::Internal(anyhow::anyhow!(e)))?;
    // The reverse mapping: a visitor's next message goes into its topic while a person holds the chat.
    let _: () = c
        .set_ex(
            conv_topic_key(&bus, conv),
            reverse.to_string(),
            chat::TTL_SECS,
        )
        .await
        .map_err(|e| ApiError::Internal(anyhow::anyhow!(e)))?;
    // Everything the operator needs to decide "type now or write for later": the front end's
    // header/presence/intel, the platform's reason, the transcript and the command legend.
    let lines = transcript(&bus, conv, TRANSCRIPT_MAX).await;
    let note = opening_note(conv, &i.reason, &facts, &lines);
    telegram(
        &s,
        cfg,
        "sendMessage",
        json!({"chat_id": chat_id, "message_thread_id": thread, "text": note}),
    )
    .await?;
    // Human mode: the per-turn lock holds a foreign token with a long TTL, so the agent leaves
    // the conversation alone until /auto or /close removes the key.
    let _: () = redis::cmd("SET")
        .arg(chat::lock_key(&bus, conv))
        .arg(Uuid::new_v4().to_string())
        .arg("EX")
        .arg(HUMAN_LOCK_SECS)
        .query_async(&mut c)
        .await
        .map_err(|e| ApiError::Internal(anyhow::anyhow!(e)))?;
    Ok(Json(
        json!({"status": "handed_over", "chat_id": chat_id, "thread_id": thread}),
    ))
}

/// The inbound half: one operator message for a topic. `expected` is the caller's scope when the caller is a
/// channel (the web door); a topic of another tenant or job is then a 404, exactly as an unknown topic is.
pub async fn apply_reply(
    s: &AppState,
    expected: Option<&Scope>,
    i: &ReplyInput,
) -> ApiResult<Json<Value>> {
    let cfg = cfg(s)?;
    if !cfg.operator_ids.contains(&i.from_id) {
        return Err(ApiError::Forbidden("the operator"));
    }
    let text = i.text.trim();
    if text.is_empty() || text.len() > 4_000 {
        return Err(ApiError::BadRequest(
            "invalid_body",
            "text must be 1 to 4000 bytes.".into(),
        ));
    }
    // The mapping is global across tenants and jobs, under the deployment prefix: find the bus from the key itself.
    let mut admin = s.bus.conn();
    let raw: Option<String> = admin
        .get(topic_key(&s.bus, i.chat_id, i.thread_id))
        .await
        .map_err(|e| ApiError::Internal(anyhow::anyhow!(e)))?;
    let Some(raw) = raw else {
        return Err(ApiError::NotFound("handover topic".into()));
    };
    let m: Value = serde_json::from_str(&raw)
        .map_err(|e| ApiError::Internal(anyhow::anyhow!("handover mapping: {e}")))?;
    let tenant = m
        .get("tenant_id")
        .and_then(Value::as_str)
        .and_then(|v| Uuid::parse_str(v).ok())
        .ok_or_else(|| ApiError::Internal(anyhow::anyhow!("handover mapping: tenant")))?;
    let job = m
        .get("job")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::Internal(anyhow::anyhow!("handover mapping: job")))?;
    let conv = m
        .get("conversation_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::Internal(anyhow::anyhow!("handover mapping: conversation")))?;
    if let Some(expected) = expected
        && (expected.tenant != tenant || expected.job != job)
    {
        return Err(ApiError::NotFound("handover topic".into()));
    }
    let scope =
        Scope::parse(&format!("{}/{}", tenant.hyphenated(), job)).map_err(ApiError::Internal)?;
    let bus = s.bus.scoped(&scope);
    // The command replies compose in the job's effective language; a plain operator message is copied verbatim.
    let language = crate::routes::conversations::scope_language(s, &scope).await;
    let catalog = carebus::messages::catalog(&language);
    let command = text.split_whitespace().next().unwrap_or_default();
    let (say, release) = match command {
        "/auto" => (catalog.handover_auto.to_string(), true),
        "/close" => (catalog.handover_close.to_string(), true),
        _ => (text.to_string(), false),
    };
    // `/close` finishes the conversation: the note promises it, so the topic is actually deleted
    // (and the mapping dropped, so a later update for that thread resolves to nothing). `/auto`
    // releases the lock but leaves the topic for the record.
    let close = command == "/close";
    chat::append_and_publish(&bus, &ChatEvent::new(conv, "human", &say, None))
        .await
        .map_err(|e| ApiError::Internal(anyhow::anyhow!(e)))?;
    let _: i64 = admin
        .expire(
            topic_key(&s.bus, i.chat_id, i.thread_id),
            chat::TTL_SECS as i64,
        )
        .await
        .unwrap_or(0);
    let _: i64 = admin
        .expire(conv_topic_key(&bus, conv), chat::TTL_SECS as i64)
        .await
        .unwrap_or(0);
    if release {
        let _: i64 = admin
            .del(chat::lock_key(&bus, conv))
            .await
            .unwrap_or_default();
        let _: i64 = admin
            .del(conv_topic_key(&bus, conv))
            .await
            .unwrap_or_default();
        if close {
            match telegram(
                s,
                cfg,
                "deleteForumTopic",
                json!({"chat_id": i.chat_id, "message_thread_id": i.thread_id}),
            )
            .await
            {
                Ok(_) => {
                    let _: i64 = admin
                        .del(topic_key(&s.bus, i.chat_id, i.thread_id))
                        .await
                        .unwrap_or_default();
                }
                // The topic may already be gone (a redelivered /close); the mapping then keeps
                // only its TTL. Never fail the reply: the visitor's farewell already went out.
                Err(_) => tracing::warn!(
                    thread = i.thread_id,
                    "handover: deleting the closed topic failed; the mapping expires on its TTL"
                ),
            }
        }
    } else {
        let _: i64 = admin
            .expire(chat::lock_key(&bus, conv), HUMAN_LOCK_SECS as i64)
            .await
            .unwrap_or(0);
    }
    Ok(Json(
        json!({"ok": true, "conversation_id": conv, "released": release}),
    ))
}

async fn reply(
    caller: Caller,
    State(s): State<AppState>,
    ApiJson(i): ApiJson<ReplyInput>,
) -> ApiResult<Json<Value>> {
    service_only(&caller)?;
    apply_reply(&s, None, &i).await
}

/// Post a visitor's message into the conversation's topic while a person holds it. A missing mapping or a Telegram
/// refusal is logged, never returned: the visitor's message is already in the conversation log.
pub async fn forward_to_topic(s: &AppState, bus: &carebus::Bus, conversation_id: &str, text: &str) {
    let Some(cfg) = s.cfg.handover.as_ref() else {
        return;
    };
    let mut c = bus.conn();
    let raw: Option<String> = match c.get(conv_topic_key(bus, conversation_id)).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(conversation = %conversation_id, error = %e, "handover topic lookup failed");
            return;
        }
    };
    let Some(raw) = raw else {
        return;
    };
    let place: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(conversation = %conversation_id, error = %e, "handover topic mapping unreadable");
            return;
        }
    };
    let (Some(chat_id), Some(thread_id)) = (
        place.get("chat_id").and_then(Value::as_i64),
        place.get("thread_id").and_then(Value::as_i64),
    ) else {
        tracing::warn!(conversation = %conversation_id, "handover topic mapping incomplete");
        return;
    };
    let text: String = text.chars().take(OPENING_MAX).collect();
    if let Err(e) = telegram(
        s,
        cfg,
        "sendMessage",
        json!({"chat_id": chat_id, "message_thread_id": thread_id, "text": text}),
    )
    .await
    {
        tracing::warn!(conversation = %conversation_id, error = %e, "forwarding a visitor message to its topic failed");
        return;
    }
    let _: i64 = c
        .expire(conv_topic_key(bus, conversation_id), chat::TTL_SECS as i64)
        .await
        .unwrap_or(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich_facts() -> VisitorFacts {
        VisitorFacts {
            title: Some("💬 Visitor 18:22 #v4e9642f6".into()),
            header: Some(
                "🆕 New chat — Visitor 18:22\n🔑 #v4e9642f6 · first session from this network"
                    .into(),
            ),
            presence: Some("🟢 On the page right now — reply and they will see it live.".into()),
            intel: Some("🌍 203.0.113.7 — The Netherlands (cf: NL)".into()),
            ip: Some("203.0.113.7".into()),
        }
    }

    #[test]
    fn a_rich_note_carries_the_header_reason_presence_intel_transcript_and_footer() {
        let lines = vec![
            "💬 what is it?".to_string(),
            "🤖 It is George's site.".to_string(),
            "💬 I want to talk to George".to_string(),
        ];
        let note = opening_note("conv-1", "wants to talk to George", &rich_facts(), &lines);
        assert!(
            note.starts_with("🆕 New chat — Visitor 18:22\n🔑 #v4e9642f6"),
            "{note}"
        );
        assert!(
            note.contains("\nReason: wants to talk to George\n"),
            "{note}"
        );
        assert!(note.contains("🟢 On the page right now"), "{note}");
        assert!(note.contains("🌍 203.0.113.7"), "{note}");
        assert!(note.contains("💬 I want to talk to George"), "{note}");
        assert!(note.contains("/auto hands it back"), "{note}");
        assert!(
            !note.contains("\nIP: "),
            "the geo block already carries the IP: {note}"
        );
    }

    #[test]
    fn without_facts_the_note_keeps_the_legacy_opening() {
        let facts = VisitorFacts {
            ip: Some("203.0.113.7".into()),
            intel: Some("NL · KPN".into()),
            ..VisitorFacts::default()
        };
        let note = opening_note("conv-9", "visitor asked for George", &facts, &[]);
        assert!(
            note.starts_with("Website chat conv-9\nReason: visitor asked for George"),
            "{note}"
        );
        assert!(note.contains("Intel: NL · KPN"), "{note}");
        assert!(note.contains("Reply here to take over"), "{note}");
    }

    #[test]
    fn an_over_long_transcript_drops_its_oldest_lines_first() {
        let lines: Vec<String> = (0..80)
            .map(|i| format!("💬 message {i} {}", "x".repeat(80)))
            .collect();
        let note = opening_note("conv-2", "wants to talk", &rich_facts(), &lines);
        assert!(
            note.chars().count() <= OPENING_MAX,
            "{}",
            note.chars().count()
        );
        assert!(note.contains("⚠️ Showing the last"), "{note}");
        assert!(note.contains("message 79"), "the tail is kept: {note}");
        assert!(
            !note.contains("💬 message 0 "),
            "the oldest line is dropped"
        );
        assert!(
            note.trim_end().ends_with("/block bans this visitor."),
            "{note}"
        );
    }

    #[test]
    fn a_one_time_download_link_is_redacted() {
        assert_eq!(
            redact("see https://nonagentic.ai/book/download?token=abc123 now"),
            "see [download link shown in the chat] now"
        );
        assert_eq!(
            redact("https://nonagentic.ai/book/download?x=1&token=abc123."),
            "[download link shown in the chat]"
        );
    }
}
