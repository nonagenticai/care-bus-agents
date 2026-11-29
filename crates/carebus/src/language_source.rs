//! Where an agent reads the language its fixed replies are written in.
//!
//! The tenant chooses one answer language and a job override may win; carebus-api's internal job
//! settings route resolves both. The daemon answers many scopes from one process, so its language is
//! per (tenant, job): [`ApiLanguage`] asks carebus-api and caches the answer briefly. A missing
//! configuration or a failed call degrades to the last known value, else English — a language read
//! never fails a customer turn.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Context;
use futures_util::future::BoxFuture;

use crate::language;
use crate::scope::Scope;

/// The language of one turn, resolved asynchronously.
pub type LanguageFuture = BoxFuture<'static, String>;

/// Where an agent reads the language its fixed replies are written in.
pub trait LanguageSource: Send + Sync + 'static {
    /// The language code for `scope`; an unscoped bus (`None`) is English.
    fn language(&self, scope: Option<Scope>) -> LanguageFuture;
}

/// One language for every scope and turn.
#[derive(Clone, Debug)]
pub struct FixedLanguage(String);

impl FixedLanguage {
    /// `code`, normalised leniently (`de-DE` is `de`; an unknown code is English).
    pub fn new(code: impl Into<String>) -> Self {
        let code = code.into();
        Self(language::normalise(Some(code.as_str())).to_string())
    }
}

impl LanguageSource for FixedLanguage {
    fn language(&self, _scope: Option<Scope>) -> LanguageFuture {
        let code = self.0.clone();
        Box::pin(async move { code })
    }
}

/// How long a fetched language is reused.
const CACHE_TTL: Duration = Duration::from_secs(60);
/// The budget of one job-settings call: a customer reply is waiting on it.
const FETCH_TIMEOUT: Duration = Duration::from_secs(2);
/// carebus-api's route for the effective job settings (the language among them).
const JOB_SETTINGS_PATH: &str = "/api/internal/job-settings";

/// The one call [`ApiLanguage`] makes; tests replace it with a stub.
type Fetch = Arc<dyn Fn(Scope) -> BoxFuture<'static, anyhow::Result<String>> + Send + Sync>;

/// The job's effective language from carebus-api, cached per scope for [`CACHE_TTL`].
///
/// [`ApiLanguage::from_env`] builds the HTTP call; the request client, the base URL and the service
/// token live in its closure.
pub struct ApiLanguage {
    fetch: Fetch,
    /// The last value per scope and when it was stored.
    cache: Arc<Mutex<HashMap<Scope, (String, Instant)>>>,
    ttl: Duration,
    /// One warning for any number of failing scopes.
    warned: Arc<AtomicBool>,
}

impl ApiLanguage {
    /// `CAREBUS_API_URL` + `CAREBUS_API_TOKEN`; either missing means fixed English, logged at debug:
    /// a local daemon without an API still answers.
    pub fn from_env() -> Arc<dyn LanguageSource> {
        let (Some(base_url), Some(token)) = (
            crate::optional_var("CAREBUS_API_URL"),
            crate::optional_var("CAREBUS_API_TOKEN"),
        ) else {
            tracing::debug!(
                "CAREBUS_API_URL/CAREBUS_API_TOKEN not set: fixed replies stay English"
            );
            return Arc::new(FixedLanguage::new(language::DEFAULT));
        };
        let base_url = base_url.trim_end_matches('/').to_string();
        // The timeout covers the whole call: a slow API costs one turn 2 s, never more.
        let http = reqwest::Client::builder()
            .timeout(FETCH_TIMEOUT)
            .build()
            .expect("reqwest client");
        let fetch: Fetch = Arc::new(
            move |scope: Scope| -> BoxFuture<'static, anyhow::Result<String>> {
                let http = http.clone();
                let base_url = base_url.clone();
                let token = token.clone();
                Box::pin(async move {
                    let v: serde_json::Value = http
                        .post(format!("{base_url}{JOB_SETTINGS_PATH}"))
                        .bearer_auth(token)
                        .json(&serde_json::json!({"tenant_id": scope.tenant, "job": scope.job}))
                        .send()
                        .await
                        .context("carebus-api unreachable")?
                        .error_for_status()
                        .context("carebus-api refused the job settings")?
                        .json()
                        .await
                        .context("carebus-api returned unreadable job settings")?;
                    // Absent or null is English; the caller normalises whatever it reads.
                    Ok(v.pointer("/settings/language")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or(language::DEFAULT)
                        .to_string())
                })
            },
        );
        Arc::new(Self::new(fetch, CACHE_TTL))
    }

    fn new(fetch: Fetch, ttl: Duration) -> Self {
        Self {
            fetch,
            cache: Arc::new(Mutex::new(HashMap::new())),
            ttl,
            warned: Arc::new(AtomicBool::new(false)),
        }
    }

    /// [`Self::new`] over a stub fetch: the cache and the degradation, without an HTTP server.
    #[cfg(test)]
    fn with_fetcher(fetch: Fetch, ttl: Duration) -> Self {
        Self::new(fetch, ttl)
    }
}

impl LanguageSource for ApiLanguage {
    fn language(&self, scope: Option<Scope>) -> LanguageFuture {
        let Some(scope) = scope else {
            return Box::pin(async { language::DEFAULT.to_string() });
        };
        // A fresh value answers without a call; the lock is not held across an await.
        let fresh = {
            let cache = self.cache.lock().expect("language cache");
            cache.get(&scope).cloned()
        };
        if let Some((code, at)) = fresh
            && at.elapsed() < self.ttl
        {
            return Box::pin(async move { code });
        }
        let fetch = self.fetch.clone();
        let cache = self.cache.clone();
        let warned = self.warned.clone();
        Box::pin(async move {
            let fetched = fetch(scope.clone()).await;
            let mut cache = cache.lock().expect("language cache");
            match fetched {
                Ok(raw) => {
                    let code = language::normalise(Some(raw.as_str())).to_string();
                    cache.insert(scope, (code.clone(), Instant::now()));
                    code
                }
                Err(e) => {
                    // A dead API is asked once per ttl, not once per turn: the fallback is cached too.
                    let code = cache
                        .get(&scope)
                        .map(|(code, _)| code.clone())
                        .unwrap_or_else(|| language::DEFAULT.to_string());
                    if !warned.swap(true, Ordering::Relaxed) {
                        tracing::warn!(
                            error = %format!("{e:#}"),
                            "job language unavailable; fixed replies use the last known language or English"
                        );
                    }
                    cache.insert(scope, (code.clone(), Instant::now()));
                    code
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    /// A stub's answer to one fetch call.
    type Answer = Arc<dyn Fn(usize) -> anyhow::Result<String> + Send + Sync>;

    /// A fetch that counts its calls and answers with `answer(call_index)`.
    fn counting_fetch(calls: Arc<AtomicUsize>, answer: Answer) -> Fetch {
        Arc::new(
            move |_scope: Scope| -> BoxFuture<'static, anyhow::Result<String>> {
                let calls = calls.clone();
                let answer = answer.clone();
                Box::pin(async move { answer(calls.fetch_add(1, Ordering::SeqCst)) })
            },
        )
    }

    fn scope(job: &str) -> Scope {
        Scope {
            tenant: uuid::Uuid::new_v4(),
            job: job.into(),
        }
    }

    #[tokio::test]
    async fn the_daemon_language_client_caches_and_degrades() {
        let s = scope("customer_care_agent");
        // Two turns inside the window ask once; both read the fetched language.
        let calls = Arc::new(AtomicUsize::new(0));
        let api = ApiLanguage::with_fetcher(
            counting_fetch(
                calls.clone(),
                Arc::new(|_: usize| -> anyhow::Result<String> { Ok("pl".to_string()) }),
            ),
            Duration::from_secs(60),
        );
        assert_eq!(api.language(Some(s.clone())).await, "pl");
        assert_eq!(api.language(Some(s.clone())).await, "pl");
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // An expired entry and a failing API: the stale value, never a failed reply.
        let calls = Arc::new(AtomicUsize::new(0));
        let api = ApiLanguage::with_fetcher(
            counting_fetch(
                calls.clone(),
                Arc::new(|n: usize| -> anyhow::Result<String> {
                    if n == 0 {
                        Ok("pl".to_string())
                    } else {
                        Err(anyhow::anyhow!("carebus-api down"))
                    }
                }),
            ),
            Duration::ZERO,
        );
        assert_eq!(api.language(Some(s.clone())).await, "pl"); // seeds the cache
        assert_eq!(api.language(Some(s.clone())).await, "pl"); // fetched, failed, degraded
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        // A scope with nothing cached falls back to English.
        assert_eq!(api.language(Some(scope("website_chat"))).await, "en");
        // An unscoped bus is English and never calls.
        assert_eq!(api.language(None).await, "en");
        assert_eq!(calls.load(Ordering::SeqCst), 3);

        // Fixed values are normalised like every language read.
        assert_eq!(FixedLanguage::new("de-DE").language(None).await, "de");
        assert_eq!(FixedLanguage::new("xx").language(None).await, "en");
    }
}
