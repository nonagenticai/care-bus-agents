//! Cached OAuth client-credentials access tokens shared by the licence gate's service-account token and the
//! signup service-account tokens. Each caller keeps its own error type and text, reply requirements (a required
//! vs optional `access_token`), expiry floor and lock style; only the token-endpoint POST, the cache value and
//! the refresh-time arithmetic live here.

use std::time::{Duration, Instant};

use reqwest::StatusCode;
use serde::de::DeserializeOwned;

/// One client-credentials POST's result, before the caller maps it to its own error type.
pub(crate) enum TokenFetch<R> {
    Ok(R),
    Transport(reqwest::Error),
    Status(StatusCode),
    Decode(reqwest::Error),
}

/// POST `grant_type=client_credentials` with `client_id` / `client_secret` to `url` and read the JSON reply as `R`.
pub(crate) async fn fetch_client_credentials<R: DeserializeOwned>(
    http: &reqwest::Client,
    url: &str,
    client_id: &str,
    client_secret: &str,
) -> TokenFetch<R> {
    let resp = match http
        .post(url)
        .form(&[
            ("grant_type", "client_credentials"),
            ("client_id", client_id),
            ("client_secret", client_secret),
        ])
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(e) => return TokenFetch::Transport(e),
    };
    if !resp.status().is_success() {
        return TokenFetch::Status(resp.status());
    }
    match resp.json::<R>().await {
        Ok(reply) => TokenFetch::Ok(reply),
        Err(e) => TokenFetch::Decode(e),
    }
}

/// When a token fetched now stops being reused: its lifetime (or `default_lifetime`) less `margin`, never
/// sooner than `floor` after now.
pub(crate) fn refresh_at(
    expires_in: Option<u64>,
    default_lifetime: Duration,
    margin: Duration,
    floor: Duration,
) -> Instant {
    let lifetime = expires_in
        .map(Duration::from_secs)
        .unwrap_or(default_lifetime);
    Instant::now() + lifetime.saturating_sub(margin).max(floor)
}

/// An access token and the instant it stops being reused.
#[derive(Default)]
pub(crate) struct CachedToken(Option<(String, Instant)>);

impl CachedToken {
    pub(crate) const fn new() -> Self {
        Self(None)
    }

    /// The cached token while `now < refresh_at`.
    pub(crate) fn live(&self) -> Option<String> {
        match &self.0 {
            Some((token, refresh_at)) if Instant::now() < *refresh_at => Some(token.clone()),
            _ => None,
        }
    }

    /// Cache `token` until `refresh_at`.
    pub(crate) fn store(&mut self, token: String, refresh_at: Instant) {
        self.0 = Some((token, refresh_at));
    }

    /// Forget the cached token.
    pub(crate) fn clear(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_at_honours_the_floor() {
        // No floor: a lifetime at or under the margin refreshes immediately.
        let before = Instant::now();
        let at = refresh_at(
            Some(10),
            Duration::from_secs(60),
            Duration::from_secs(30),
            Duration::ZERO,
        );
        assert!(at >= before);
        assert!(at <= Instant::now());
        // Default lifetime when expires_in is absent.
        let before = Instant::now();
        let at = refresh_at(
            None,
            Duration::from_secs(60),
            Duration::from_secs(30),
            Duration::ZERO,
        );
        assert!(at >= before + Duration::from_secs(29));
        assert!(at <= Instant::now() + Duration::from_secs(31));
        // A one-second floor keeps the token for at least a second.
        let before = Instant::now();
        let at = refresh_at(
            Some(0),
            Duration::from_secs(60),
            Duration::from_secs(30),
            Duration::from_secs(1),
        );
        assert!(at >= before + Duration::from_secs(1));
        assert!(at <= Instant::now() + Duration::from_secs(2));
    }

    #[test]
    fn cached_token_is_live_until_its_refresh_instant_and_clear_forgets_it() {
        let mut cached = CachedToken::new();
        assert_eq!(cached.live(), None);
        cached.store("tok".into(), Instant::now() + Duration::from_secs(30));
        assert_eq!(cached.live().as_deref(), Some("tok"));
        cached.store("expired".into(), Instant::now());
        assert_eq!(cached.live(), None);
        cached.store("tok".into(), Instant::now() + Duration::from_secs(30));
        cached.clear();
        assert_eq!(cached.live(), None);
    }
}
