//! Live check for `LicencesAdmin`'s 401 retry (the #75 follow-up): the DEPLOYED licences service
//! refuses a request once, the cached service token is dropped, a fresh one is fetched from the live
//! Keycloak, and the same request is retried once and accepted.
//!
//! Ignored by default (`cargo nextest` skips it): it needs a port-forward to the `licenses` Service
//! and the secure-apps `care-bus-licenses-admin` client secret. The proxy below corrupts ONLY the
//! first request's bearer, so the 401 is the live service's own answer; every later request passes
//! through untouched. That is the only way to make the live service refuse a bearer without touching
//! its signing keys.
//!
//! ```sh
//! # From a host that can reach the cluster: a local port-forward to the licences Service.
//! ssh -L 8544:127.0.0.1:8544 <user>@<host> \
//!   "sudo KUBECONFIG=<kubeconfig> kubectl -n licenses port-forward svc/licenses 8544:8544"
//!
//! LICENCES_LIVE_URL=http://127.0.0.1:8544 \
//! LICENCES_LIVE_TOKEN_URL=https://auth.nonagentic.ai/realms/secure-apps/protocol/openid-connect/token \
//! LICENCES_LIVE_CLIENT_ID=care-bus-licenses-admin \
//! LICENCES_LIVE_CLIENT_SECRET=... \
//! cargo test -p carebus-api --test licences_live -- --ignored --nocapture
//! ```
//!
//! The secret comes from Secret `care-bus-licenses-admin` key `LICENSES_ADMIN_CLIENT_SECRET`; it is
//! used only as this process's environment and never printed.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use carebus_api::signup::config::{ClientCredentials, LicencesIssueConfig};
use carebus_api::signup::licences::LicencesAdmin;
use uuid::Uuid;

/// What the proxy saw: the bearer each request carried in, and the status it got back upstream.
#[derive(Default)]
struct Seen {
    bearers: Vec<String>,
    upstream: Vec<u16>,
}

#[derive(Clone)]
struct Proxy {
    live: String,
    http: reqwest::Client,
    seen: Arc<Mutex<Seen>>,
}

/// Forward every request to the live licences service; replace the FIRST bearer with a garbage value
/// so the live service answers its own 401, then pass every later request through untouched.
async fn forward(
    State(p): State<Proxy>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let path = uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
    let url = format!("{}{}", p.live.trim_end_matches('/'), path);
    let first = {
        let mut seen = p.seen.lock().expect("proxy state");
        seen.bearers.push(
            headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string(),
        );
        seen.bearers.len() == 1
    };
    let mut req = p.http.request(method, url).body(body.to_vec());
    if first {
        req = req.header(header::AUTHORIZATION, "Bearer invalid-live-check");
    } else if let Some(v) = headers.get(header::AUTHORIZATION) {
        req = req.header(header::AUTHORIZATION, v.clone());
    }
    if let Some(v) = headers.get("x-tenant-id") {
        req = req.header("x-tenant-id", v.clone());
    }
    let resp = match req.send().await {
        Ok(r) => r,
        Err(_) => return (StatusCode::BAD_GATEWAY, "proxy transport error").into_response(),
    };
    let status = resp.status();
    let body = resp.bytes().await.unwrap_or_default();
    p.seen
        .lock()
        .expect("proxy state")
        .upstream
        .push(status.as_u16());
    (
        StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY),
        body,
    )
        .into_response()
}

#[tokio::test]
#[ignore = "live: needs a port-forward to the licences Service and the SA secret in the environment"]
async fn a_live_licences_401_is_retried_with_a_fresh_token() {
    let (Ok(live), Ok(token_url), Ok(client_id), Ok(client_secret)) = (
        std::env::var("LICENCES_LIVE_URL"),
        std::env::var("LICENCES_LIVE_TOKEN_URL"),
        std::env::var("LICENCES_LIVE_CLIENT_ID"),
        std::env::var("LICENCES_LIVE_CLIENT_SECRET"),
    ) else {
        panic!(
            "set LICENCES_LIVE_URL, LICENCES_LIVE_TOKEN_URL, LICENCES_LIVE_CLIENT_ID and \
             LICENCES_LIVE_CLIENT_SECRET to run the live check"
        );
    };

    let seen = Arc::new(Mutex::new(Seen::default()));
    let router = Router::new().fallback(forward).with_state(Proxy {
        live,
        http: reqwest::Client::new(),
        seen: seen.clone(),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind the proxy");
    let addr = listener.local_addr().expect("proxy address");
    tokio::spawn(async move {
        axum::serve(listener, router)
            .await
            .expect("serve the proxy");
    });

    let cfg = LicencesIssueConfig {
        creds: ClientCredentials {
            token_url,
            client_id,
            client_secret,
        },
        url: format!("http://{addr}"),
        owner_key: "care-bus".into(),
        app_key: "care-bus".into(),
        plan_code: "standard".into(),
        subject_realm: "care-bus".into(),
        bundle_key: "care-bus".into(),
        bundle_plans: vec!["standard".into()],
    };
    let admin = LicencesAdmin::new(&cfg, reqwest::Client::new());
    let got = admin.bundle_licence(Uuid::new_v4()).await;

    let seen = seen.lock().expect("proxy state");
    eprintln!(
        "upstream statuses {:?}; bearer lengths {:?}",
        seen.upstream,
        seen.bearers.iter().map(String::len).collect::<Vec<_>>()
    );
    assert_eq!(
        seen.bearers.len(),
        2,
        "one refused request and exactly one retry"
    );
    assert_eq!(
        seen.upstream.len(),
        2,
        "both requests reached the live service"
    );
    assert_eq!(
        seen.upstream[0], 401,
        "the live service refused the corrupted bearer"
    );
    assert!(
        matches!(seen.upstream[1], 200..=299 | 404),
        "the retry's fresh token was accepted (status {})",
        seen.upstream[1]
    );
    // `assert!`, not `assert_ne!`: the latter Debug-prints both live bearers on failure.
    assert!(
        seen.bearers[0] != seen.bearers[1],
        "the retry carries a fresh bearer"
    );
    match got {
        Ok(None) => {}
        Ok(Some(_)) => panic!("a random tenant must not hold a bundle licence"),
        Err(e) => assert_ne!(
            e.status,
            Some(401),
            "the retry must not be another 401: {e}"
        ),
    }
}
