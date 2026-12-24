//! The qualifier carebus-api uses for chat, resolved per tenant on every turn ([`qualifier_for`]):
//! the tenant's `llm_small` service row (`tenant_service_endpoint`), token opened from the sealed
//! keyring, destination checked and pinned by the service destination guard. Every contract chat
//! format (`openai_chat`, `inference_router`, `anthropic_messages`, `google_generate_content`) is
//! invoked through the shared adapter in `crate::chat_format`. A missing row is the typed
//! `unconfigured` error (503), never a platform model fallback. `QualifierOverride` is the
//! test-only fixed-qualifier hook (production builds it as `none`).
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use carebus::interaction::{Draft, Extraction, Qualifier, RuleQualifier, StartData};
use carebus::spaces::SpaceCatalog;

use futures_util::future::BoxFuture;
use uuid::Uuid;

use crate::chat_format::ProviderQualifier;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// Test-only fixed qualifier. Production (`QualifierOverride::none`) resolves the tenant's
/// `llm_small` row instead; the tests that script a qualifier replace `AppState::qualifier_override`.
pub struct QualifierOverride {
    fixed: Option<Arc<AnyQualifier>>,
}

impl QualifierOverride {
    pub fn none() -> Self {
        Self { fixed: None }
    }

    pub fn fixed(q: Arc<AnyQualifier>) -> Self {
        Self { fixed: Some(q) }
    }

    /// Tests: a fixed qualifier instead of the tenant's `llm_small` row.
    pub fn test_fixed(q: AnyQualifier) -> Arc<Self> {
        Arc::new(Self::fixed(Arc::new(q)))
    }

    pub fn fixed_qualifier(&self) -> Option<Arc<AnyQualifier>> {
        self.fixed.clone()
    }

    pub fn get(&self) -> Option<Arc<AnyQualifier>> {
        self.fixed.clone()
    }
}

/// What a cached tenant qualifier was built from; any change rebuilds it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BuiltFrom {
    version: i64,
    secret_id: Uuid,
    destination_url: Option<String>,
    api_format: Option<String>,
    model: Option<String>,
}

/// Per-tenant qualifiers built from the `llm_small` service row.
#[derive(Default)]
pub struct TenantQualifiers {
    cache: Mutex<HashMap<Uuid, (BuiltFrom, Arc<AnyQualifier>)>>,
}

impl TenantQualifiers {
    fn get(&self, tenant: Uuid, from: &BuiltFrom) -> Option<Arc<AnyQualifier>> {
        let c = self.cache.lock().expect("qualifier cache lock");
        c.get(&tenant)
            .filter(|(f, _)| f == from)
            .map(|(_, q)| q.clone())
    }
    fn put(&self, tenant: Uuid, from: BuiltFrom, q: Arc<AnyQualifier>) {
        self.cache
            .lock()
            .expect("qualifier cache lock")
            .insert(tenant, (from, q));
    }
    fn forget(&self, tenant: Uuid) {
        self.cache
            .lock()
            .expect("qualifier cache lock")
            .remove(&tenant);
    }
}

/// The qualifier for one turn in `tenant`: resolved from `llm_small`. A missing row (or a row
/// that cannot name an endpoint/model) is the typed `unconfigured` error and makes no upstream call.
pub async fn qualifier_for(st: &AppState, tenant: Uuid) -> ApiResult<Arc<AnyQualifier>> {
    if let Some(q) = st.qualifier_override.get() {
        return Ok(q);
    }
    let unconfigured = |detail: &str| {
        ApiError::Unavailable(
            "unconfigured",
            format!("llm_small is not configured for this tenant: {detail}"),
        )
    };
    let Some(reg) = crate::services::load_registration(st, tenant, "llm_small").await? else {
        st.qualifiers.forget(tenant);
        return Err(unconfigured("no tenant row"));
    };
    let Some(destination_url) = reg.destination_url.clone() else {
        st.qualifiers.forget(tenant);
        return Err(unconfigured("destination_url is missing"));
    };
    let api_format = reg
        .api_format
        .clone()
        .or_else(|| crate::services::spec("llm_small").and_then(crate::services::default_format));
    let Some(api_format) = api_format else {
        st.qualifiers.forget(tenant);
        return Err(unconfigured("api_format is missing"));
    };
    let Some(model) = reg.model.clone() else {
        st.qualifiers.forget(tenant);
        return Err(unconfigured("model is missing"));
    };
    let from = BuiltFrom {
        version: reg.version,
        secret_id: reg.secret_id,
        destination_url: Some(destination_url.clone()),
        api_format: Some(api_format.clone()),
        model: Some(model.clone()),
    };
    if let Some(q) = st.qualifiers.get(tenant, &from) {
        return Ok(q);
    }
    if !crate::chat_format::is_chat_format(&api_format) {
        st.qualifiers.forget(tenant);
        return Err(unconfigured("api_format is not a chat format"));
    }
    let secret_id = reg.secret_id;
    let token = reg.token;
    // The stored destination passed the service destination policy on save; per cache entry its
    // host is resolved, every answer checked and the client pinned to the checked address, with
    // no redirects and no proxy (crate::netguard service mode).
    let (_pinned_url, builder) = crate::netguard::service_check_and_pin(
        &destination_url,
        st.cfg.source_fetch_allow_loopback || st.cfg.service_allow_loopback,
    )
    .await
    .map_err(|r| match r.reason_code {
        // A host that does not resolve is an availability failure, not a policy refusal (upstream.rs).
        "unresolved_host" => ApiError::Upstream("llm_small"),
        _ => ApiError::Unprocessable("destination_not_allowed", r.detail()),
    })?;
    let http = builder
        .timeout(carebus::interaction::LLM_TIMEOUT)
        .build()
        .map_err(|e| ApiError::Internal(anyhow::anyhow!("building the qualify client: {e}")))?;
    let q = Arc::new(AnyQualifier::Provider(Box::new(ProviderQualifier::new(
        http,
        api_format,
        destination_url,
        model,
        token,
        format!("provider:{secret_id}"),
    ))));
    st.qualifiers.put(tenant, from, q.clone());
    Ok(q)
}

/// A side effect run by [`AnyQualifier::Then`] (test hook).
pub type Hook = std::sync::Arc<dyn Fn() -> BoxFuture<'static, ()> + Send + Sync>;

/// Test hook: every (message, job preamble) a turn was asked to qualify.
pub type PreambleLog = std::sync::Arc<std::sync::Mutex<Vec<(String, Option<String>)>>>;

pub enum AnyQualifier {
    Rules(RuleQualifier),
    Provider(Box<ProviderQualifier>),
    /// Test hook: rules after a delay, so a request can be cancelled mid-qualification.
    Slow(std::time::Duration),
    /// Test hook: the model is down; every extraction fails.
    Failing,
    /// Test hook: rules, then a side effect (e.g. break a Redis key mid-turn).
    Then(Hook),
    /// Test hook: records every text it is asked to qualify, then rules after a delay.
    Record(
        std::time::Duration,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    ),
    /// Test hook: records every (text, job preamble) it is asked to qualify, then rules at once.
    RecordPreamble(PreambleLog),
    /// Test hook: rules, recording this model usage as the rig extractor would (plan 15 metering).
    Metered(carebus::interaction::LlmUsage),
    /// Test hook: rules after a delay for the first `n` calls, then every extraction fails.
    FailAfter(
        usize,
        std::time::Duration,
        std::sync::Arc<std::sync::atomic::AtomicUsize>,
    ),
}

impl std::fmt::Debug for AnyQualifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            AnyQualifier::Rules(_) => "Rules",
            AnyQualifier::Provider(_) => "Provider",
            AnyQualifier::Slow(_) => "Slow",
            AnyQualifier::Failing => "Failing",
            AnyQualifier::Then(_) => "Then",
            AnyQualifier::Record(..) => "Record",
            AnyQualifier::RecordPreamble(_) => "RecordPreamble",
            AnyQualifier::Metered(_) => "Metered",
            AnyQualifier::FailAfter(..) => "FailAfter",
        };
        f.debug_tuple(name).finish()
    }
}

impl Qualifier for AnyQualifier {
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
        match self {
            AnyQualifier::Rules(q) => {
                q.extract_with(text, draft, start, spaces, job_preamble)
                    .await
            }
            AnyQualifier::Provider(q) => {
                q.extract_with(text, draft, start, spaces, job_preamble)
                    .await
            }
            AnyQualifier::Slow(d) => {
                tokio::time::sleep(*d).await;
                RuleQualifier
                    .extract_with(text, draft, start, spaces, job_preamble)
                    .await
            }
            AnyQualifier::Failing => anyhow::bail!("the model endpoint did not answer"),
            AnyQualifier::Metered(u) => {
                carebus::interaction::record_llm_usage(u.clone());
                RuleQualifier
                    .extract_with(text, draft, start, spaces, job_preamble)
                    .await
            }
            AnyQualifier::Then(hook) => {
                let ex = RuleQualifier
                    .extract_with(text, draft, start, spaces, job_preamble)
                    .await;
                hook().await;
                ex
            }
            AnyQualifier::FailAfter(n, d, calls) => {
                tokio::time::sleep(*d).await;
                if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= *n {
                    anyhow::bail!("the model endpoint did not answer");
                }
                RuleQualifier
                    .extract_with(text, draft, start, spaces, job_preamble)
                    .await
            }
            AnyQualifier::Record(d, seen) => {
                seen.lock().expect("record lock").push(text.to_string());
                tokio::time::sleep(*d).await;
                RuleQualifier
                    .extract_with(text, draft, start, spaces, job_preamble)
                    .await
            }
            AnyQualifier::RecordPreamble(seen) => {
                seen.lock()
                    .expect("record preamble lock")
                    .push((text.to_string(), job_preamble.map(String::from)));
                RuleQualifier
                    .extract_with(text, draft, start, spaces, job_preamble)
                    .await
            }
        }
    }
}
