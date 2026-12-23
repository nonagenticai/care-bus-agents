//! Interaction agent: talks to the customer, holds a draft until every
//! required field is known, and only then publishes to `bus:customer`.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use redis::AsyncCommands;
use rig_agent::AgentBuilder;
use rig_agent::extractor::{Extractor, ExtractorBuilder};
use rig_core::http_client::{self, DynHttpClient, HttpMiddleware};
use rig_core::providers::openai::OpenAIConfig;
use rig_core::wasm_compat::WasmBoxedFuture;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::bus::{Bus, ConsumeOptions, Envelope};
use crate::domain::{
    Outcome, QualifiedRequest, REQUEST_QUALIFIED, REQUEST_RESOLVED, RequestType, Resolution, Slots,
};
use crate::gates::{GateClient, RequestDecision, RequestGate, Verdict, response_state};
use crate::language;
use crate::language_source::{FixedLanguage, LanguageSource};
use crate::messages;
use crate::spaces::{ContextSpace, SpaceCatalog};

pub const GROUP: &str = "interaction";

/// What the qualifier reads out of one customer message.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct Extraction {
    /// One of the `request_types` listed in the prompt, or null if the message does not say.
    pub request_type: Option<String>,
    /// The fields the message gives, each under its name from the request type's `fields` in the prompt
    /// (e.g. `order_id`, `reason`). Flattened so the tool schema has no nested `$ref` object: vLLM's Qwen
    /// tool parser returns an untyped nested object as a JSON string.
    #[serde(flatten)]
    pub slots: Slots,
}

/// The JSON schema of [`Extraction`] as sent to a model's `submit` function (the contract chat formats and
/// the rig extractor both use the same documented shape).
pub fn extraction_schema() -> Value {
    serde_json::to_value(schemars::schema_for!(Extraction)).unwrap_or(Value::Null)
}

/// The bootstrap job's request types: the keyword rules, questions and reply templates below know these. Any
/// other request type of the job (a context space added in a release) gets the generic behaviour.
pub const BUILT_IN: [&str; 5] = [
    "return",
    "warranty_claim",
    "delivery_status",
    "payment_error",
    "faq",
];

/// What the model is told a field means; the field's own name for fields the bootstrap job does not have.
pub fn field_hint(field: &str) -> &str {
    match field {
        "order_id" => "Order number like ORD-58213.",
        "reason" => "Why the customer returns the item.",
        "defect" => "What is wrong with the item.",
        "error_type" => "duplicate_charge or payment_declined.",
        "question" => "The customer's general question.",
        // The website action spaces (care-bus #53). Without a hint the model echoes the visitor's
        // own words, which is how a live ebook request went out as language "English" and
        // book-fulfillment refused it (invalid_language; it takes edition codes). The email is the
        // address the customer gives (which need not be the record's), and every edition the worker
        // accepts is listed: a missing pl made a live Polish request default to en (2026-11-30).
        "email" => {
            "Only the email address, exactly as given (e.g. ada@example.com); never a whole sentence."
        }
        // The lead space: what the visitor is called and where they work, in their own words.
        "name" => "Only the visitor's personal name (e.g. Ada Lovelace), never a whole sentence.",
        "company" => "Only the company name (e.g. Analytical Engines), never a whole sentence.",
        "language" => "The edition's language code: en, nl, de, fr, es, pl, he or ar.",
        other => other,
    }
}

/// The request types and their fields as the qualifier's prompt lists them.
fn request_types_prompt(spaces: &SpaceCatalog) -> Value {
    spaces
        .spaces()
        .iter()
        .map(|s| {
            let fields: serde_json::Map<String, Value> = s
                .required
                .iter()
                .map(|f| (f.clone(), Value::String(field_hint(f).to_string())))
                .collect();
            serde_json::json!({"request_type": s.request_type, "fields": fields})
        })
        .collect()
}

/// Caps on the platform qualifier's turn prompt. Outlier guards only: a prompt within every cap is
/// byte-for-byte the prompt it was before the budget existed, and `Draft::awaiting` / `request_types`
/// are never touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromptBudget {
    pub message_chars: usize,
    pub draft_utterance_chars: usize,
    pub preamble_chars: usize,
    pub records_chars: usize,
}

impl Default for PromptBudget {
    fn default() -> Self {
        Self {
            message_chars: 4_000,
            draft_utterance_chars: 2_000,
            preamble_chars: 4_000,
            records_chars: 6_000,
        }
    }
}

/// `s` cut to `max` chars keeping both ends, so an identifier the message opens or closes with
/// survives. The ellipsis is one character over the cap.
fn head_tail(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        return s.to_string();
    }
    if max <= 16 {
        return chars[..max].iter().collect();
    }
    let head = max * 3 / 4;
    let tail = max - head;
    format!(
        "{}…{}",
        chars[..head].iter().collect::<String>(),
        chars[chars.len() - tail..].iter().collect::<String>()
    )
}

/// Every string inside a record capped at `max` chars; identifiers and item names are short, a long
/// description is not what the qualifier needs.
fn cap_strings(v: &mut serde_json::Value, max: usize) {
    match v {
        serde_json::Value::String(s) => *s = head_tail(s, max),
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| cap_strings(x, max)),
        serde_json::Value::Object(o) => o.values_mut().for_each(|x| cap_strings(x, max)),
        _ => {}
    }
}

/// The conversation's records within `max` serialized chars: the first five of each list as the
/// tenant's backend ordered them, then a list is shortened until the JSON fits.
fn budgeted_records(start: &StartData, max: usize) -> serde_json::Value {
    let mut v = serde_json::to_value(start).unwrap_or(serde_json::Value::Null);
    cap_strings(&mut v, 400);
    for key in ["orders", "payments"] {
        if let Some(a) = v.get_mut(key).and_then(serde_json::Value::as_array_mut) {
            a.truncate(5);
        }
    }
    while serde_json::to_string(&v)
        .map(|s| s.chars().count())
        .unwrap_or(usize::MAX)
        > max
    {
        let mut dropped = false;
        for key in ["orders", "payments"] {
            if let Some(a) = v.get_mut(key).and_then(serde_json::Value::as_array_mut)
                && !a.is_empty()
            {
                a.pop();
                dropped = true;
            }
        }
        if !dropped {
            break;
        }
    }
    v
}

/// The JSON one qualification turn sends: the message, the draft so far, the conversation's records,
/// the job's request types and the job's own preamble (`null` when the job has none). With a
/// [`PromptBudget`], the outlier fields are capped; without one the prompt is unchanged.
pub fn extraction_prompt(
    text: &str,
    draft: Option<&Draft>,
    start: &StartData,
    spaces: &SpaceCatalog,
    job_preamble: Option<&str>,
    budget: Option<&PromptBudget>,
) -> String {
    let message = match budget {
        Some(b) => head_tail(text, b.message_chars),
        None => text.to_string(),
    };
    let draft = match (draft, budget) {
        (None, _) => None,
        (Some(d), None) => Some(d.clone()),
        (Some(d), Some(b)) => {
            let mut d = d.clone();
            d.utterance = head_tail(&d.utterance, b.draft_utterance_chars);
            Some(d)
        }
    };
    let records = match budget {
        Some(b) => budgeted_records(start, b.records_chars),
        None => serde_json::to_value(start).unwrap_or(serde_json::Value::Null),
    };
    let preamble = match (job_preamble, budget) {
        (Some(p), Some(b)) => Some(head_tail(p, b.preamble_chars)),
        _ => job_preamble.map(str::to_string),
    };
    serde_json::json!({
        "message": message,
        "draft": draft,
        "recent_records": records,
        "request_types": request_types_prompt(spaces),
        "job_preamble": preamble,
    })
    .to_string()
}

/// conversation-start-data: the records the qualifier sees for this conversation. The caller loads
/// them from the tenant's own backend (carebus-api reads demo-backends' database); a job without a
/// backend, or a visitor, gets the empty default. Nothing is compiled in.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StartData {
    #[serde(default)]
    pub customer: Value,
    #[serde(default)]
    pub orders: Vec<Value>,
    #[serde(default)]
    pub payments: Vec<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Draft {
    pub request_type: RequestType,
    pub slots: Slots,
    pub utterance: String,
    pub awaiting: Option<String>,
}

pub trait Qualifier: Send + Sync + 'static {
    /// `spaces` are the scope's context spaces: the request types (and their fields) the message can qualify as.
    fn extract(
        &self,
        text: &str,
        draft: Option<&Draft>,
        start: &StartData,
        spaces: &SpaceCatalog,
    ) -> impl std::future::Future<Output = Result<Extraction>> + Send;

    /// [`Qualifier::extract`] with the job's own preamble, when the job has one. The default ignores
    /// it; a model-backed qualifier sends it along with the prompt.
    fn extract_with(
        &self,
        text: &str,
        draft: Option<&Draft>,
        start: &StartData,
        spaces: &SpaceCatalog,
        _job_preamble: Option<&str>,
    ) -> impl std::future::Future<Output = Result<Extraction>> + Send {
        self.extract(text, draft, start, spaces)
    }
}

/// Keyword rules. Deterministic, for tests and running without a model. The bootstrap request types have their
/// keyword rules; any other request type of the job is recognised when the message names it (`gift card` for
/// `gift_card`), and its fields are filled one answer per question.
pub struct RuleQualifier;

impl Qualifier for RuleQualifier {
    async fn extract(
        &self,
        text: &str,
        draft: Option<&Draft>,
        start: &StartData,
        spaces: &SpaceCatalog,
    ) -> Result<Extraction> {
        let t = text.to_lowercase();
        let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
        let named = spaces
            .spaces()
            .iter()
            .map(|s| s.request_type.as_str())
            .filter(|rt| !BUILT_IN.contains(rt))
            .find(|rt| t.contains(&rt.replace('_', " ")));
        let request_type = named.or_else(|| {
            if has(&["charged", "payment", "declined", "card"]) {
                Some("payment_error")
            } else if has(&["how long", "how do", "policy", "what is"]) && !has(&["my "]) {
                Some("faq")
            } else if has(&["warranty", "stopped working", "broken", "defect", "faulty"]) {
                Some("warranty_claim")
            } else if has(&["return", "send it back"]) {
                Some("return")
            } else if has(&["where is", "track", "deliver", "parcel", "arrive"]) {
                Some("delivery_status")
            } else {
                None
            }
        });
        let mut slots = Slots::default();
        if let Some(id) = find_order_id(&t, start) {
            slots.set("order_id", id);
        }
        let awaiting = draft.and_then(|d| d.awaiting.as_deref());
        let rt = request_type.or(draft.map(|d| d.request_type.as_str()));
        match rt {
            Some("return")
                if awaiting == Some("reason")
                    || has(&["because", "too ", "doesn't fit", "don't like"]) =>
            {
                slots.set("reason", text)
            }
            Some("warranty_claim")
                if awaiting == Some("defect") || has(&["stopped working", "broken", "faulty"]) =>
            {
                slots.set("defect", text)
            }
            Some("payment_error") if has(&["twice", "double", "duplicate"]) => {
                slots.set("error_type", "duplicate_charge")
            }
            Some("payment_error") if has(&["declined", "failed"]) => {
                slots.set("error_type", "payment_declined")
            }
            Some("faq") => slots.set("question", text),
            // Any other request type: the message answers the field it was asked for.
            Some(other) if !BUILT_IN.contains(&other) => {
                if let Some(field) = awaiting.filter(|f| slots.get(f).is_none()) {
                    slots.set(field, text);
                }
            }
            _ => {}
        }
        // Infer from conversation-start-data when the customer did not say.
        if slots.get("order_id").is_none() && rt == Some("delivery_status") {
            let open: Vec<&Value> = start
                .orders
                .iter()
                .filter(|o| o["status"] == "in_transit")
                .collect();
            if let [only] = open.as_slice()
                && let Some(id) = only["order_id"].as_str()
            {
                slots.set("order_id", id);
            }
        }
        if slots.get("order_id").is_none() && slots.get("error_type") == Some("duplicate_charge") {
            let dup = start
                .payments
                .windows(2)
                .find(|w| w[0]["order_id"] == w[1]["order_id"] && w[0]["amount"] == w[1]["amount"]);
            if let Some(id) = dup.and_then(|w| w[0]["order_id"].as_str()) {
                slots.set("order_id", id);
            }
        }
        Ok(Extraction {
            request_type: request_type.map(String::from),
            slots,
        })
    }
}

fn find_order_id(t: &str, start: &StartData) -> Option<String> {
    if let Some(i) = t.find("ord-") {
        let digits: String = t[i + 4..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if digits.len() == 5 {
            return Some(format!("ORD-{digits}"));
        }
    }
    start.orders.iter().find_map(|o| {
        let item = o["item"].as_str()?.to_lowercase();
        let hit = item
            .split_whitespace()
            .filter(|w| w.len() > 4)
            .any(|w| t.contains(w.trim_end_matches('s')));
        hit.then(|| o["order_id"].as_str().map(String::from))
            .flatten()
    })
}

/// The message itself fills a space's `question` slot when the qualifier left it out: the customer who
/// typed "How long does a refund take?" must not be asked "What's your question?". The keyword rules
/// already do this for `faq` ([`RuleQualifier`]); a model may name the request type and omit the
/// free-text field. An extracted question is never overwritten.
fn fill_question(required: &[String], slots: &mut Slots, text: &str) {
    if slots.get("question").is_none() && required.iter().any(|field| field == "question") {
        slots.set("question", text);
    }
}

/// Recover a model qualifier's nested wrapper. The platform's Qwen tool parser occasionally returns
/// `{"title":"Extraction","fields":"{\"email\":…,\"language\":\"nl\"}"}` instead of the flat slot map —
/// the same nested-object-as-JSON-string behaviour the flattened `Extraction` schema warns about. Scalar
/// members of `fields` are recovered as slots; a flat extraction is untouched and the wrapper keys are
/// removed so they can never look like slots.
fn unwrap_nested_slots(slots: &mut Slots) {
    let Some(raw) = slots.get("fields") else {
        return;
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) else {
        return;
    };
    for (name, value) in map {
        slots.set_json_scalar(name, value);
    }
    slots.set("fields", "");
    slots.set("title", "");
}

/// The first edition that appears as a whole word in `text`: its code (`nl`) or its English name
/// (`Dutch`). `Nederlands edition (nl)` → `nl`; `English please` → `en`.
fn language_code(text: &str) -> Option<&'static str> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .find_map(|word| {
            let word = word.to_ascii_lowercase();
            crate::language::LANGUAGES
                .iter()
                .copied()
                .find(|(code, name, _)| *code == word.as_str() || name.to_ascii_lowercase() == word)
                .map(|(code, _, _)| code)
        })
}

/// The first email address in `text`, as written: the run of address characters around the `@`,
/// with the sentence's trailing punctuation trimmed. `None` without a dot in the domain.
fn first_email(text: &str) -> Option<&str> {
    let at = text.find('@')?;
    let mut start = at;
    for (i, c) in text[..at].char_indices().rev() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-') {
            start = i;
        } else {
            break;
        }
    }
    let mut end = at + 1;
    for (i, c) in text[at + 1..].char_indices() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '-') {
            end = at + 1 + i + c.len_utf8();
        } else {
            break;
        }
    }
    let candidate = text[start..end].trim_matches('.');
    let (_, domain) = candidate.split_once('@')?;
    domain.contains('.').then_some(candidate)
}

/// `s` without any of `prefixes` (case-insensitive) at its start.
fn strip_prefix_ci<'a>(s: &'a str, prefixes: &[&str]) -> &'a str {
    let lower = s.to_ascii_lowercase();
    for p in prefixes {
        if lower.starts_with(p) {
            return s[p.len()..].trim_start();
        }
    }
    s
}

/// `s` without surrounding whitespace, quotes or sentence punctuation.
fn trim_edges(s: &str) -> &str {
    s.trim()
        .trim_matches(|c: char| matches!(c, ',' | '.' | '!' | ';' | ':' | '"' | '\''))
}

/// The qualifier echoes whole sentences into the lead's slots ("I'm Ada Lovelace,
/// ada@example.com, from Analytical Engines"); a card wants the three values alone. Deterministic:
/// the email becomes the address in the sentence, the name the person's own words, the company the
/// part after "from". A value with nothing to clean is unchanged.
fn normalize_lead_slots(slots: &mut Slots) {
    if let Some(v) = slots.get("email").map(str::to_owned)
        && let Some(email) = first_email(&v)
        && email != v
    {
        slots.set("email", email);
    }
    if let Some(v) = slots.get("name").map(str::to_owned) {
        let v = strip_prefix_ci(
            v.trim(),
            &[
                "i'm ",
                "i am ",
                "my name is ",
                "this is ",
                "it's ",
                "we're ",
                "we are ",
            ],
        );
        let v = match v.split_once(',') {
            Some((head, _)) => head,
            None => v,
        };
        let v = match v.to_ascii_lowercase().find(" from ") {
            Some(i) => &v[..i],
            None => v,
        };
        slots.set("name", trim_edges(v));
    }
    if let Some(v) = slots.get("company").map(str::to_owned) {
        let v = strip_prefix_ci(v.trim(), &["from ", "we're ", "we are ", "at "]);
        slots.set("company", trim_edges(v));
    }
}

/// A direct answer to the question the agent just asked is that field's value, even when the model's
/// extraction omits it. Mirrors [`RuleQualifier`]'s custom-space branch and never overwrites an extracted
/// value; a question back ("what?") is left for the qualifier. The `language` field takes the edition
/// code from the answer (the ebook tool rejects a name), falling back to the text only when no code is
/// present.
fn echo_awaited(draft: &mut Draft, text: &str) {
    let Some(field) = draft.awaiting.clone() else {
        return;
    };
    let answer = text.trim();
    if answer.is_empty() || answer.ends_with('?') || draft.slots.get(&field).is_some() {
        return;
    }
    let value = match field.as_str() {
        "language" => language_code(answer).unwrap_or(answer),
        _ => answer,
    };
    draft.slots.set(field, value);
}

pub const PREAMBLE: &str = "You are the intake step of a customer-care desk. From the customer's latest \
message, the draft request so far and the customer's recent records, extract the request type (one of \
`request_types`) and any of its `fields` the message provides, each under its field name. Use order ids \
from the recent records when the customer names the item. Never invent a value: leave a field out when \
the message and records do not give it. When `job_preamble` is present, follow it as this job's own \
instructions.";

pub const LLM_TIMEOUT_SECS: u64 = 60;
/// Extractor retries after the first attempt.
pub const LLM_RETRIES: u64 = 2;
/// Worst-case time one `Qualifier::extract` call can take.
pub const QUALIFIER_BUDGET_SECS: u64 = LLM_TIMEOUT_SECS * (LLM_RETRIES + 1);
pub const LLM_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(LLM_TIMEOUT_SECS);
/// Reasoning tokens count against this budget, so it is generous. 6144, not 4096: rig 0.46's typed
/// extractor discards `finish_reason`, so a reply cut at the cap surfaces only as a parse failure
/// after its two retries; the extra headroom is a ceiling (the model still stops at EOS), not a spend.
const MAX_TOKENS: u64 = 6144;
/// The extraction turn's output-token ceiling, shared by the rig and contract-format qualifiers.
pub const QUALIFIER_MAX_TOKENS: u64 = MAX_TOKENS;

/// What one model-backed extraction spent, all retries included (W3 plan 15: the API writes it to its usage ledger).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LlmUsage {
    pub provider: String,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Completion requests of the accepted attempt.
    pub calls: u64,
    pub latency_ms: u64,
}

tokio::task_local! {
    static LLM_USAGE: std::cell::RefCell<Vec<LlmUsage>>;
}

/// Hand `u` to the enclosing [`metered`] call; a no-op outside one.
pub fn record_llm_usage(u: LlmUsage) {
    let _ = LLM_USAGE.try_with(|c| c.borrow_mut().push(u));
}

/// Run `fut` and return what every model call inside it recorded, so a caller can meter usage without the
/// `Qualifier` trait carrying it.
pub async fn metered<F: std::future::Future>(fut: F) -> (F::Output, Vec<LlmUsage>) {
    LLM_USAGE
        .scope(std::cell::RefCell::new(Vec::new()), async move {
            let out = fut.await;
            (out, LLM_USAGE.with(|c| c.take()))
        })
        .await
}

/// Provider recorded for the qualifier's endpoint (the vLLM gateway), as billing's `provider_pricing` keys it.
pub const LLM_PROVIDER: &str = "vllm";

/// The end tenant a platform-model call is made for, so inference-router bills that tenant rather than care-bus'
/// own licence. Sent only to the platform's model, never to a tenant's own provider. The vLLM gateway ignores it.
pub const EFFECTIVE_TENANT_HEADER: &str = "x-effective-tenant-id";

tokio::task_local! {
    static EFFECTIVE_TENANT: uuid::Uuid;
}

/// Run `fut` with `tenant` as the end tenant of every platform-model call inside it ([`EFFECTIVE_TENANT_HEADER`]).
pub async fn with_effective_tenant<F: std::future::Future>(
    tenant: uuid::Uuid,
    fut: F,
) -> F::Output {
    EFFECTIVE_TENANT.scope(tenant, fut).await
}

/// The enclosing [`with_effective_tenant`] tenant, `None` outside one.
pub fn effective_tenant() -> Option<uuid::Uuid> {
    EFFECTIVE_TENANT.try_with(|t| *t).ok()
}

/// Sets [`EFFECTIVE_TENANT_HEADER`] and the caller identity inference-router requires (`X-App-Id`, `X-Project-Id`,
/// `X-Actor-Id`: [`crate::identity::router_headers`]) from the enclosing [`with_effective_tenant`] on every request
/// of the platform qualifier's rig client; outside one the request goes without any of them. No person is behind a
/// qualifier call (a conversation's customers are not Keycloak users), so the actor is `service_actor`
/// ([`crate::identity::SERVICE_ACTOR_ENV`]), and with none set no `X-Actor-Id` is sent.
#[derive(Clone, Copy, Debug, Default)]
pub struct EffectiveTenantHeader {
    pub service_actor: Option<uuid::Uuid>,
}

impl EffectiveTenantHeader {
    /// The headers this middleware adds, outside rig's `Exchange`. rig 0.46 makes `Exchange`
    /// `#[non_exhaustive]` with no constructor, so the hook delegates here and the tests exercise
    /// the same code without forging a request.
    pub fn apply(&self, headers: &mut http_client::HeaderMap) {
        if let Some(tenant) = effective_tenant() {
            for (name, value) in crate::identity::router_headers(tenant, self.service_actor) {
                if let Ok(v) = http_client::HeaderValue::try_from(value) {
                    headers.insert(name, v);
                }
            }
        }
    }
}

impl HttpMiddleware for EffectiveTenantHeader {
    fn before_request_headers<'a>(
        &'a self,
        _exchange: http_client::Exchange<'a>,
        headers: &'a mut http_client::HeaderMap,
    ) -> WasmBoxedFuture<'a, http_client::Result<()>> {
        self.apply(headers);
        Box::pin(async { Ok(()) })
    }
}

/// Model-backed qualifier on rig's typed extractor, over an OpenAI-compatible
/// Chat Completions endpoint (vLLM).
pub struct RigQualifier {
    extractor: Extractor<Extraction>,
    model_id: String,
    /// The platform qualifier's outlier caps; `None` (the email and tenant-provider paths) is no cap.
    budget: Option<PromptBudget>,
}

impl RigQualifier {
    /// Deployment-only standalone path: reads `VLLM_LICENSE_TOKEN`, `CAREBUS_LLM_BASE_URL`, `CAREBUS_MODEL` (all
    /// three required, no default endpoint or model) and `SERVICE_ACTOR_ID` (optional; malformed is an error).
    /// API tenants never use this: carebus-api resolves the tenant's `llm_small` row through the contract adapter.
    pub fn from_env() -> Result<Self> {
        Self::from_vars(crate::env_lookup)
    }

    /// [`Self::from_env`] over any lookup, so tests never touch the process environment. An unset or blank
    /// endpoint or model is an error naming the variable: no platform model fallback.
    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let required = |k: &str| -> Result<String> {
            get(k)
                .filter(|v| !v.trim().is_empty())
                .with_context(|| format!("{k} is not set"))
        };
        let token = required("VLLM_LICENSE_TOKEN")?;
        let base_url = required("CAREBUS_LLM_BASE_URL")?;
        let model_id = required("CAREBUS_MODEL")?;
        let service_actor = crate::identity::parse_service_actor(
            get(crate::identity::SERVICE_ACTOR_ENV).as_deref(),
        )?;
        Self::with_service_actor(token, base_url, model_id, service_actor)
    }

    /// The platform model at `base_url` (its calls carry [`EFFECTIVE_TENANT_HEADER`], `X-App-Id` and
    /// `X-Project-Id` inside [`with_effective_tenant`]), without an `X-Actor-Id`.
    pub fn new(token: String, base_url: String, model_id: String) -> Result<Self> {
        Self::with_service_actor(token, base_url, model_id, None)
    }

    /// [`RigQualifier::new`] whose calls inside [`with_effective_tenant`] also carry `X-Actor-Id` = `service_actor`.
    pub fn with_service_actor(
        token: String,
        base_url: String,
        model_id: String,
        service_actor: Option<uuid::Uuid>,
    ) -> Result<Self> {
        let http = rig_reqwest::reqwest::Client::builder()
            .timeout(LLM_TIMEOUT)
            .build()
            .context("building the HTTP client")?;
        // The platform model: its calls carry the end tenant and care-bus' identity (EffectiveTenantHeader).
        let http = DynHttpClient::new(rig_reqwest::ReqwestClient::from(http))
            .with_middleware(EffectiveTenantHeader { service_actor });
        Ok(Self::build(token, base_url, model_id, http))
    }

    /// Over a caller-built HTTP client (carebus-api: a tenant's provider, no redirects, its host checked and
    /// pinned). The caller sets the timeout ([`LLM_TIMEOUT`]). A tenant's own provider: no
    /// [`EFFECTIVE_TENANT_HEADER`] and none of care-bus' identity headers.
    pub fn with_client(
        token: String,
        base_url: String,
        model_id: String,
        http: rig_reqwest::reqwest::Client,
    ) -> Self {
        Self::build(
            token,
            base_url,
            model_id,
            DynHttpClient::new(rig_reqwest::ReqwestClient::from(http)),
        )
    }

    fn build(token: String, base_url: String, model_id: String, http: DynHttpClient) -> Self {
        let model = OpenAIConfig::new(token)
            .with_base_url(base_url)
            .connect(http)
            .chat(model_id.clone());
        // `from_agent_builder` REPLACES the agent's preamble with the extractor's fixed one, so the intake
        // rules must be appended: `.preamble(PREAMBLE)` here would be silently discarded.
        let extractor =
            ExtractorBuilder::from_agent_builder(AgentBuilder::new(model).max_tokens(MAX_TOKENS))
                .append_preamble(PREAMBLE)
                .retries(LLM_RETRIES as usize)
                .build();
        Self {
            extractor,
            model_id,
            budget: None,
        }
    }

    /// Apply [`PromptBudget`] to every turn prompt. Only the platform qualifier does; a tenant's own
    /// provider and the email daemon keep the unbudgeted prompt.
    pub fn with_budget(mut self, budget: PromptBudget) -> Self {
        self.budget = Some(budget);
        self
    }
}

impl Qualifier for RigQualifier {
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
        let started = std::time::Instant::now();
        let run = self
            .extractor
            .extract(prompt)
            .await
            .map_err(|e| anyhow::anyhow!("extraction failed: {e}"))?;
        record_llm_usage(LlmUsage {
            provider: LLM_PROVIDER.into(),
            model: self.model_id.clone(),
            input_tokens: run.usage.input_tokens.unwrap_or(0),
            output_tokens: run.usage.output_tokens.unwrap_or(0),
            calls: run.completion_calls.len() as u64,
            latency_ms: started.elapsed().as_millis() as u64,
        });
        // The model fills unknown fields with "" or null; `Slots` drops both, a blank is not a value.
        Ok(run.output)
    }
}

#[derive(Debug, PartialEq)]
pub enum Turn {
    /// Not qualified yet: ask the customer this.
    Ask(String),
    /// Published to the customer bus.
    Published(String),
    /// No request type recognised.
    Unclear(String),
    /// Qualified, but a request gate stopped it (handoff/block, spec 2026-10-18 §3): not published; the customer
    /// reads this text.
    Gated(String),
}

/// One composed reply, with the optional A2UI surface the agent emits beside its text.
#[derive(Clone, Debug, PartialEq)]
pub struct ComposedReply {
    pub case_id: String,
    pub text: String,
    pub ui: Option<Vec<Value>>,
}

/// The surface a composed reply carries: none when the response gate stopped it.
fn ui_for(res: &Resolution, stopped: bool, language: &str) -> Option<Vec<Value>> {
    if stopped {
        return None;
    }
    crate::a2ui::for_resolution(res, language)
}

pub struct Interaction<Q: Qualifier> {
    bus: Bus,
    qualifier: Q,
    pub start: StartData,
    /// The scope's context spaces: the request types a message can qualify as, their fields, and the customer
    /// streams (one per area) requests are published to and replies read from.
    spaces: SpaceCatalog,
    /// The request point (carebus-api's turn); `None`: every qualified request is published.
    request_gate: Option<Arc<dyn RequestGate>>,
    /// The response point through carebus-api (the daemon); `None`: replies are sent as composed.
    gates: Option<GateClient>,
    /// Where this agent reads the language of its fixed replies (job, then tenant); English when unset.
    language: Arc<dyn LanguageSource>,
    /// The job's own preamble (its configured instructions), sent with every qualifier prompt.
    job_preamble: Option<String>,
}

impl<Q: Qualifier> Interaction<Q> {
    pub fn new(bus: Bus, qualifier: Q) -> Self {
        Self {
            bus,
            qualifier,
            start: StartData::default(),
            spaces: SpaceCatalog::bootstrap(),
            request_gate: None,
            gates: None,
            language: Arc::new(FixedLanguage::new(language::DEFAULT)),
            job_preamble: None,
        }
    }

    /// Run `gate` on every inbound turn before it is answered (and before a completed request is published).
    pub fn with_request_gate(mut self, gate: Arc<dyn RequestGate>) -> Self {
        self.request_gate = Some(gate);
        self
    }

    /// Gate every composed reply (point `response`) through carebus-api; `None` leaves replies ungated.
    pub fn with_gates(mut self, gates: Option<GateClient>) -> Self {
        self.gates = gates;
        self
    }

    /// Read the fixed replies' language from `language` (the daemon's carebus-api client).
    pub fn with_language_source(mut self, language: Arc<dyn LanguageSource>) -> Self {
        self.language = language;
        self
    }

    /// Write every fixed reply in `code` (normalised leniently; an unknown code is English).
    pub fn with_language(mut self, code: impl Into<String>) -> Self {
        self.language = Arc::new(FixedLanguage::new(code));
        self
    }

    /// Qualify against these context spaces (the scope's) instead of the bootstrap job's.
    pub fn with_spaces(mut self, spaces: SpaceCatalog) -> Self {
        self.spaces = spaces;
        self
    }

    /// Send this job's own preamble with every qualifier prompt.
    pub fn with_job_preamble(mut self, preamble: impl Into<String>) -> Self {
        self.job_preamble = Some(preamble.into());
        self
    }

    pub fn spaces(&self) -> &SpaceCatalog {
        &self.spaces
    }

    pub fn bus(&self) -> &Bus {
        &self.bus
    }

    pub async fn handle(&self, draft: &mut Option<Draft>, text: &str) -> Result<Turn> {
        // Once per turn: every fixed string this turn composes reads in the job's language.
        let language = self.language.language(self.bus.scope().cloned()).await;
        let mut ex = self
            .qualifier
            .extract_with(
                text,
                draft.as_ref(),
                &self.start,
                &self.spaces,
                self.job_preamble.as_deref(),
            )
            .await?;
        unwrap_nested_slots(&mut ex.slots);
        // Only a request type of this job's context spaces counts; anything else is no request type.
        let named: Option<RequestType> = ex
            .request_type
            .as_deref()
            .and_then(|rt| self.spaces.by_request_type(rt))
            .and_then(|s| RequestType::new(s.request_type.as_str()).ok());
        let keep =
            matches!(&*draft, Some(d) if named.as_ref().is_none_or(|rt| *rt == d.request_type));
        // Where this turn stands: `answer` when it is not ready (unclear, or a field is missing), else the context
        // space of the request it completes. The request gate sees every turn before any answer goes out.
        let mut answer: Option<Turn> = None;
        let mut ready: Option<&ContextSpace> = None;
        if !keep {
            match named {
                None => answer = Some(Turn::Unclear(self.unclear_in(&language))),
                Some(rt) => {
                    *draft = Some(Draft {
                        request_type: rt,
                        slots: Slots::default(),
                        utterance: text.into(),
                        awaiting: None,
                    })
                }
            }
        }
        if answer.is_none() {
            let d = draft.as_mut().context("draft exists")?;
            d.slots.merge(ex.slots);
            match self.spaces.space_of(&d.request_type) {
                None => {
                    // A stored draft whose context space the job no longer has (a release removed it): start over.
                    *draft = None;
                    answer = Some(Turn::Unclear(self.unclear_in(&language)));
                }
                Some(space) => {
                    echo_awaited(d, text);
                    fill_question(&space.required, &mut d.slots, text);
                    normalize_lead_slots(&mut d.slots);
                    if let Some(first) = d.slots.missing(&space.required).first() {
                        d.awaiting = Some((*first).to_string());
                        answer = Some(Turn::Ask(self.question_in(first, &language)));
                    } else {
                        ready = Some(space);
                    }
                }
            }
        }
        let mut req: Option<QualifiedRequest> = match (ready, draft.as_ref()) {
            (Some(space), Some(d)) => Some(QualifiedRequest {
                case_id: format!("CASE-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]),
                customer_id: self.start.customer["customer_id"]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
                request_type: d.request_type.clone(),
                area: space.area.clone(),
                context_space: space.key.clone(),
                slots: d.slots.clone(),
                utterance: d.utterance.clone(),
                gates: None,
            }),
            _ => None,
        };
        if let Some(gate) = &self.request_gate {
            match gate.check(text, draft.as_ref(), req.as_ref()).await {
                RequestDecision::Pass => {}
                // Attached only to a request this turn publishes.
                RequestDecision::Annotate(answers) => {
                    if let Some(r) = req.as_mut() {
                        r.gates = Some(answers);
                    }
                }
                RequestDecision::Stop(message) => {
                    // Handed off or blocked: this request is done, the next message starts a new one.
                    *draft = None;
                    return Ok(Turn::Gated(message));
                }
            }
        }
        let (Some(space), Some(req)) = (ready, req) else {
            return answer.context("a turn that publishes nothing has an answer");
        };
        self.publish_qualified(space, &req).await?;
        *draft = None;
        Ok(Turn::Published(req.case_id))
    }

    async fn publish_qualified(&self, space: &ContextSpace, req: &QualifiedRequest) -> Result<()> {
        let env = Envelope::new(
            &space.topic(REQUEST_QUALIFIED),
            "interaction",
            &req.case_id,
            req,
        )?;
        self.bus
            .publish(&self.bus.streams.customer(&space.area), &env)
            .await?;
        Ok(())
    }

    /// What the customer reads when no request type of this job was recognised, in `language`.
    fn unclear_in(&self, language: &str) -> String {
        let catalog = messages::catalog(language);
        let names: Vec<String> = self
            .spaces
            .spaces()
            .iter()
            .map(|s| s.request_type.replace('_', " "))
            .collect();
        let bootstrap = names.len() == BUILT_IN.len()
            && BUILT_IN
                .iter()
                .all(|b| self.spaces.by_request_type(b).is_some());
        if names.is_empty() {
            catalog.unclear_empty.into()
        } else if bootstrap {
            catalog.unclear_bootstrap.into()
        } else {
            let names = names.join(", ");
            messages::fill(catalog.unclear_named, &[("names", names.as_str())])
        }
    }

    /// [`Self::unclear_in`] in English: the reference text the other languages translate.
    #[allow(dead_code)] // kept for the English unit tests; every turn goes through `unclear_in`
    fn unclear(&self) -> String {
        self.unclear_in(language::DEFAULT)
    }

    /// The question for `slot`, in `language`.
    fn question_in(&self, slot: &str, language: &str) -> String {
        let catalog = messages::catalog(language);
        match slot {
            "order_id" => {
                let items: Vec<String> = self
                    .start
                    .orders
                    .iter()
                    .map(|o| {
                        format!(
                            "{} ({})",
                            o["item"].as_str().unwrap_or("?"),
                            o["order_id"].as_str().unwrap_or("?")
                        )
                    })
                    .collect();
                let items = items.join(" and ");
                messages::fill(catalog.ask_order, &[("items", items.as_str())])
            }
            "reason" => catalog.ask_reason.into(),
            "defect" => catalog.ask_defect.into(),
            "error_type" => catalog.ask_error_type.into(),
            "question" => catalog.ask_question.into(),
            other => {
                let field = other.replace('_', " ");
                messages::fill(catalog.ask_other, &[("field", field.as_str())])
            }
        }
    }

    /// [`Self::question_in`] in English: the reference text the other languages translate.
    #[allow(dead_code)] // kept for the English unit tests; every turn goes through `question_in`
    fn question(&self, slot: &str) -> String {
        self.question_in(slot, language::DEFAULT)
    }

    /// Consume resolutions and hand each composed reply to `reply` once per case.
    pub async fn run_replies<F>(self: Arc<Self>, consumer: &str, reply: F) -> Result<()>
    where
        F: Fn(ComposedReply) + Send + Sync + 'static,
    {
        let reply = Arc::new(reply);
        let me = self.clone();
        let streams: Vec<String> = self
            .spaces
            .areas()
            .iter()
            .map(|a| self.bus.streams.customer(a))
            .collect();
        self.bus
            .consume_all(
                streams,
                GROUP,
                consumer,
                ConsumeOptions::default(),
                move |env| {
                    let (me, reply) = (me.clone(), reply.clone());
                    async move {
                        if env.event() != Some(REQUEST_RESOLVED) {
                            return Ok(());
                        }
                        let res: Resolution = env.payload_as()?;
                        let language = me.language.language(me.bus.scope().cloned()).await;
                        // Gated before the reply is claimed, so a redelivery reuses the stored verdict.
                        let (text, stopped) = me.gated_reply(&res, &language).await?;
                        let ui = ui_for(&res, stopped, &language);
                        let first = me
                            .bus
                            .conn()
                            .set_nx::<_, _, bool>(
                                me.bus.streams.key(&format!("replied:{}", res.case_id)),
                                1,
                            )
                            .await?;
                        if first {
                            reply(ComposedReply {
                                case_id: res.case_id.clone(),
                                text,
                                ui,
                            });
                        }
                        Ok(())
                    }
                },
            )
            .await
    }
}

impl<Q: Qualifier> Interaction<Q> {
    /// The composed reply after the response gate: replaced by the gate's handoff text when it fired or failed
    /// closed. The first verdict carebus-api returns per case is stored (`gate:{case}`, 24 h) and every redelivery
    /// reuses it. A transport error to carebus-api counts as failed closed for this delivery only (whether the
    /// point has fail-closed questions is unknown then, and the response gate is a safety gate); it is not stored.
    async fn gated_reply(&self, res: &Resolution, language: &str) -> Result<(String, bool)> {
        let reply = compose_reply_in(res, language);
        let (Some(gates), Some(scope)) = (&self.gates, self.bus.scope()) else {
            return Ok((reply, false));
        };
        let key = self.bus.streams.key(&format!("gate:{}", res.case_id));
        let mut c = self.bus.conn();
        let stored: Option<String> = c.get(&key).await?;
        let verdict = match stored.and_then(|s| serde_json::from_str::<Verdict>(&s).ok()) {
            Some(v) => v,
            None => {
                let state = response_state(res);
                let v = match gates
                    .evaluate(scope, "response", &state, Some(&res.case_id), None)
                    .await
                {
                    Ok(v) => v,
                    Err(e) => {
                        // Not stored: a transport error is not carebus-api's verdict, so a redelivery asks again.
                        // This delivery still fails closed.
                        tracing::warn!(case = %res.case_id, error = %format!("{e:#}"), "response gate unreachable; failing closed");
                        return Ok((
                            Verdict::failed_closed("carebus-api unreachable").text_in(language),
                            true,
                        ));
                    }
                };
                // First verdict wins: a concurrent delivery that stored one already decides for both.
                let prev: Option<String> = redis::cmd("SET")
                    .arg(&key)
                    .arg(serde_json::to_string(&v)?)
                    .arg("NX")
                    .arg("GET")
                    .arg("EX")
                    .arg(86_400)
                    .query_async(&mut c)
                    .await?;
                prev.and_then(|p| serde_json::from_str(&p).ok())
                    .unwrap_or(v)
            }
        };
        Ok(if verdict.stops() {
            (verdict.text_in(language), true)
        } else {
            (reply, false)
        })
    }
}

/// A model answer's own newline escapes, as real newlines.
///
/// The reply channel is plain text: the web widget writes it with `textContent` and escapes real line endings for
/// SSE. An answer that arrives with the two characters `\` `n` in it therefore reaches the visitor as those two
/// characters — measured on the website FAQ (2026-11-27), where the URL under an otherwise clean paragraph showed
/// as `\n\nhttps://…`. Only model answers pass through here; a stored fact is never rewritten.
fn unescaped_newlines(text: &str) -> String {
    text.replace("\\r\\n", "\n")
        .replace("\\n", "\n")
        .replace("\\r", "\n")
}

/// One pass of [`without_citation_markers`]: scan the text and drop every citation marker this
/// pass encounters.
///
/// The answer stage's rules ask the model to cite the source of every statement, and the ids the
/// answer stands on are kept in the case facts. The visitor has no source list to follow a marker
/// to, so a marker left in the reply is a promise the UI cannot keep. ONLY numbers this answer
/// actually cites are removed: with a finite bound `max`, a `[5]` on a four-source answer, or
/// `[2026]`, is the prose's own bracket and stays; the unnumbered-source branch of `compose_reply`
/// passes `usize::MAX`, so no bare numeric marker survives there. Both shapes the models actually
/// produce count — a run
/// (`[1][2][3][4]`) and the comma list (`[1, 2]`, measured from Gemma 4 on the answer prompt
/// 2026-11-27). The space that separated a marker from its neighbours goes with it, so no sentence
/// ends up with a double space or two words fused.
fn strip_once(text: &str, max: usize) -> String {
    let cited = |inner: &str| {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        !parts.is_empty()
            && parts.iter().all(|p| {
                !p.starts_with('+') && p.parse::<usize>().is_ok_and(|n| (1..=max).contains(&n))
            })
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let marker = after.find(']').filter(|close| cited(&after[..*close]));
        match marker {
            Some(close) => {
                // The marker goes with the space BEFORE it and keeps the space after: "source [1, 2] and"
                // reads "source and", "channels [1]." never becomes "channels .", and `[1][2]` collapses to
                // nothing. Dropping BOTH spaces (or neither) fuses words or leaves one before punctuation.
                if out.ends_with(' ') {
                    out.pop();
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    // `trim`, not `trim_end`: a marker at the very start takes the space after it with it
    // ("[1] Leads" → "Leads"), which is the same rule as everywhere else — no sentence begins with a space.
    out.trim().to_string()
}

/// The answer without the citation markers `[1]`..`[max]`, at a fixpoint.
///
/// One pass is not idempotent on adjacent brackets: `[[1]2]` keeps the outer `[`, removes the
/// inner `[1]`, and the pieces join into a NEW marker `[2]` that the visitor cannot resolve. The
/// pass therefore repeats until it changes nothing. Every changing pass deletes at least one
/// character and never adds one, so the text strictly shortens and the loop terminates; the Lean
/// model's `strip_idempotent` theorem proves the result is a fixpoint for every input.
fn without_citation_markers(text: &str, max: usize) -> String {
    let mut current = text.to_string();
    loop {
        let next = strip_once(&current, max);
        if next == current {
            return next;
        }
        current = next;
    }
}

/// Whether `url` already appears in `haystack` as a whole link — preceded by the start, whitespace
/// or `(`, and followed by the end, whitespace or punctuation. A bare `contains` would treat
/// `https://x/a` as present in `https://x/ab` and drop the link from a different source.
fn contains_url(haystack: &str, url: &str) -> bool {
    let mut from = 0;
    while let Some(i) = haystack[from..].find(url) {
        let start = from + i;
        let end = start + url.len();
        let before = start == 0
            || haystack[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_whitespace() || c == '(');
        let after = end == haystack.len()
            || haystack[end..].chars().next().is_some_and(|c| {
                c.is_whitespace()
                    || matches!(c, ')' | '.' | ',' | ';' | ':' | '!' | '?' | '"' | '\'')
            });
        if before && after {
            return true;
        }
        // Resume after the occurrence: `start + 1` could land inside a multi-byte character.
        from = end;
    }
    false
}

/// One pass of [`with_source_urls`]: scan the text and replace every citation marker this pass
/// encounters with the URL of the source it names.
///
/// The visitor's reply has no numbered source list to follow a marker to, so the document's URL is
/// the only useful form of a citation there; the case facts keep the markers and their citation
/// ids untouched (the audit trail). A number the sources do not map to an absolute URL — a file
/// source, an ambiguous number — is dropped, and a marker whose every part resolves to nothing
/// disappears exactly as [`strip_once`] removes it. With a finite bound `max`, a bracket outside
/// `1..=max`, or one that is not a comma list of numbers (`[2026]`, `[x]`, `[+1]`), is prose and
/// stays; the unnumbered-source branch of `compose_reply` passes `usize::MAX` (the Lean model's
/// `maxMarkerBound`), so there every bracket naming a positive number — `[2026]` included — is a
/// marker and is replaced or removed (`[x]` and `[+1]` still stay, as they do for any bound).
///
/// The URLs take the marker's place as ` (url1 url2)` — the space BEFORE the marker goes, the one
/// after it stays (matching strata_rag's rewrite) — and a URL already in the text, or already
/// written by an earlier marker, is not written twice.
fn source_urls_once(
    text: &str,
    max: usize,
    urls: &HashMap<usize, String>,
    written: &mut Vec<String>,
) -> String {
    // The marker's inner text as citation numbers: every comma part an integer in `1..=max`, none
    // with a leading `+` (the Lean model's rule, shared with `strip_once`).
    let cited = |inner: &str| -> Option<Vec<usize>> {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.is_empty() {
            return None;
        }
        let mut numbers = Vec::with_capacity(parts.len());
        for part in parts {
            if part.starts_with('+') {
                return None;
            }
            let n = part.parse::<usize>().ok()?;
            if !(1..=max).contains(&n) {
                return None;
            }
            numbers.push(n);
        }
        Some(numbers)
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let marker = after
            .find(']')
            .and_then(|close| cited(&after[..close]).map(|numbers| (close, numbers)));
        match marker {
            Some((close, numbers)) => {
                let mut chosen: Vec<&str> = Vec::new();
                for n in numbers {
                    let Some(url) = urls.get(&n) else { continue };
                    if written.contains(url) || contains_url(text, url) {
                        continue;
                    }
                    written.push(url.clone());
                    chosen.push(url);
                }
                // The marker goes with the space BEFORE it (as in `strip_once`): "source [1] and"
                // reads "source (url) and", and a marker with nothing to show reads "source and".
                if out.ends_with(' ') {
                    out.pop();
                }
                // A `[` immediately before the marker was opened for prose that this marker was
                // part of (`[[1]2]`); once the marker resolves, the stray opener would reach the
                // visitor, so it goes with it.
                if out.ends_with('[') {
                    out.pop();
                }
                if !chosen.is_empty() {
                    let after_space = out.chars().next_back().is_some_and(char::is_whitespace);
                    if !out.is_empty() && !after_space && !out.ends_with('(') {
                        out.push(' ');
                    }
                    out.push('(');
                    out.push_str(&chosen.join(" "));
                    out.push(')');
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// The answer with every citation marker replaced by the URL of the document it cites, at a
/// fixpoint.
///
/// The scan repeats for the same reason [`without_citation_markers`] repeats: removing an inner
/// marker can join `[[1]2]` into a new `[2]` that names a different source. Each changing pass
/// removes one `[` and no URL written here contains a bracket (the map refuses those), so the text
/// cannot grow a new marker and the loop terminates.
fn with_source_urls(text: &str, max: usize, urls: &HashMap<usize, String>) -> String {
    let mut written = Vec::new();
    let mut current = text.to_string();
    loop {
        let next = source_urls_once(&current, max, urls, &mut written);
        if next == current {
            return next;
        }
        current = next;
    }
}

/// The source's prompt number, when it carries a positive numeric `number`.
fn source_prompt_number(source: &Value) -> Option<usize> {
    source
        .get("number")
        .and_then(Value::as_u64)
        .filter(|n| *n > 0)
        .map(|n| n as usize)
}

/// The number → absolute URL map a visitor's citation is resolved through.
///
/// `number` is strata's own prompt number, so only a source that carries a positive numeric one
/// is mapped. Position in `sources` is never used as a number: a filtered `sources[]` (the
/// `documents` branch emits only cited documents) drops uncited documents, so its positions are
/// not prompt numbers and a positional map would attribute a marker to the wrong article. An
/// unnumbered source is never mapped: when the source list is non-empty and contains ANY source
/// without a positive numeric `number` (null, 0, negative, string or absent), the caller strips
/// with an unbounded bound so no bare marker survives — even the positive numeric entries still
/// map their URLs. A duplicate number is ambiguous and gets no entry — detected across every
/// source carrying that positive numeric number, whether or not its `source` is a usable http(s)
/// URL (a file source and a link source with the same number do not let the link win). Only an
/// absolute http(s) `source` is a link — a file's name is not.
fn source_urls_by_number(sources: &[Value], max: usize) -> HashMap<usize, String> {
    let mut out: HashMap<usize, String> = HashMap::new();
    let mut seen: Vec<usize> = Vec::new();
    for source in sources.iter() {
        let Some(number) = source_prompt_number(source) else {
            continue;
        };
        // Ambiguity is a property of the number alone: detect a duplicate before the URL checks,
        // so a source with a non-http(s) `source` still makes the number ambiguous.
        if seen.contains(&number) {
            out.remove(&number);
            continue;
        }
        seen.push(number);
        if !(1..=max).contains(&number) {
            continue;
        }
        let Some(url) = source.get("source").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if !(url.starts_with("http://") || url.starts_with("https://"))
            || url.contains('[')
            || url.contains(']')
        {
            continue;
        }
        out.insert(number, url.to_string());
    }
    out
}

/// Template replies in English, the default language. A rig agent can phrase these instead; the
/// facts stay the same.
pub fn compose_reply(r: &Resolution) -> String {
    compose_reply_in(r, language::DEFAULT)
}

/// [`compose_reply`] in `language`: the same facts through the fixed templates of [`crate::messages`].
pub fn compose_reply_in(r: &Resolution, language: &str) -> String {
    let c = messages::catalog(language);
    let f = &r.facts;
    let s = |obj: &str, k: &str| {
        f.get(obj)
            .and_then(|o| o.get(k))
            .map(|v| {
                v.as_str()
                    .map(String::from)
                    .unwrap_or_else(|| v.to_string())
            })
            .unwrap_or_default()
    };
    match r.outcome {
        Outcome::Failed => messages::fill(
            c.failed,
            &[("reason", r.reason.as_deref().unwrap_or("unknown error"))],
        ),
        Outcome::NotEligible => r
            .reason
            .clone()
            .unwrap_or_else(|| c.not_eligible.to_string()),
        Outcome::Completed => match r.request_type.as_str() {
            "delivery_status" if s("shipment", "status") == "delivered" => {
                let (item, date) = (s("order", "item"), s("shipment", "delivered_at"));
                messages::fill(
                    c.delivered,
                    &[("item", item.as_str()), ("date", date.as_str())],
                )
            }
            "delivery_status" => {
                let (item, carrier, event, eta) = (
                    s("order", "item"),
                    s("shipment", "carrier"),
                    s("shipment", "last_event"),
                    s("shipment", "eta"),
                );
                messages::fill(
                    c.in_transit,
                    &[
                        ("item", item.as_str()),
                        ("carrier", carrier.as_str()),
                        ("event", event.as_str()),
                        ("eta", eta.as_str()),
                    ],
                )
            }
            "return" => {
                let (rma, item, carrier) =
                    (s("rma", "rma_id"), s("order", "item"), s("rma", "carrier"));
                messages::fill(
                    c.return_approved,
                    &[
                        ("rma", rma.as_str()),
                        ("item", item.as_str()),
                        ("carrier", carrier.as_str()),
                    ],
                )
            }
            "warranty_claim" => {
                let (claim, item, next_step) = (
                    s("claim", "claim_id"),
                    s("order", "item"),
                    s("claim", "next_step"),
                );
                messages::fill(
                    c.warranty_claim,
                    &[
                        ("claim", claim.as_str()),
                        ("item", item.as_str()),
                        ("next_step", next_step.as_str()),
                    ],
                )
            }
            "payment_error" => {
                let (payment, refund, amount, eta) = (
                    s("rules", "refund_payment_id"),
                    s("refund", "refund_id"),
                    s("refund", "amount"),
                    s("refund", "eta"),
                );
                messages::fill(
                    c.payment_error,
                    &[
                        ("payment", payment.as_str()),
                        ("refund", refund.as_str()),
                        ("amount", amount.as_str()),
                        ("eta", eta.as_str()),
                    ],
                )
            }
            // faq_ask returns `{answer, citations, sources, timings_ms}`. Only an answer
            // that cites at least one source is grounded; anything else escalates. The stored
            // answer keeps its markers and ids (the audit trail); the visitor's text carries each
            // citation's source URL where the source has one, and no marker otherwise.
            "faq" => {
                let faq = f.get("faq");
                let cited = faq
                    .and_then(|x| x["citations"].as_array())
                    .map_or(0, Vec::len);
                let sources: &[Value] = faq
                    .and_then(|x| x["sources"].as_array())
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                // The sources' own numbering bounds what can be a citation. `cited` is a DEDUPED
                // count, not that bound: an answer citing [1] and [5] over five sources has two
                // citations, and bounding by the count left `[5]` in the visitor's text (measured
                // live 2026-11-27). Per-document sources carry their prompt `number`; a list with
                // no positive numeric number is NOT numbered 1..n by position: a filtered
                // `sources[]` emits only cited documents, so position is not the prompt number and
                // `sources.len()` is the cited count, not the prompt count.
                //
                // Policy for a source list that is not fully numbered (non-empty, with any source
                // lacking a positive numeric `number` — null, 0, negative, string or absent): map
                // only the positive numeric sources (see `source_urls_by_number`) and strip with
                // an unbounded marker bound. Every numeric marker in a cited answer is then
                // treated as a citation rather than prose, so the visitor never reads a bare `[n]`
                // with no target (e.g. [1] over [{number:1},{number:null}] with "Throughput [1]
                // and margin [2]."). An all-numbered list bounds by its highest number; an empty
                // source list keeps the deduped count.
                let numbers: Vec<usize> = sources.iter().filter_map(source_prompt_number).collect();
                let bound = if numbers.len() < sources.len() {
                    usize::MAX
                } else {
                    numbers.into_iter().max().unwrap_or(cited)
                };
                let urls = source_urls_by_number(sources, bound);
                let answer = faq
                    .and_then(|x| x["answer"].as_str())
                    .map(str::trim)
                    .filter(|a| !a.is_empty());
                match answer {
                    Some(a) if cited > 0 => without_citation_markers(
                        &with_source_urls(&unescaped_newlines(a), bound, &urls),
                        bound,
                    ),
                    _ => c.faq_fallback.into(),
                }
            }
            // The website actions. The step's `as` name is the request type, so the tool's
            // result is read from `f[<request_type>]`.
            "ebook" => {
                let (email, edition) = (s("ebook", "email"), s("ebook", "edition"));
                match s("ebook", "status").as_str() {
                    "sent" => {
                        let mut text = messages::fill(
                            c.ebook_sent,
                            &[("edition", edition.as_str()), ("email", email.as_str())],
                        );
                        let link = s("ebook", "link");
                        if !link.is_empty() {
                            text.push('\n');
                            text.push_str(&link);
                        }
                        text
                    }
                    "waitlist" => messages::fill(
                        c.ebook_waitlist,
                        &[("edition", edition.as_str()), ("email", email.as_str())],
                    ),
                    _ => c.ebook_failed.into(),
                }
            }
            "early_access" => {
                let (product, email) = (s("early_access", "product"), s("early_access", "email"));
                match s("early_access", "status").as_str() {
                    "proposed" => {
                        let summary = s("early_access", "summary");
                        if summary.is_empty() {
                            messages::fill(
                                c.early_proposed,
                                &[("product", product.as_str()), ("email", email.as_str())],
                            )
                        } else {
                            messages::fill(
                                c.early_summary_confirm,
                                &[("summary", summary.as_str())],
                            )
                        }
                    }
                    "filed" => messages::fill(
                        c.early_filed,
                        &[("product", product.as_str()), ("email", email.as_str())],
                    ),
                    _ => c.early_failed.into(),
                }
            }
            "handover" => c.handover.into(),
            // A request type of a context space added in a release: no template, a plain confirmation.
            other => {
                let request = other.replace('_', " ");
                messages::fill(c.generic_done, &[("request", request.as_str())])
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_hints_name_every_edition_language_and_the_given_email() {
        assert_eq!(
            field_hint("email"),
            "Only the email address, exactly as given (e.g. ada@example.com); never a whole sentence."
        );
        for field in ["name", "company"] {
            assert!(
                field_hint(field).ends_with("never a whole sentence."),
                "{field}: {}",
                field_hint(field)
            );
        }
        let hint = field_hint("language");
        for code in crate::language::codes() {
            assert!(hint.contains(code), "{code} missing from {hint}");
        }
    }

    #[test]
    fn rig_qualifier_requires_explicit_endpoint_and_model_without_defaults() {
        let check = |token: Option<&str>, base: Option<&str>, model: Option<&str>| {
            let get = |k: &str| match k {
                "VLLM_LICENSE_TOKEN" => token.map(str::to_string),
                "CAREBUS_LLM_BASE_URL" => base.map(str::to_string),
                "CAREBUS_MODEL" => model.map(str::to_string),
                _ => None,
            };
            RigQualifier::from_vars(get).err().map(|e| e.to_string())
        };
        let err = check(Some("tok"), None, Some("m")).expect("base is required");
        assert!(err.contains("CAREBUS_LLM_BASE_URL"), "{err}");
        let err = check(Some("tok"), Some("https://api.example"), None).expect("model is required");
        assert!(err.contains("CAREBUS_MODEL"), "{err}");
        let err = check(None, Some("https://api.example"), Some("m")).expect("token is required");
        assert!(err.contains("VLLM_LICENSE_TOKEN"), "{err}");
        let err = check(Some("tok"), Some("  "), Some("m")).expect("blank base is unset");
        assert!(err.contains("CAREBUS_LLM_BASE_URL"), "{err}");
    }

    #[tokio::test]
    async fn metered_collects_what_the_calls_inside_it_record() {
        // outside a `metered` call recording is a silent no-op
        record_llm_usage(LlmUsage::default());
        let u = LlmUsage {
            provider: LLM_PROVIDER.into(),
            model: "local-llm".into(),
            input_tokens: 812,
            output_tokens: 64,
            calls: 1,
            latency_ms: 5,
        };
        let recorded = u.clone();
        let (out, got) = metered(async move {
            record_llm_usage(recorded);
            7
        })
        .await;
        assert_eq!(out, 7);
        assert_eq!(got, vec![u]);
        let (_, none) = metered(async {}).await;
        assert!(none.is_empty());
    }

    async fn effective_tenant_headers_as(
        service_actor: Option<uuid::Uuid>,
    ) -> http_client::HeaderMap {
        let mut h = http_client::HeaderMap::new();
        EffectiveTenantHeader { service_actor }.apply(&mut h);
        h
    }

    async fn effective_tenant_headers() -> http_client::HeaderMap {
        effective_tenant_headers_as(None).await
    }

    /// Inside the scope the middleware adds the router's caller identity next to the tenant; outside it, none.
    #[tokio::test]
    async fn the_platform_client_names_care_bus_the_project_and_the_service_actor_inside_its_scope()
    {
        let actor = uuid::Uuid::new_v4();
        let outside = effective_tenant_headers_as(Some(actor)).await;
        assert!(
            outside.is_empty(),
            "no identity outside a tenant scope: {outside:?}"
        );
        let tenant = uuid::Uuid::new_v4();
        let h = with_effective_tenant(tenant, effective_tenant_headers_as(Some(actor))).await;
        let get = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).map(str::to_owned);
        assert_eq!(get("X-App-Id").as_deref(), Some(crate::identity::APP_ID));
        assert_eq!(
            get("X-Project-Id"),
            Some(crate::identity::tenant_level_project_id(tenant).to_string())
        );
        assert_eq!(get("X-Actor-Id"), Some(actor.to_string()));
        // without a configured service actor: no X-Actor-Id, never a placeholder
        let h = with_effective_tenant(tenant, effective_tenant_headers()).await;
        assert!(h.get("X-Actor-Id").is_none());
        assert!(h.get("X-App-Id").is_some());
    }

    #[tokio::test]
    async fn the_platform_client_sends_the_effective_tenant_only_inside_its_scope() {
        // outside `with_effective_tenant`: no header
        assert!(effective_tenant().is_none());
        assert!(
            effective_tenant_headers()
                .await
                .get(EFFECTIVE_TENANT_HEADER)
                .is_none()
        );
        let tenant = uuid::Uuid::new_v4();
        let h = with_effective_tenant(tenant, effective_tenant_headers()).await;
        assert_eq!(
            h.get("X-Effective-Tenant-Id").and_then(|v| v.to_str().ok()),
            Some(tenant.to_string().as_str())
        );
        // the scope ends with its future
        assert!(effective_tenant().is_none());
    }

    /// The `request.resolved` payload of CASE-42b46a3b, captured from the FAQ bus
    /// (2026-10-16): faq_ask's real `{answer, citations, sources, timings_ms}`.
    const LIVE_FAQ_RESOLVED: &str = r#"{"case_id":"CASE-42b46a3b","request_type":"faq","outcome":"completed","reason":null,"facts":{"faq":{"answer":"The email address of Leanne Graham is Sincere@april.biz [1].","citations":["bbbbbbbb-0000-4000-8000-00000000c4a1"],"sources":[{"chunk_id":"bbbbbbbb-0000-4000-8000-00000000c4a1","document_id":"bbbbbbbb-0000-4000-8000-00000000d0c1","store_path":["e2e-2026-10-16"]}],"timings_ms":{"embed":162,"route":0,"search":169,"rerank":367,"total":792,"generate":1701}}}}"#;

    #[test]
    fn faq_reply_is_the_cited_answer_from_the_live_faq_ask_contract() {
        let r: Resolution = serde_json::from_str(LIVE_FAQ_RESOLVED).unwrap();
        assert_eq!(
            compose_reply(&r),
            "The email address of Leanne Graham is Sincere@april.biz.",
            "the marker the visitor cannot follow is gone; the sentence it sat in is not"
        );
        // The stored facts are untouched: the case record keeps the answer and its citation ids verbatim.
        assert_eq!(
            r.facts["faq"]["answer"],
            "The email address of Leanne Graham is Sincere@april.biz [1]."
        );
    }

    #[test]
    fn faq_reply_drops_only_the_markers_the_answer_actually_cites() {
        let mut r: Resolution = serde_json::from_str(LIVE_FAQ_RESOLVED).unwrap();
        r.facts["faq"] = serde_json::json!({
            "answer": "Care Bus runs in your own channels [1][2][3][4]. Prices are per seat [2]. \
                       The 2026 [5] review covers the rest.",
            "citations": ["a", "b", "c", "d"], "sources": [], "timings_ms": {}
        });
        assert_eq!(
            compose_reply(&r),
            "Care Bus runs in your own channels. Prices are per seat. The 2026 [5] review covers the rest.",
            "a run of markers collapses, and an out-of-range bracket is prose, not a citation"
        );
    }

    #[test]
    fn faq_reply_strips_a_marker_above_the_deduped_citation_count() {
        // Measured live 2026-11-27: the answer cited [1] and [5], so `citations` held two ids and
        // the old bound (its length) left `[5]` in the visitor's text over five chunk sources.
        let mut r: Resolution = serde_json::from_str(LIVE_FAQ_RESOLVED).unwrap();
        r.facts["faq"] = serde_json::json!({
            "answer": "His work includes Conveyor [1] and the open-source tools [5].",
            "citations": ["a", "e"],
            "sources": [{"chunk_id": "a"}, {"chunk_id": "b"}, {"chunk_id": "c"},
                        {"chunk_id": "d"}, {"chunk_id": "e"}],
            "timings_ms": {}
        });
        assert_eq!(
            compose_reply(&r),
            "His work includes Conveyor and the open-source tools.",
            "the count of cited ids is not the highest marker the sources can carry"
        );
        // Per-document sources carry their prompt number even when only some documents are cited.
        r.facts["faq"] = serde_json::json!({
            "answer": "Conveyor [1] and the tools [5].",
            "citations": ["a"],
            "sources": [{"chunk_id": "a", "number": 1}, {"chunk_id": "e", "number": 5}],
            "timings_ms": {}
        });
        assert_eq!(compose_reply(&r), "Conveyor and the tools.");
    }

    #[test]
    fn faq_reply_turns_the_model_newline_escapes_into_real_lines() {
        let mut r: Resolution = serde_json::from_str(LIVE_FAQ_RESOLVED).unwrap();
        r.facts["faq"] = serde_json::json!({
            "answer": "Care Bus is open source.\\n\\nhttps://github.com/nonagenticai/care-bus-agents [1]",
            "citations": ["a"], "sources": [], "timings_ms": {}
        });
        assert_eq!(
            compose_reply(&r),
            "Care Bus is open source.\n\nhttps://github.com/nonagenticai/care-bus-agents"
        );
    }

    /// A grounded FAQ resolution over the live fixture: the answer, the cited ids and the sources
    /// exactly as `faq_ask` hands them over.
    fn faq_resolution(answer: &str, cited: &[&str], sources: Value) -> Resolution {
        let mut r: Resolution = serde_json::from_str(LIVE_FAQ_RESOLVED).unwrap();
        r.facts["faq"] = serde_json::json!({
            "answer": answer, "citations": cited, "sources": sources, "timings_ms": {}
        });
        r
    }

    #[test]
    fn faq_reply_links_the_cited_article_url() {
        // The owner's report, 2026-12-07: a visitor needs the article's URL, not `[1]`. The URL is
        // in the source the answer already cites; the reply writes it where the marker stood.
        let r = faq_resolution(
            "Throughput is money the system generates [1].",
            &["a"],
            serde_json::json!([{
                "number": 1,
                "chunk_id": "a",
                "document_id": "d1",
                "source": "https://nonagentic.ai/blog/the-goal-is-throughput",
                "title": "The goal is throughput"
            }]),
        );
        assert_eq!(
            compose_reply(&r),
            "Throughput is money the system generates (https://nonagentic.ai/blog/the-goal-is-throughput)."
        );
        // The facts keep what the model wrote: the case record is the audit trail.
        assert_eq!(
            r.facts["faq"]["answer"],
            "Throughput is money the system generates [1]."
        );
    }

    #[test]
    fn faq_reply_links_a_mixed_citation_and_drops_the_file_source() {
        let r = faq_resolution(
            "Throughput [1, 2] is the measure.",
            &["a", "b"],
            serde_json::json!([
                {"number": 1, "chunk_id": "a", "source": "https://nonagentic.ai/blog/the-goal-is-throughput"},
                {"number": 2, "chunk_id": "b", "source": "annual-report-2025.pdf"}
            ]),
        );
        assert_eq!(
            compose_reply(&r),
            "Throughput (https://nonagentic.ai/blog/the-goal-is-throughput) is the measure."
        );
    }

    #[test]
    fn faq_reply_links_the_same_article_once() {
        let r = faq_resolution(
            "Throughput [1]. Profit [1].",
            &["a"],
            serde_json::json!([{"number": 1, "chunk_id": "a", "source": "https://nonagentic.ai/blog/x"}]),
        );
        assert_eq!(
            compose_reply(&r),
            "Throughput (https://nonagentic.ai/blog/x). Profit."
        );
    }

    #[test]
    fn faq_reply_keeps_a_url_the_answer_already_carries() {
        let r = faq_resolution(
            "See https://example.test/a [1].",
            &["a"],
            serde_json::json!([{"number": 1, "chunk_id": "a", "source": "https://example.test/a"}]),
        );
        assert_eq!(compose_reply(&r), "See https://example.test/a.");

        // A longer URL with the same prefix is a different source: the link is not suppressed.
        let r = faq_resolution(
            "See https://example.test/ab [1].",
            &["a"],
            serde_json::json!([{"number": 1, "chunk_id": "a", "source": "https://example.test/a"}]),
        );
        assert_eq!(
            compose_reply(&r),
            "See https://example.test/ab (https://example.test/a)."
        );
    }

    #[test]
    fn faq_reply_leaves_prose_brackets_alone() {
        let r = faq_resolution(
            "The 2026 [5] review [x] and [+1] cite [2026].",
            &["a"],
            serde_json::json!([{"number": 1, "chunk_id": "a", "source": "https://example.test/a"}]),
        );
        assert_eq!(
            compose_reply(&r),
            "The 2026 [5] review [x] and [+1] cite [2026]."
        );
    }

    #[test]
    fn faq_reply_does_not_number_a_mixed_source_list_positionally() {
        // One source carries strata's prompt number and one does not: a positional number for the
        // second would name the wrong document. The list is not fully mappable, so only the
        // numbered entry is a link and the unnumbered-source branch strips with the unbounded
        // bound: `[2]` is removed rather than left bare.
        let r = faq_resolution(
            "Throughput [1] and margin [2].",
            &["a", "b"],
            serde_json::json!([
                {"number": 1, "chunk_id": "a", "source": "https://nonagentic.ai/blog/x"},
                {"number": null, "chunk_id": "b", "source": "https://nonagentic.ai/blog/y"}
            ]),
        );
        let reply = compose_reply(&r);
        assert_eq!(
            reply,
            "Throughput (https://nonagentic.ai/blog/x) and margin."
        );
        assert!(
            !reply.contains("https://nonagentic.ai/blog/y"),
            "no positional URL: {reply}"
        );
        assert!(!reply.contains("[2]"), "no bare marker: {reply}");
    }

    #[test]
    fn faq_reply_treats_zero_negative_and_string_source_numbers_as_unnumbered() {
        // Strata prompt numbers are positive integers; 0, a negative number and a string are not.
        // Each is unnumbered: no URL is mapped and the strip bound is unbounded, so the marker
        // never reaches the visitor bare.
        for number in [
            serde_json::json!(0),
            serde_json::json!(-1),
            serde_json::json!("1"),
        ] {
            let r = faq_resolution(
                "See [1].",
                &["a"],
                serde_json::json!([{
                    "number": number,
                    "chunk_id": "a",
                    "source": "https://example.test/p1"
                }]),
            );
            let reply = compose_reply(&r);
            assert_eq!(reply, "See.", "number {number}");
            assert!(
                !reply.contains("https://"),
                "no URL for number {number}: {reply}"
            );
            assert!(
                !reply.contains("[1]"),
                "no bare marker for number {number}: {reply}"
            );
        }
    }

    #[test]
    fn faq_reply_does_not_number_unnumbered_sources_by_position() {
        // A source list without a prompt number is not numbered 1..n by position: a filtered
        // list emits only cited documents, so a positional URL would name the wrong article.
        // No URL is mapped and the markers are still stripped.
        let r = faq_resolution(
            "Throughput [1] and margin [2].",
            &["a", "b"],
            serde_json::json!([
                {"chunk_id": "a", "source": "https://nonagentic.ai/blog/x"},
                {"chunk_id": "b", "source": "annual-report-2025.pdf"}
            ]),
        );
        assert_eq!(compose_reply(&r), "Throughput and margin.");
    }

    #[test]
    fn faq_reply_treats_a_null_source_number_as_unnumbered() {
        // `detail(doc, "number")` from an older documents payload emitted `number: null`; a null
        // is no prompt number. A filtered `sources[]` may hold prompt doc #3 alone, so a
        // position-1 URL would be the wrong article, and `[3]` fell outside the old length bound
        // and reached the visitor bare.
        let r = faq_resolution(
            "See [3].",
            &["a"],
            serde_json::json!([{
                "number": null,
                "chunk_id": "a",
                "source": "https://nonagentic.ai/blog/x"
            }]),
        );
        let reply = compose_reply(&r);
        assert_eq!(reply, "See.");
        assert!(!reply.contains("https://"), "no positional URL: {reply}");
        assert!(!reply.contains("[3]"), "no bare marker: {reply}");
    }

    #[test]
    fn faq_reply_strips_markers_for_filtered_null_number_sources() {
        // A filtered `documents` sources[] carries only the cited documents: two null-number
        // entries may stand for prompt documents #2 and #5. Position must not map either URL, and
        // neither marker may survive bare (the old sources.len() bound left `[5]`).
        let r = faq_resolution(
            "Alpha [2] and omega [5].",
            &["a", "e"],
            serde_json::json!([
                {"number": null, "chunk_id": "a", "source": "https://example.test/p2"},
                {"number": null, "chunk_id": "e", "source": "https://example.test/p5"}
            ]),
        );
        let reply = compose_reply(&r);
        assert_eq!(reply, "Alpha and omega.");
        assert!(!reply.contains("https://"), "no positional URL: {reply}");
        assert!(!reply.contains("[2]"), "no bare marker: {reply}");
        assert!(!reply.contains("[5]"), "no bare marker: {reply}");
    }

    #[test]
    fn faq_reply_treats_a_duplicate_source_number_as_ambiguous() {
        let r = faq_resolution(
            "Throughput [1].",
            &["a"],
            serde_json::json!([
                {"number": 1, "chunk_id": "a", "source": "https://nonagentic.ai/blog/x"},
                {"number": 1, "chunk_id": "b", "source": "https://nonagentic.ai/blog/y"}
            ]),
        );
        assert_eq!(compose_reply(&r), "Throughput.");
    }

    #[test]
    fn faq_reply_treats_a_duplicate_number_as_ambiguous_even_with_a_non_http_source() {
        // Duplicate detection covers every source carrying the number, not only those with a
        // usable http(s) URL: a file source and a link with the same number are ambiguous in
        // either order, so the link is not substituted and the marker is stripped.
        let sources_in_orders = [
            serde_json::json!([
                {"number": 1, "chunk_id": "a", "source": "a.pdf"},
                {"number": 1, "chunk_id": "b", "source": "https://example.test/wrong"}
            ]),
            serde_json::json!([
                {"number": 1, "chunk_id": "b", "source": "https://example.test/wrong"},
                {"number": 1, "chunk_id": "a", "source": "a.pdf"}
            ]),
        ];
        for sources in sources_in_orders {
            let r = faq_resolution("Throughput [1].", &["a"], sources);
            let reply = compose_reply(&r);
            assert_eq!(reply, "Throughput.");
            assert!(!reply.contains("https://"), "no URL substituted: {reply}");
            assert!(!reply.contains("[1]"), "no bare marker: {reply}");
        }
    }

    #[test]
    fn url_substitution_terminates_on_a_rejoined_marker() {
        let urls: HashMap<usize, String> = [
            (1, "https://example.test/1".to_string()),
            (2, "https://example.test/2".to_string()),
        ]
        .into_iter()
        .collect();
        // Removing the inner marker must not join `2]` back into a citation without a URL.
        assert_eq!(
            with_source_urls("[[1]2]", 2, &urls),
            "(https://example.test/1)2]"
        );
        assert!(!with_source_urls("[[1]2]", 2, &urls).contains('['));
    }

    #[test]
    fn url_substitution_is_idempotent_exhaustively() {
        let urls: HashMap<usize, String> = [(1, "https://x/1".to_string())].into_iter().collect();
        fn visit(
            text: &mut String,
            remaining: usize,
            urls: &HashMap<usize, String>,
            checked: &mut usize,
        ) {
            let once = with_source_urls(text, 2, urls);
            assert_eq!(
                with_source_urls(&once, 2, urls),
                once,
                "url substitution is not idempotent for {text:?}"
            );
            *checked += 1;
            if remaining == 0 {
                return;
            }
            for c in ['[', ']', '1', '2', 'a', ' '] {
                text.push(c);
                visit(text, remaining - 1, urls, checked);
                text.pop();
            }
        }

        let mut checked = 0usize;
        let mut text = String::new();
        visit(&mut text, 5, &urls, &mut checked);
        assert_eq!(checked, 9_331, "every shape of length 0..=5 was checked");
    }

    #[test]
    fn citation_marker_stripping_keeps_the_words_it_sat_between() {
        assert_eq!(without_citation_markers("word[1] next", 1), "word next");
        assert_eq!(without_citation_markers("word [1] next", 1), "word next");
        assert_eq!(
            without_citation_markers("[1] Leads the sentence", 1),
            "Leads the sentence"
        );
        assert_eq!(
            without_citation_markers("no markers here", 3),
            "no markers here"
        );
        assert_eq!(
            without_citation_markers("a [x] and [[2]] b [9]", 3),
            "a [x] and [] b [9]"
        );
        // Adjacent brackets keep the outer `[` while the inner marker goes; the pieces would join
        // into a new `[2]` in one pass, so the fixpoint removes it.
        assert_eq!(without_citation_markers("[[1]2]", 2), "");
        assert_eq!(without_citation_markers("[[1]]", 2), "[]");
        assert_eq!(without_citation_markers("a[[1]2]b", 2), "ab");
    }

    #[test]
    fn citation_markers_in_the_comma_form_the_models_actually_write_are_stripped() {
        // Measured from Gemma 4 on the answer-stage prompt (2026-11-27): "… platform [1, 2]. It can … [1]."
        assert_eq!(
            without_citation_markers("Care Bus is open source [1, 2]. It looks orders up [1].", 2),
            "Care Bus is open source. It looks orders up."
        );
        // The space the marker sat between is kept once, not lost: "source [1] and" → "source and".
        assert_eq!(
            without_citation_markers("Open source [1, 2] and public [1].", 2),
            "Open source and public."
        );
        // One out-of-range number in the list makes the whole bracket prose.
        assert_eq!(
            without_citation_markers("a claim [1, 9]", 2),
            "a claim [1, 9]"
        );
    }

    #[test]
    fn a_signed_bracket_is_prose_not_a_citation() {
        // `usize::from_str` accepts a leading `+`, but the Lean model keeps `[+1]` as prose; a
        // citation part must not start with `+`, or the two sides disagree on the same text.
        assert_eq!(
            without_citation_markers("offset [+1] second", 1),
            "offset [+1] second"
        );
        assert_eq!(
            without_citation_markers("offset [1] second", 1),
            "offset second"
        );
    }

    /// The largest integer JavaScript's `Number.isSafeInteger`/`JSON.parse` range carries
    /// exactly (2^53-1). A larger source `number` rounds in JS while Rust's `as_u64` keeps the
    /// exact value, so the two models would disagree.
    const MAX_SAFE_SOURCE_NUMBER: u64 = 9_007_199_254_740_991;

    /// Reject any `faq[].sources[].number` whose raw JSON literal is not a plain non-negative
    /// decimal integer within JS's safe range. `serde_json` parses `1.0` and `1e2` as floats
    /// (`as_u64()` is None, so Rust treats them as unnumbered), while JSON.parse collapses them
    /// to 1 and 100 and `proof/run.mjs` would emit `some 1` / `some 100` — the runner validates
    /// the raw literal the same way before parsing. Non-numbers (null, string, absent) are
    /// unnumbered on both sides and stay allowed.
    fn validate_vector_source_numbers(raw: &str) -> Result<(), String> {
        let vectors: serde_json::Value =
            serde_json::from_str(raw).map_err(|e| format!("vectors parse: {e}"))?;
        let faq = vectors["faq"]
            .as_array()
            .ok_or_else(|| "the vectors have no faq array".to_string())?;
        for (vi, v) in faq.iter().enumerate() {
            let Some(sources) = v.get("sources").and_then(serde_json::Value::as_array) else {
                continue;
            };
            for (si, source) in sources.iter().enumerate() {
                let Some(number) = source.get("number") else {
                    continue;
                };
                if !number.is_number() {
                    continue;
                }
                let Some(n) = number.as_u64() else {
                    return Err(format!(
                        "faq[{vi}].sources[{si}].number {number} is not a plain decimal integer"
                    ));
                };
                if n > MAX_SAFE_SOURCE_NUMBER {
                    return Err(format!(
                        "faq[{vi}].sources[{si}].number {number} is not a plain decimal integer within {MAX_SAFE_SOURCE_NUMBER}"
                    ));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn proof_vector_source_numbers_must_be_plain_safe_integers() {
        let ok = r#"{"faq":[{"sources":[{"number":1},{"number":0},{"number":null,"chunk_id":"a"},{}]}]}"#;
        assert!(
            validate_vector_source_numbers(ok).is_ok(),
            "plain integers, zero, null and absent numbers are allowed"
        );
        // A literal `number` key outside faq[].sources[] is not a source number: both this validator and
        // proof/run.mjs's raw-literal scanner ignore it (a float there must not fail the corpus).
        let non_source =
            r#"{"meta":{"number":1.0},"faq":[{"number":2.5,"sources":[{"number":1}]}]}"#;
        assert!(
            validate_vector_source_numbers(non_source).is_ok(),
            "non-source `number` keys are outside the validator's scope"
        );
        let max = r#"{"faq":[{"sources":[{"number":9007199254740991}]}]}"#;
        assert!(
            validate_vector_source_numbers(max).is_ok(),
            "2^53-1 is the safe boundary"
        );
        for bad in [
            r#"{"faq":[{"sources":[{"number":1.0}]}]}"#,
            r#"{"faq":[{"sources":[{"number":1e2}]}]}"#,
            r#"{"faq":[{"sources":[{"number":1.5}]}]}"#,
            r#"{"faq":[{"sources":[{"number":-1}]}]}"#,
            r#"{"faq":[{"sources":[{"number":9007199254740992}]}]}"#,
            r#"{"faq":[{"sources":[{"number":9007199254740993}]}]}"#,
        ] {
            assert!(
                validate_vector_source_numbers(bad).is_err(),
                "must reject non-plain or unsafe source number literal {bad}"
            );
        }
    }

    /// The corpus is shared with the Lean proof: `proof/run.mjs` turns the same file into
    /// `theorem strip_vec_N` / `faq_vec_N` and lean4-prover decides them. A change on either side
    /// that the other does not agree with fails here or there.
    #[test]
    fn the_proof_vectors_are_what_the_code_does() {
        let raw = include_str!("../../../proof/vectors/carebus-vectors.json");
        validate_vector_source_numbers(raw)
            .expect("proof vectors carry only plain safe source numbers");
        let vectors: serde_json::Value = serde_json::from_str(raw).expect("vectors parse");

        for v in vectors["strip"].as_array().expect("strip vectors") {
            let text = v["text"].as_str().expect("text");
            let max = v["max"].as_u64().expect("max") as usize;
            let expected = v["expected"].as_str().expect("expected");
            assert_eq!(
                without_citation_markers(text, max),
                expected,
                "strip vector {text:?} (max {max})"
            );
            // The corpus's outputs are fixpoints: a second application changes nothing.
            assert_eq!(
                without_citation_markers(expected, max),
                expected,
                "strip vector {text:?} (max {max}) is not a fixpoint"
            );
        }

        for v in vectors["newlines"].as_array().expect("newlines vectors") {
            let text = v["text"].as_str().expect("text");
            assert_eq!(
                unescaped_newlines(text),
                v["expected"].as_str().expect("expected"),
                "newlines vector {text:?}"
            );
        }

        for v in vectors["faq"].as_array().expect("faq vectors") {
            let mut r: Resolution = serde_json::from_str(LIVE_FAQ_RESOLVED).unwrap();
            let facts = serde_json::json!({
                "faq": {
                    "answer": v["answer"],
                    "citations": v["citations"],
                    "sources": v["sources"],
                    "timings_ms": {},
                }
            });
            r.facts = facts.as_object().expect("facts object").clone();
            match v["kind"].as_str().expect("kind") {
                "answer" => assert_eq!(
                    compose_reply(&r),
                    v["expected"].as_str().expect("expected"),
                    "faq vector {:?}",
                    v["answer"]
                ),
                "fallback" => assert_eq!(
                    compose_reply(&r),
                    crate::messages::EN.faq_fallback,
                    "faq vector {:?} must fall back",
                    v["answer"]
                ),
                other => panic!("unknown kind {other}"),
            }
        }
    }

    /// One pass is not idempotent on adjacent brackets; the fixpoint must be. Exhaustive over a
    /// small alphabet and every length up to seven, at bounds 0-3, so a regression on any shape
    /// in that domain fails deterministically.
    #[test]
    fn citation_stripping_is_idempotent_exhaustively() {
        fn visit(text: &mut String, remaining: usize, max: usize, checked: &mut usize) {
            let once = without_citation_markers(text, max);
            assert_eq!(
                without_citation_markers(&once, max),
                once,
                "strip is not idempotent for {text:?} (max {max})"
            );
            *checked += 1;
            if remaining == 0 {
                return;
            }
            for c in ['[', ']', '1', '2', 'a', ' '] {
                text.push(c);
                visit(text, remaining - 1, max, checked);
                text.pop();
            }
        }

        let mut checked = 0usize;
        for max in [0usize, 1, 2, 3] {
            let mut text = String::new();
            visit(&mut text, 7, max, &mut checked);
        }
        assert_eq!(
            checked,
            4 * 335_923,
            "every shape of length 0..=7 was checked"
        );
    }

    #[test]
    fn faq_reply_escalates_when_the_answer_cites_no_source() {
        let mut r: Resolution = serde_json::from_str(LIVE_FAQ_RESOLVED).unwrap();
        r.facts["faq"] = serde_json::json!({
            "answer": "I do not know; the sources do not say.",
            "citations": [], "sources": [], "timings_ms": {}
        });
        assert_eq!(
            compose_reply(&r),
            crate::messages::EN.faq_fallback,
            "an uncited answer is not grounded"
        );
        r.facts["faq"] = serde_json::json!({"answer": "   ", "citations": ["x"]});
        assert_eq!(
            compose_reply(&r),
            crate::messages::EN.faq_fallback,
            "a blank answer is no answer"
        );
        r.facts.remove("faq");
        assert_eq!(compose_reply(&r), crate::messages::EN.faq_fallback);
    }

    #[tokio::test]
    async fn rules_infer_order_from_start_data_and_skip_old_orders() {
        let start = crate::test_support::demo_start_data();
        assert_eq!(
            start.orders.len(),
            2,
            "the June drill order is outside conversation-start-data"
        );
        let q = RuleQualifier;
        let cat = SpaceCatalog::bootstrap();
        let ex = q
            .extract("I think I was charged twice", None, &start, &cat)
            .await
            .unwrap();
        assert_eq!(ex.request_type.as_deref(), Some("payment_error"));
        assert_eq!(ex.slots.get("order_id"), Some("ORD-58790"));
        let ex = q
            .extract("My drill stopped working", None, &start, &cat)
            .await
            .unwrap();
        assert_eq!(ex.slots.get("order_id"), None);
        let ex = q
            .extract("I want to return my headphones", None, &start, &cat)
            .await
            .unwrap();
        assert_eq!(
            (
                ex.request_type.as_deref(),
                ex.slots.get("order_id"),
                ex.slots.get("reason")
            ),
            (Some("return"), Some("ORD-58213"), None)
        );
    }

    #[test]
    fn lead_slots_are_the_values_alone_not_the_sentence() {
        let mut slots = Slots::of(&[
            (
                "name",
                "I'm Ada Lovelace, ada.lovelace@example.com, from Analytical Engines.",
            ),
            ("email", "It's ada.lovelace@example.com."),
            ("company", "from Analytical Engines."),
        ]);
        normalize_lead_slots(&mut slots);
        assert_eq!(slots.get("name"), Some("Ada Lovelace"));
        assert_eq!(slots.get("email"), Some("ada.lovelace@example.com"));
        assert_eq!(slots.get("company"), Some("Analytical Engines"));
        // A value with nothing to clean is unchanged.
        let mut clean = Slots::of(&[
            ("name", "Ada Lovelace"),
            ("email", "ada@example.com"),
            ("company", "Analytical Engines"),
        ]);
        normalize_lead_slots(&mut clean);
        assert_eq!(clean.get("name"), Some("Ada Lovelace"));
        assert_eq!(clean.get("email"), Some("ada@example.com"));
        assert_eq!(clean.get("company"), Some("Analytical Engines"));
        // No address in the value: the email slot keeps what the visitor said.
        let mut no_mail = Slots::of(&[("email", "I would rather not say")]);
        normalize_lead_slots(&mut no_mail);
        assert_eq!(no_mail.get("email"), Some("I would rather not say"));
    }

    #[test]
    fn the_message_fills_a_missing_question_slot_but_never_overwrites_one() {
        let faq = SpaceCatalog::bootstrap()
            .by_request_type("faq")
            .expect("the bootstrap faq space")
            .required
            .clone();
        let mut slots = Slots::default();
        fill_question(&faq, &mut slots, "How long does a refund take?");
        assert_eq!(slots.get("question"), Some("How long does a refund take?"));

        let mut extracted = Slots::of(&[("question", "the model's question")]);
        fill_question(&faq, &mut extracted, "the message");
        assert_eq!(extracted.get("question"), Some("the model's question"));

        let ret = SpaceCatalog::bootstrap()
            .by_request_type("return")
            .expect("the bootstrap return space")
            .required
            .clone();
        let mut other = Slots::default();
        fill_question(&ret, &mut other, "the message");
        assert!(
            other.is_empty(),
            "only a space with a question field is filled"
        );
    }

    fn with_gift_cards() -> SpaceCatalog {
        let mut all = SpaceCatalog::bootstrap().spaces().to_vec();
        all.push(ContextSpace {
            key: "retail:vouchers:gift-cards".into(),
            area: "vouchers".into(),
            request_type: "gift_card".into(),
            required: vec!["card_number".into()],
            procedure: "return".into(),
        });
        SpaceCatalog::new(all)
    }

    #[tokio::test]
    async fn rules_recognise_a_request_type_the_job_added_and_fill_its_fields_per_question() {
        let start = crate::test_support::demo_start_data();
        let cat = with_gift_cards();
        let q = RuleQualifier;
        // "card" alone is a payment keyword; naming the job's request type wins
        let ex = q
            .extract("My gift card does not work", None, &start, &cat)
            .await
            .unwrap();
        assert_eq!(ex.request_type.as_deref(), Some("gift_card"));
        let draft = Draft {
            request_type: RequestType::new("gift_card").unwrap(),
            slots: Slots::default(),
            utterance: "My gift card does not work".into(),
            awaiting: Some("card_number".into()),
        };
        let ex = q
            .extract("GC-1234-5678", Some(&draft), &start, &cat)
            .await
            .unwrap();
        assert_eq!(ex.request_type, None);
        assert_eq!(ex.slots.get("card_number"), Some("GC-1234-5678"));
        // without that space the same message is a payment error, as today
        let ex = q
            .extract(
                "My gift card does not work",
                None,
                &start,
                &SpaceCatalog::bootstrap(),
            )
            .await
            .unwrap();
        assert_eq!(ex.request_type.as_deref(), Some("payment_error"));
    }

    #[test]
    fn the_prompt_lists_the_jobs_request_types_with_their_fields() {
        let p = request_types_prompt(&with_gift_cards());
        let items = p.as_array().unwrap();
        assert_eq!(items.len(), 6);
        assert!(items.contains(&serde_json::json!({
            "request_type": "gift_card", "fields": {"card_number": "card_number"}
        })));
        assert!(items.contains(&serde_json::json!({
            "request_type": "return",
            "fields": {"order_id": "Order number like ORD-58213.", "reason": "Why the customer returns the item."}
        })));
    }

    #[test]
    fn the_qualifier_prompt_carries_the_job_preamble() {
        let prompt = extraction_prompt(
            "m",
            None,
            &StartData::default(),
            &SpaceCatalog::bootstrap(),
            Some("The website host."),
            None,
        );
        let v: Value = serde_json::from_str(&prompt).unwrap();
        assert_eq!(v["job_preamble"], "The website host.");
        let prompt = extraction_prompt(
            "m",
            None,
            &StartData::default(),
            &SpaceCatalog::bootstrap(),
            None,
            None,
        );
        let v: Value = serde_json::from_str(&prompt).unwrap();
        assert!(v["job_preamble"].is_null(), "{v}");
        assert!(PREAMBLE.contains("job_preamble"));
    }

    #[test]
    fn budget_keeps_both_ends_of_a_long_message_and_the_request_types() {
        let b = PromptBudget {
            message_chars: 120,
            ..Default::default()
        };
        let text = format!("FIRST-ID {} LAST-ORD-58213", "x".repeat(500));
        let prompt = extraction_prompt(
            &text,
            None,
            &StartData::default(),
            &SpaceCatalog::bootstrap(),
            None,
            Some(&b),
        );
        let v: Value = serde_json::from_str(&prompt).unwrap();
        let message = v["message"].as_str().unwrap();
        assert!(message.contains("FIRST-ID"), "{message}");
        assert!(message.contains("LAST-ORD-58213"), "{message}");
        assert_eq!(message.chars().count(), 121, "the cap plus its ellipsis");
        assert_eq!(
            v["request_types"].as_array().unwrap().len(),
            SpaceCatalog::bootstrap().spaces().len(),
            "the job's types are never trimmed"
        );
    }

    #[test]
    fn budget_never_truncates_the_slot_in_flight() {
        let draft = Draft {
            request_type: RequestType::new("ebook").unwrap(),
            slots: Slots::of(&[("email", "a@example.test")]),
            utterance: "x".repeat(500),
            awaiting: Some("email".into()),
        };
        let preamble = "p".repeat(9_000);
        let prompt = extraction_prompt(
            "m",
            Some(&draft),
            &StartData::default(),
            &SpaceCatalog::bootstrap(),
            Some(&preamble),
            Some(&PromptBudget {
                draft_utterance_chars: 80,
                preamble_chars: 100,
                ..Default::default()
            }),
        );
        let v: Value = serde_json::from_str(&prompt).unwrap();
        assert_eq!(v["draft"]["awaiting"], "email");
        assert_eq!(v["draft"]["slots"]["email"], "a@example.test");
        assert_eq!(
            v["draft"]["utterance"].as_str().unwrap().chars().count(),
            81
        );
        assert_eq!(v["job_preamble"].as_str().unwrap().chars().count(), 101);
    }

    #[test]
    fn budget_caps_records_without_dropping_the_identifiers() {
        let orders: Vec<Value> = (0..9)
            .map(|i| {
                serde_json::json!({
                    "order_id": format!("ORD-{i}"),
                    "item": "x".repeat(1_000)
                })
            })
            .collect();
        let start = StartData {
            customer: serde_json::json!({"name": "A. Bakker"}),
            orders,
            payments: vec![],
        };
        let prompt = extraction_prompt(
            "m",
            None,
            &start,
            &SpaceCatalog::bootstrap(),
            None,
            Some(&PromptBudget {
                records_chars: 1_500,
                ..Default::default()
            }),
        );
        let v: Value = serde_json::from_str(&prompt).unwrap();
        let orders = v["recent_records"]["orders"].as_array().unwrap();
        assert!(orders.len() <= 5, "at most five records: {orders:?}");
        assert_eq!(orders[0]["order_id"], "ORD-0", "identifiers survive");
        assert!(
            serde_json::to_string(&v["recent_records"])
                .unwrap()
                .chars()
                .count()
                <= 1_500,
            "the records fit their cap"
        );
    }

    #[test]
    fn without_a_budget_the_prompt_is_unchanged() {
        let text = format!("FIRST-ID {} LAST-ORD-58213", "x".repeat(500));
        let start = StartData {
            customer: serde_json::json!({"name": "A. Bakker"}),
            orders: vec![serde_json::json!({"order_id": "ORD-1", "item": "Lamp"})],
            payments: vec![],
        };
        let prompt = extraction_prompt(
            &text,
            None,
            &start,
            &SpaceCatalog::bootstrap(),
            Some("the job preamble"),
            None,
        );
        let v: Value = serde_json::from_str(&prompt).unwrap();
        assert_eq!(v["message"], text);
        assert_eq!(v["recent_records"]["orders"][0]["order_id"], "ORD-1");
        assert_eq!(v["job_preamble"], "the job preamble");
    }

    #[test]
    fn extraction_reads_any_field_and_drops_blanks() {
        let ex: Extraction = serde_json::from_value(serde_json::json!({
            "request_type": "gift_card", "card_number": "GC-1", "order_id": "", "reason": null
        }))
        .unwrap();
        assert_eq!(ex.request_type.as_deref(), Some("gift_card"));
        assert_eq!(ex.slots, Slots::of(&[("card_number", "GC-1")]));
    }

    #[test]
    fn a_request_type_without_a_template_gets_a_plain_confirmation() {
        let r = Resolution {
            case_id: "CASE-1".into(),
            request_type: RequestType::new("gift_card").unwrap(),
            outcome: Outcome::Completed,
            reason: None,
            facts: serde_json::Map::new(),
        };
        assert_eq!(
            compose_reply(&r),
            "Your gift card request is done. A confirmation is on its way by email."
        );
    }

    fn completed(request_type: &str, facts: serde_json::Value) -> Resolution {
        Resolution {
            case_id: "CASE-1".into(),
            request_type: RequestType::new(request_type).unwrap(),
            outcome: Outcome::Completed,
            reason: None,
            facts: facts.as_object().cloned().unwrap_or_default(),
        }
    }

    #[test]
    fn ebook_reply_reports_the_sent_link_and_the_waitlist() {
        let r = completed(
            "ebook",
            serde_json::json!({"ebook": {"status": "sent", "edition": "English",
                "email": "a@example.com", "link": "https://nonagentic.ai/book/download/7000"}}),
        );
        assert_eq!(
            compose_reply(&r),
            "Done — the English ebook is on its way to a@example.com.\n\
             https://nonagentic.ai/book/download/7000"
        );
        let r = completed(
            "ebook",
            serde_json::json!({"ebook": {"status": "waitlist", "edition": "Dutch",
                "email": "a@example.com"}}),
        );
        assert!(compose_reply(&r).contains("isn't published yet"));
    }

    #[test]
    fn early_access_reply_asks_for_consent_then_confirms() {
        let r = completed(
            "early_access",
            serde_json::json!({"early_access": {"status": "proposed", "product": "Conveyor",
                "email": "a@example.com",
                "summary": "I can ask for early access to Conveyor for a@example.com."}}),
        );
        assert_eq!(
            compose_reply(&r),
            "I can ask for early access to Conveyor for a@example.com. Reply yes to confirm."
        );
        let r = completed(
            "early_access",
            serde_json::json!({"early_access": {"status": "filed", "product": "Conveyor",
                "email": "a@example.com"}}),
        );
        assert!(compose_reply(&r).starts_with("Filed — early access to Conveyor"));
    }

    #[test]
    fn handover_reply_names_george() {
        let r = completed(
            "handover",
            serde_json::json!({"handover": {"status": "handed_over"}}),
        );
        assert_eq!(
            compose_reply(&r),
            "I've brought George into this conversation — he may join shortly."
        );
    }

    #[test]
    fn fixed_replies_follow_the_language() {
        let ebook = completed(
            "ebook",
            serde_json::json!({"ebook": {"status": "sent", "edition": "English",
                "email": "a@example.com", "link": "https://nonagentic.ai/book/download/7000"}}),
        );
        let handover = completed(
            "handover",
            serde_json::json!({"handover": {"status": "handed_over"}}),
        );
        let not_eligible = Resolution {
            case_id: "CASE-1".into(),
            request_type: RequestType::new("return").unwrap(),
            outcome: Outcome::NotEligible,
            reason: None,
            facts: serde_json::Map::new(),
        };
        for r in [&ebook, &handover, &not_eligible] {
            // The English templates are pinned one by one in messages::tests; here the point is that the same
            // facts read differently when the job language is Polish.
            assert_ne!(compose_reply_in(r, "pl"), compose_reply_in(r, "en"));
        }
        assert_eq!(
            compose_reply_in(&not_eligible, "pl"),
            messages::catalog("pl").not_eligible
        );
        // The language value is read leniently, the same as every other language read.
        assert_eq!(
            compose_reply_in(&handover, "de-DE"),
            messages::catalog("de").handover
        );
    }

    #[test]
    fn a_completed_ebook_reply_carries_a_surface_unless_the_gate_stopped_it() {
        let ebook = completed(
            "ebook",
            serde_json::json!({"ebook": {"status": "sent", "edition": "Nederlands",
                "email": "reader@example.com", "link": "https://nonagentic.ai/book/download/1"}}),
        );
        assert!(ui_for(&ebook, false, "en").is_some());
        assert!(ui_for(&ebook, true, "en").is_none());

        let faq = completed("faq", serde_json::json!({"faq": {"answer": "hi"}}));
        assert!(ui_for(&faq, false, "en").is_none());
    }

    #[test]
    fn a_wrapped_extraction_is_unwrapped_and_the_wrapper_is_removed() {
        let mut slots = Slots::of(&[("title", "Extraction")]);
        slots.set(
            "fields",
            r#"{"email":"reader@example.com","language":"nl"}"#,
        );
        unwrap_nested_slots(&mut slots);
        assert_eq!(slots.get("email"), Some("reader@example.com"));
        assert_eq!(slots.get("language"), Some("nl"));
        assert_eq!(slots.get("fields"), None);
        assert_eq!(slots.get("title"), None);

        let mut flat = Slots::of(&[("language", "nl")]);
        unwrap_nested_slots(&mut flat);
        assert_eq!(flat.get("language"), Some("nl"));
    }

    #[test]
    fn the_answer_to_the_asked_question_fills_the_field() {
        let draft = |slots: Slots, awaiting: Option<&str>| Draft {
            request_type: RequestType::new("ebook").unwrap(),
            slots,
            utterance: String::new(),
            awaiting: awaiting.map(String::from),
        };

        let mut d = draft(Slots::default(), Some("language"));
        echo_awaited(&mut d, "Nederlands edition (nl)");
        assert_eq!(d.slots.get("language"), Some("nl"));

        // An extracted value wins; a question back is not an answer; no question means no echo.
        let mut extracted = draft(Slots::of(&[("language", "de")]), Some("language"));
        echo_awaited(&mut extracted, "nl");
        assert_eq!(extracted.slots.get("language"), Some("de"));
        let mut question = draft(Slots::default(), Some("language"));
        echo_awaited(&mut question, "which ones are free?");
        assert_eq!(question.slots.get("language"), None);
        let mut idle = draft(Slots::default(), None);
        echo_awaited(&mut idle, "nl");
        assert!(idle.slots.is_empty());

        assert_eq!(language_code("Nederlands edition (nl)"), Some("nl"));
        assert_eq!(language_code("English please"), Some("en"));
        assert_eq!(language_code("Klingon"), None);
    }
}
