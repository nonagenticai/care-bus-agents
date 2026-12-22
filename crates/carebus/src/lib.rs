//! Customer-care agents decoupled by Redis Streams, one set of streams per department.
//!
//! interaction -> bus:customer:{area} (request.qualified) -> orchestrator
//! -> bus:worker:{area}:{tool} (work.requested) -> worker
//! -> bus:tool:{tool} (tool.call) -> tool-executor -> MCP
//! tool-executor -> bus:tool:{tool} (tool.response) -> worker
//! -> bus:worker:{area}:results -> orchestrator
//! -> bus:customer:{area} (request.resolved) -> interaction
//!
//! Every publish is mirrored on the Pub/Sub channel `console`.
//!
//! All of the above exists once per scope (tenant, job): a scoped `Bus` puts every key under
//! `{CAREBUS_PREFIX}s:{tenant}:{job}:` and stamps the scope on every envelope it publishes.

pub mod a2ui;
pub mod bus;
pub mod case;
pub mod chat;
pub mod crypto;
pub mod domain;
pub mod executor;
pub mod gates;
pub mod identity;
pub mod interaction;
pub mod job_prompt;
pub mod language;
pub mod language_source;
pub mod mcp;
pub mod mcp_http;
pub mod mcp_tasks;
pub mod messages;
pub mod orchestrator;
pub mod procedures;
pub mod provider_keyring;
pub mod provider_secret;
pub mod scope;
pub mod scopes;
pub mod spaces;
pub mod supervisor;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub mod tools;
pub mod toolschema;
pub mod worker;

pub use bus::{Bus, ConsumeOptions, Envelope, Streams};
pub use scope::Scope;

/// The root (unscoped) bus from `REDIS_URL` (default the local compose Redis) and `CAREBUS_PREFIX`. It only
/// reaches the scope registry; agents run on `root.scoped(&s)` via `supervisor::run_per_scope`.
pub async fn bus_from_env() -> anyhow::Result<Bus> {
    let url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6391".into());
    let prefix = std::env::var("CAREBUS_PREFIX").unwrap_or_default();
    Bus::connect(&url, &prefix).await
}

/// A required setting: unset and empty are both errors, with the variable's name.
pub(crate) fn required_var(name: &str, value: Option<String>) -> anyhow::Result<String> {
    match value {
        Some(v) if !v.is_empty() => Ok(v),
        Some(_) => anyhow::bail!("{name} is set but empty"),
        None => anyhow::bail!("{name} not set"),
    }
}

/// An optional setting: empty counts as unset.
pub fn optional_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// An optional setting where whitespace alone counts as unset; the returned value is untrimmed.
pub fn optional_var_trimmed(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// The process environment lookup shared by the clients' `from_env` adapters.
pub(crate) fn env_lookup(k: &str) -> Option<String> {
    std::env::var(k).ok()
}

pub fn consumer_name(role: &str) -> String {
    let host = std::env::var("HOSTNAME").unwrap_or_else(|_| "local".into());
    format!("{role}-{host}-{}", std::process::id())
}

pub fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
}

/// Shared carebus-api client bootstrap: environment lookup, HTTP client and JSON request handling.
mod api {
    use std::time::Duration;

    use anyhow::{Context, Result};
    use serde::de::DeserializeOwned;

    use crate::scope::Scope;

    /// `CAREBUS_API_URL` (required) and `CAREBUS_API_TOKEN` (empty means none), from any lookup.
    pub(crate) fn from_vars(
        get: impl Fn(&str) -> Option<String>,
    ) -> Result<(String, Option<String>)> {
        let url = crate::required_var("CAREBUS_API_URL", get("CAREBUS_API_URL"))?;
        let token = get("CAREBUS_API_TOKEN").filter(|t| !t.is_empty());
        Ok((url, token))
    }

    /// The carebus-api HTTP client used by the list clients: a 5 s timeout.
    pub(crate) fn build_api_client() -> reqwest::Client {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("reqwest client")
    }

    /// One carebus-api endpoint: the shared HTTP client, URL and optional service token, unscoped until
    /// [`ApiEndpoint::for_scope`] derives a scoped copy.
    pub(crate) struct ApiEndpoint {
        pub(crate) http: reqwest::Client,
        pub(crate) base_url: String,
        pub(crate) token: Option<String>,
        pub(crate) scope: Option<Scope>,
    }

    impl ApiEndpoint {
        /// The unscoped endpoint for `base_url` (trailing `/` removed) and `token`.
        pub(crate) fn new(base_url: String, token: Option<String>) -> Self {
            Self {
                http: build_api_client(),
                base_url: base_url.trim_end_matches('/').to_string(),
                token,
                scope: None,
            }
        }

        /// The same HTTP client, URL and token for scope `s`.
        pub(crate) fn for_scope(&self, s: &Scope) -> Self {
            Self {
                http: self.http.clone(),
                base_url: self.base_url.clone(),
                token: self.token.clone(),
                scope: Some(s.clone()),
            }
        }

        pub(crate) fn scope(&self) -> Option<&Scope> {
            self.scope.as_ref()
        }
    }

    /// Send `req` and read its JSON body as `T`; `what` names the lookup in the error context.
    pub(crate) async fn send_json<T: DeserializeOwned>(
        req: reqwest::RequestBuilder,
        what: &str,
    ) -> Result<T> {
        let resp = req
            .send()
            .await
            .context("carebus-api unreachable")?
            .error_for_status()
            .with_context(|| format!("carebus-api refused the {what} lookup"))?;
        resp.json()
            .await
            .with_context(|| format!("{what} list is not the expected shape"))
    }
}
