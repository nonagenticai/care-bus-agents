//! Laya gates as the bus agents see them (spec 2026-10-18 §3). carebus-api owns every gate: the questions, the laya
//! provider and its token, the firing rules and the verdict log. The worker (point `tool`) and the interaction daemon
//! (point `response`) ask it through `POST {CAREBUS_API_URL}/api/internal/gates/evaluate` with the service token
//! (`CAREBUS_API_TOKEN`); carebus-api's own chat turn (point `request`) plugs in a [`RequestGate`] instead.
//!
//! Gates are on unless switched off explicitly: `CAREBUS_GATES=off` (local runs without an API) disables them with a
//! WARN; otherwise `CAREBUS_API_URL` and `CAREBUS_API_TOKEN` are required and a missing one stops the agent at
//! startup. Tests construct [`GateClient::new`] (or pass `None`) directly.
use std::time::Duration;

use anyhow::{Context, Result};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::QualifiedRequest;
use crate::interaction::Draft;
use crate::scope::Scope;

/// carebus-api's timeout for the one laya call of a gate point.
pub const LAYA_TIMEOUT_MS: u64 = 1500;
/// The whole gate budget a caller allows: the laya call plus the database reads/writes around it and transport.
/// Covered by the conversation lock (`chat::LOCK_SECS`).
pub const GATE_BUDGET_SECS: u64 = 3;
/// The error of a tool step a gate stopped (non-retryable, so the case resolves to a human handoff).
pub const GATE_BLOCKED: &str = "gate_blocked";
/// carebus-api's answer for one gate point (`POST /api/internal/gates/evaluate`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    /// `pass`, `fired`, `failed_open`, `failed_closed` or `skipped`.
    pub outcome: String,
    /// The strongest action of the fired questions (`handoff` > `block` > `annotate`); `handoff` when failed closed.
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub fired_keys: Vec<String>,
    #[serde(default)]
    pub answers: Option<Value>,
    #[serde(default)]
    pub latency_ms: Option<u64>,
    /// Whether the point has an enabled fail-closed question (a caller's transport error then means closed).
    #[serde(default)]
    pub has_closed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Whether a gate outcome stops the guarded step: failed closed, or fired with `handoff`/`block`.
pub fn stops(outcome: &str, action: Option<&str>) -> bool {
    match outcome {
        "failed_closed" => true,
        "fired" => matches!(action, Some("handoff" | "block")),
        _ => false,
    }
}

impl Verdict {
    /// The caller could not reach carebus-api: treated as closed (tool and response gates are safety gates).
    pub fn failed_closed(error: impl Into<String>) -> Self {
        Self {
            outcome: "failed_closed".into(),
            action: Some("handoff".into()),
            error: Some(error.into()),
            has_closed: true,
            ..Self::default()
        }
    }

    /// Fired with `handoff`/`block`, or failed closed: the guarded step must not happen.
    pub fn stops(&self) -> bool {
        stops(&self.outcome, self.action.as_deref())
    }

    /// The text the customer reads instead: the question's message, else the English handoff/block from
    /// [`crate::messages`]; [`Self::text_in`] reads in the job's language.
    pub fn text(&self) -> String {
        self.text_in(crate::language::DEFAULT)
    }

    /// [`Self::text`] in `language`: the question's own message, else the gate's block or handoff
    /// default from [`crate::messages`].
    pub fn text_in(&self, language: &str) -> String {
        if let Some(message) = self
            .message
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
        {
            return message.to_string();
        }
        let catalog = crate::messages::catalog(language);
        match self.action.as_deref() {
            Some("block") => catalog.gate_block.to_string(),
            _ => catalog.gate_handoff.to_string(),
        }
    }

    /// Why a tool step was stopped, for the step's error (`gate_blocked: …`).
    pub fn reason(&self) -> String {
        if self.outcome == "failed_closed" {
            format!("{GATE_BLOCKED}: gates unavailable")
        } else {
            format!("{GATE_BLOCKED}: {}", self.fired_keys.join(", "))
        }
    }
}

crate::optional_serde_fields! {
    /// What the customer chat may search (carebus-api `POST /api/internal/faq/scope`, crate::walls there): unrestricted
    /// when the tenant has no walled store, else exactly `leaf_ids` (empty: nothing).
    #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct FaqScope {
        required (
            pub restricted: bool,
        )
        optional (
            pub leaf_ids: Vec<String>,
        )
    }
}

/// The internal evaluate body.
#[derive(Serialize)]
struct EvalBody<'a> {
    tenant_id: uuid::Uuid,
    job: &'a str,
    point: &'a str,
    state: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    case_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool: Option<&'a str>,
}

/// carebus-api's internal gate route.
#[derive(Clone)]
pub struct GateClient {
    http: reqwest::Client,
    base_url: String,
    token: Option<String>,
}

/// Never prints the service token.
impl std::fmt::Debug for GateClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GateClient")
            .field("base_url", &self.base_url)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

impl GateClient {
    pub fn new(base_url: String, token: Option<String>) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(GATE_BUDGET_SECS))
                .build()
                .expect("reqwest client"),
            base_url: base_url.trim_end_matches('/').to_string(),
            token,
        }
    }

    /// [`Self::from_vars`] over the process environment.
    pub fn from_env() -> Result<Option<Self>> {
        Self::from_vars(crate::env_lookup)
    }

    /// `CAREBUS_GATES=off`: `None`, gates disabled (logged as a WARN). Otherwise `CAREBUS_API_URL` and
    /// `CAREBUS_API_TOKEN` are both required (unset or empty is an error naming the variable): gates are never off
    /// because a variable is missing.
    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>> {
        if get("CAREBUS_GATES").is_some_and(|v| v.trim().eq_ignore_ascii_case("off")) {
            tracing::warn!("CAREBUS_GATES=off: Laya gates are disabled for this agent");
            return Ok(None);
        }
        const HINT: &str = "gates need carebus-api (set CAREBUS_GATES=off to run without gates)";
        let url = crate::required_var("CAREBUS_API_URL", get("CAREBUS_API_URL")).context(HINT)?;
        let token =
            crate::required_var("CAREBUS_API_TOKEN", get("CAREBUS_API_TOKEN")).context(HINT)?;
        Ok(Some(Self::new(url, Some(token))))
    }

    /// Ask carebus-api what the customer chat of `scope`'s tenant may search. Any transport or status error is an
    /// `Err`: the caller fails closed.
    pub async fn faq_scope(&self, scope: &Scope) -> Result<FaqScope> {
        let mut req = self
            .http
            .post(format!("{}/api/internal/faq/scope", self.base_url))
            .json(&serde_json::json!({"tenant_id": scope.tenant, "job": scope.job}));
        if let Some(t) = &self.token {
            req = req.bearer_auth(t);
        }
        let v: FaqScope = req
            .send()
            .await
            .context("carebus-api unreachable")?
            .error_for_status()
            .context("carebus-api refused the faq scope")?
            .json()
            .await
            .context("carebus-api returned an unreadable faq scope")?;
        Ok(v)
    }

    /// Ask carebus-api to evaluate `point` for `scope`. Any transport or status error is an `Err`: the caller
    /// decides the fail policy.
    pub async fn evaluate(
        &self,
        scope: &Scope,
        point: &str,
        state: &str,
        case_id: Option<&str>,
        tool: Option<&str>,
    ) -> Result<Verdict> {
        let body = EvalBody {
            tenant_id: scope.tenant,
            job: &scope.job,
            point,
            state,
            case_id,
            tool,
        };
        let mut req = self
            .http
            .post(format!("{}/api/internal/gates/evaluate", self.base_url))
            .json(&body);
        if let Some(t) = &self.token {
            req = req.bearer_auth(t);
        }
        let v: Verdict = req
            .send()
            .await
            .context("carebus-api unreachable")?
            .error_for_status()
            .context("carebus-api refused the gate evaluation")?
            .json()
            .await
            .context("carebus-api returned an unreadable verdict")?;
        Ok(v)
    }
}

/// What the request gate decided for a qualified request.
#[derive(Clone, Debug, PartialEq)]
pub enum RequestDecision {
    /// Publish as is.
    Pass,
    /// Publish with these answers in `QualifiedRequest::gates`.
    Annotate(Value),
    /// Do not publish; the customer reads this text.
    Stop(String),
}

/// The request point, run by the interaction agent on EVERY inbound turn, after qualifying and before the turn is
/// answered (a question for a missing field, "unclear", or publishing `request.qualified`). carebus-api implements
/// it in-process (it owns the gates). `text` is the customer's message of this turn; `draft` the request so far
/// (after this turn's extraction), when there is one; `req` the request this turn completes, when it does.
/// `Annotate` only takes effect on a turn that publishes; `Stop` ends the request on any turn.
pub trait RequestGate: Send + Sync {
    fn check<'a>(
        &'a self,
        text: &'a str,
        draft: Option<&'a Draft>,
        req: Option<&'a QualifiedRequest>,
    ) -> BoxFuture<'a, RequestDecision>;
}

/// At most this many characters of tool outcomes go into a response gate's state.
const MAX_FACTS_CHARS: usize = 4000;

/// The response point's state: the case outcome and the tool outcomes behind it — never the
/// composed reply and never generated answer prose (owner decision 2026-12-03). The gate must be
/// decidable from facts/citations alone, because the answer may already be streaming to the
/// visitor when the response point is evaluated; a verdict that depended on the prose could only
/// withdraw text the visitor has seen.
pub fn response_state(res: &crate::domain::Resolution) -> String {
    let facts = facts_without_answer_prose(&res.facts);
    let facts: String = facts.chars().take(MAX_FACTS_CHARS).collect();
    format!("Case outcome: {:?}\nTool outcomes: {facts}", res.outcome)
}

/// The response point's state before generation: the request type and the retrieval facts the
/// answer will cite (the documents and their passages). No reply exists yet, so none can be
/// judged; this is the state the faq worker gates on when the stream's retrieval frame arrives.
pub fn stream_response_state(request_type: &str, retrieval: &serde_json::Value) -> String {
    let facts = serde_json::to_string(retrieval).unwrap_or_default();
    let facts: String = facts.chars().take(MAX_FACTS_CHARS).collect();
    format!("Request type: {request_type}\nTool outcomes: {facts}")
}

/// The facts JSON without the model's answer prose: a tool outcome's `answer` key is dropped (it
/// is text the visitor reads, not a fact), everything else — citations, sources, timings, scope —
/// stays. The first cut is applied to the whole facts value before this map-level removal, so a
/// huge `answer` cannot crowd the facts out of the cap.
fn facts_without_answer_prose(facts: &serde_json::Map<String, serde_json::Value>) -> String {
    let mut stripped = facts.clone();
    for value in stripped.values_mut() {
        if let Some(object) = value.as_object_mut() {
            object.remove("answer");
        }
    }
    serde_json::to_string(&stripped).unwrap_or_default()
}

/// What the tool point's state is when the customer's request cannot be read.
pub const NO_REQUEST_TEXT: &str = "(the customer's request is not available)";

/// The tool point's state: the customer's own words only (the request's first message). The tool goes to
/// carebus-api separately (`tool`); its name and arguments are NOT in the state, because laya read words such as
/// "refund" in them as the customer asking for one (calibration 2026-10-18). An unreadable request is a fixed
/// placeholder, which no consent question reads as consent.
pub fn tool_state(utterance: &str) -> String {
    match utterance.trim() {
        "" => NO_REQUEST_TEXT.to_string(),
        u => u.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_response_state_carries_the_facts_and_never_the_prose() {
        let res = crate::domain::Resolution {
            case_id: "CASE-1".to_string(),
            request_type: crate::domain::RequestType::new("website_faq").unwrap(),
            outcome: crate::domain::Outcome::Completed,
            reason: None,
            facts: serde_json::json!({
                "faq": {
                    "answer": "the model's prose must never reach the gate",
                    "citations": ["c1"],
                    "sources": [{"text": "a cited passage"}],
                }
            })
            .as_object()
            .cloned()
            .unwrap(),
        };
        let state = response_state(&res);
        assert!(!state.contains("model's prose"), "{state}");
        assert!(!state.contains("Reply to the customer"), "{state}");
        assert!(state.contains("Case outcome: Completed"), "{state}");
        assert!(state.contains("c1"), "citations stay: {state}");
        assert!(state.contains("a cited passage"), "sources stay: {state}");
    }

    #[test]
    fn the_stream_state_carries_the_retrieval_facts() {
        let state = stream_response_state(
            "website_faq",
            &serde_json::json!({"documents": [{"number": 1}], "results": [{"text": "passage"}]}),
        );
        assert!(state.starts_with("Request type: website_faq"), "{state}");
        assert!(state.contains("passage"), "{state}");
    }

    #[test]
    fn only_a_stopping_action_or_a_closed_failure_stops() {
        let v = |outcome: &str, action: Option<&str>| Verdict {
            outcome: outcome.into(),
            action: action.map(String::from),
            ..Verdict::default()
        };
        assert!(v("fired", Some("handoff")).stops());
        assert!(v("fired", Some("block")).stops());
        assert!(!v("fired", Some("annotate")).stops());
        assert!(v("failed_closed", Some("handoff")).stops());
        for o in ["pass", "failed_open", "skipped"] {
            assert!(!v(o, None).stops(), "{o}");
        }
        assert!(Verdict::failed_closed("x").stops());
        assert_eq!(
            v("fired", Some("handoff")).text(),
            crate::messages::EN.gate_handoff
        );
        let mut m = v("fired", Some("handoff"));
        m.message = Some(" Call us. ".into());
        assert_eq!(m.text(), "Call us.");
    }

    #[test]
    fn the_default_text_follows_the_language_and_the_action() {
        let v = |action: &str| Verdict {
            outcome: "fired".into(),
            action: Some(action.into()),
            ..Verdict::default()
        };
        let pl = crate::messages::catalog("pl");
        assert_eq!(v("handoff").text_in("en"), crate::messages::EN.gate_handoff);
        assert_eq!(v("handoff").text_in("pl"), pl.gate_handoff);
        assert_eq!(v("block").text_in("pl"), pl.gate_block);
        assert_ne!(v("block").text_in("pl"), v("block").text_in("en"));
        // Lenient normalisation, as everywhere: a tag's primary subtag decides.
        assert_eq!(
            v("block").text_in("de-DE"),
            crate::messages::catalog("de").gate_block
        );
        // The question's own message wins in any language and is not translated.
        let mut m = v("handoff");
        m.message = Some(" Zadzwoń do nas. ".into());
        assert_eq!(m.text_in("pl"), "Zadzwoń do nas.");
        // English `text()` reads the same catalog as `text_in("en")`, for both stopping actions.
        assert_eq!(v("handoff").text(), crate::messages::EN.gate_handoff);
        assert_eq!(v("block").text(), crate::messages::EN.gate_block);
        assert_eq!(v("block").text(), v("block").text_in("en"));
        assert_eq!(m.text(), "Zadzwoń do nas.");
    }

    #[test]
    fn gates_are_off_only_when_switched_off() {
        fn vars(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
            move |k| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            }
        }
        assert!(
            GateClient::from_vars(vars(&[("CAREBUS_GATES", "off")]))
                .unwrap()
                .is_none()
        );
        let e = GateClient::from_vars(vars(&[])).unwrap_err();
        assert!(format!("{e:#}").contains("CAREBUS_API_URL"), "{e:#}");
        let e = GateClient::from_vars(vars(&[("CAREBUS_API_URL", "http://api")])).unwrap_err();
        assert!(format!("{e:#}").contains("CAREBUS_API_TOKEN"), "{e:#}");
        let e = GateClient::from_vars(vars(&[
            ("CAREBUS_API_URL", "http://api"),
            ("CAREBUS_API_TOKEN", ""),
        ]))
        .unwrap_err();
        assert!(format!("{e:#}").contains("CAREBUS_API_TOKEN"), "{e:#}");
        let on = GateClient::from_vars(vars(&[
            ("CAREBUS_GATES", "on"),
            ("CAREBUS_API_URL", "http://api/"),
            ("CAREBUS_API_TOKEN", "t"),
        ]))
        .unwrap()
        .expect("gates on");
        assert_eq!(on.base_url, "http://api");
        assert_eq!(on.token.as_deref(), Some("t"));
    }

    #[test]
    fn a_verdict_reads_with_only_the_outcome() {
        let v: Verdict = serde_json::from_str(r#"{"outcome":"skipped"}"#).unwrap();
        assert_eq!(v.outcome, "skipped");
        assert!(!v.has_closed && !v.stops());
    }

    #[test]
    fn the_tool_state_is_the_customers_words_only() {
        assert_eq!(tool_state("  I want a refund "), "I want a refund");
        assert_eq!(tool_state(" "), NO_REQUEST_TEXT);
    }
}
