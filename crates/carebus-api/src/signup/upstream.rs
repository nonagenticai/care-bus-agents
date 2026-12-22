//! Client-credentials tokens for the signup's service accounts and the error every upstream admin call returns
//! (agent `service_token.rs`). Never carries a secret or a URL (a lookup's URL carries the requester's address).
use std::time::Duration;

use reqwest::StatusCode;
use serde::Deserialize;
use tokio::sync::Mutex;

use crate::oauth::CachedToken;
use crate::signup::config::ClientCredentials;

const EXPIRY_MARGIN: Duration = Duration::from_secs(30);
const DEFAULT_LIFETIME: Duration = Duration::from_secs(60);

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct UpstreamError {
    pub status: Option<u16>,
    pub message: String,
}

impl UpstreamError {
    pub fn new(status: Option<u16>, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    pub fn status(what: &str, status: StatusCode) -> Self {
        Self::new(
            Some(status.as_u16()),
            format!("{what} failed: HTTP {status}"),
        )
    }

    /// ⛔ NEVER `{e}`: reqwest's message carries the request URL (and so `users?email=…`).
    pub fn transport(what: &str, e: &reqwest::Error) -> Self {
        let kind = if e.is_timeout() {
            "timed out"
        } else if e.is_connect() {
            "could not connect"
        } else if e.is_decode() {
            "the response body could not be decoded"
        } else if e.is_body() {
            "the body could not be read"
        } else if e.is_redirect() {
            "too many redirects"
        } else if e.is_request() {
            "the request could not be sent"
        } else {
            "transport error"
        };
        Self::new(None, format!("{what} failed: {kind}"))
    }
}

/// Accept a 2xx response; otherwise map it to an [`UpstreamError`] naming `what` and its status.
pub(crate) fn ensure_success(what: &str, resp: &reqwest::Response) -> Result<(), UpstreamError> {
    if resp.status().is_success() {
        Ok(())
    } else {
        Err(UpstreamError::status(what, resp.status()))
    }
}

/// `s` percent-encoded for a query value or a path segment: every byte except the RFC 3986 unreserved characters.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    expires_in: Option<u64>,
}

/// One service account's access token, fetched with the client-credentials grant and cached.
pub struct ServiceToken {
    creds: ClientCredentials,
    http: reqwest::Client,
    cached: Mutex<CachedToken>,
}

impl ServiceToken {
    pub fn new(creds: &ClientCredentials, http: reqwest::Client) -> Self {
        Self {
            creds: creds.clone(),
            http,
            cached: Mutex::new(CachedToken::new()),
        }
    }

    /// Drop the cached token: the next [`Self::get`] fetches a new one (the old one was refused).
    pub async fn forget(&self) {
        self.cached.lock().await.clear();
    }

    pub async fn get(&self) -> Result<String, UpstreamError> {
        let mut c = self.cached.lock().await;
        if let Some(token) = c.live() {
            return Ok(token);
        }
        let what = "service-account token request";
        let t: TokenResponse = match crate::oauth::fetch_client_credentials(
            &self.http,
            self.creds.token_url.as_str(),
            &self.creds.client_id,
            &self.creds.client_secret,
        )
        .await
        {
            crate::oauth::TokenFetch::Ok(t) => t,
            crate::oauth::TokenFetch::Transport(e) => {
                return Err(UpstreamError::transport(what, &e));
            }
            crate::oauth::TokenFetch::Status(status) => {
                return Err(UpstreamError::status(what, status));
            }
            crate::oauth::TokenFetch::Decode(e) => {
                return Err(UpstreamError::transport(
                    "service-account token response",
                    &e,
                ));
            }
        };
        let token = t.access_token.filter(|s| !s.is_empty()).ok_or_else(|| {
            UpstreamError::new(None, "service-account token response has no access_token")
        })?;
        let until = crate::oauth::refresh_at(
            t.expires_in,
            DEFAULT_LIFETIME,
            EXPIRY_MARGIN,
            Duration::ZERO,
        );
        c.store(token.clone(), until);
        Ok(token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_transport_error_names_no_url_and_no_query() {
        let e = reqwest::Client::new()
            .get("http://127.0.0.1:1/admin/realms/care-bus/users?email=ann%40globex.com&exact=true")
            .send()
            .await
            .unwrap_err();
        assert!(e.to_string().contains("ann%40globex.com"), "{e}");
        let m = UpstreamError::transport("keycloak user lookup by email", &e).message;
        assert!(
            !m.contains("globex") && !m.contains("127.0.0.1") && !m.contains('?'),
            "{m}"
        );
    }

    #[test]
    fn encode_keeps_only_unreserved() {
        assert_eq!(encode("a+b@c.d e/f"), "a%2Bb%40c.d%20e%2Ff");
    }
}
