//! Where carebus-api may send a request on a customer's behalf. Two separate destination guards live here:
//!
//! - The source/webhook guard ([`pinned_builder`], [`check_url`], [`check_addrs`]): public internet addresses
//!   only — never loopback, private, link-local, CGNAT (the tailnet), cluster or LAN names. Used on save for
//!   every source URL and again, after DNS resolution, before every outbound call (api test-connection, the
//!   webhook/source guards, the laya gates call, the tenant's qualify client).
//! - The tenant-services destination policy (`docs/contracts/tenant-services/v1/destination-policy.json`,
//!   [`service_check_and_pin`], [`service_client`], [`service_validate_destination`]): HTTPS only; allows public
//!   unicast, RFC1918, Tailscale 100.64.0.0/10, IPv6 ULA, `*.internal` and `api.nonagentic.ai`; refuses loopback,
//!   link-local/metadata, unspecified, multicast and reserved/non-public ranges; refuses bare host `internal`;
//!   DNS is resolved, every address checked and the connection pinned to a checked address at connect.
//!
//! The two guards are separate: neither is reused or weakened for the other.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use serde::Serialize;
use serde_json::Value;

/// Why a target was refused. The text is safe to show; it never contains the URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Refused(pub &'static str);

const PRIVATE: &str = "the host is a private, loopback, link-local or CGNAT address";

/// Hostname suffixes that name hosts inside the cluster, the tailnet or a LAN.
const INTERNAL_SUFFIXES: [&str; 7] = [
    ".internal",
    ".svc",
    ".cluster.local",
    ".local",
    ".localhost",
    ".lan",
    ".home.arpa",
];

/// Dotless names (`localhost`, `minio`) and names under an internal suffix. Case-insensitive,
/// trailing dots ignored.
pub fn internal_hostname(host: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    !h.contains('.')
        || INTERNAL_SUFFIXES
            .iter()
            .any(|s| h.ends_with(s) || h == s[1..])
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback() // 127/8
        || ip.is_private() // 10/8, 172.16/12, 192.168/16
        || ip.is_link_local() // 169.254/16 (cloud metadata)
        || ip.is_broadcast()
        || ip.is_multicast() // 224/4
        || ip.is_documentation() // 192.0.2/24, 198.51.100/24, 203.0.113/24
        || a == 0 // 0/8 "this network"
        || (a == 100 && (64..=127).contains(&b)) // 100.64/10 CGNAT (the tailnet)
        || (a == 192 && b == 0 && c == 0) // 192.0.0/24 IETF protocol assignments
        || (a == 192 && b == 88 && c == 99) // 192.88.99/24 6to4 relay anycast (deprecated)
        || (a == 198 && (b == 18 || b == 19)) // 198.18/15 benchmarking
        || a >= 240) // 240/4 reserved
}

/// 64:ff9b::/96 NAT64 embeds an IPv4 address in its last 32 bits.
fn nat64_embedded(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = ip.segments();
    (s[0] == 0x0064 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0]).then_some(Ipv4Addr::new(
        (s[6] >> 8) as u8,
        s[6] as u8,
        (s[7] >> 8) as u8,
        s[7] as u8,
    ))
}

fn public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return public_v4(v4); // ::ffff:a.b.c.d
    }
    if let Some(v4) = nat64_embedded(ip) {
        return public_v4(v4); // 64:ff9b::/96 NAT64
    }
    let s = ip.segments();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00 // fc00::/7 unique local
        || (s[0] & 0xffc0) == 0xfe80 // fe80::/10 link local
        || (s[0] == 0x0100 && s[1] == 0 && s[2] == 0 && s[3] == 0) // 100::/64 discard-only
        || (s[0] == 0x2001 && s[1] == 0x0db8) // 2001:db8::/32 documentation
        || s[0] == 0x2002 // 2002::/16 6to4 embeds an IPv4 address that is not checked
        || (s[0] == 0x2001 && s[1] == 0) // 2001::/32 Teredo embeds an IPv4 address that is not checked
        || (s[0] & 0xffc0) == 0xfec0 // fec0::/10 site-local
        || s[0..6] == [0, 0, 0, 0, 0, 0]) // ::/96 IPv4-compatible (deprecated), incl. ::a.b.c.d
}

/// True only for addresses on the public internet.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => public_v6(v6),
    }
}

/// 127/8 and ::1 only: the test-only loopback allowance never opens any other range.
pub fn is_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|m| m.is_loopback()),
    }
}

fn allowed(ip: IpAddr, allow_loopback: bool) -> bool {
    is_public(ip) || (allow_loopback && is_loopback(ip))
}

/// Syntax and literal-address rules: http(s), a host, no userinfo, no fragment, not an internal name, not a
/// non-public literal IP (decimal, hex and mapped forms are normalised by the URL parser first).
pub fn check_url(raw: &str, allow_loopback: bool) -> Result<reqwest::Url, Refused> {
    let url = reqwest::Url::parse(raw.trim()).map_err(|_| Refused("not a valid URL"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Refused("only http and https URLs are allowed"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Refused(
            "a URL must not carry credentials; use the credentials field",
        ));
    }
    if url.fragment().is_some() {
        return Err(Refused("a URL must not have a #fragment"));
    }
    let host = url.host_str().ok_or(Refused("the URL has no host"))?;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    match bare.parse::<IpAddr>() {
        Ok(ip) if !allowed(ip, allow_loopback) => return Err(Refused(PRIVATE)),
        Ok(_) => {}
        Err(_) if internal_hostname(host) => {
            return Err(Refused(
                "the host is an internal name (*.internal, *.svc, *.local or dotless)",
            ));
        }
        Err(_) => {}
    }
    Ok(url)
}

/// `check_url` + [`pinned_builder`]: the one way an outbound call to a tenant-supplied URL gets its client.
pub async fn check_and_pin(
    raw: &str,
    allow_loopback: bool,
) -> Result<(reqwest::Url, reqwest::ClientBuilder), Refused> {
    let url = check_url(raw, allow_loopback)?;
    let builder = pinned_builder(&url, allow_loopback).await?;
    Ok((url, builder))
}

/// [`pinned_builder`]'s refusal when the host has no address (or the lookup timed out): a network failure, not a
/// policy refusal.
pub const UNRESOLVED: Refused = Refused("the host name does not resolve");

/// A host name to resolve once, or a literal address that needs no lookup.
enum ResolvedHost {
    Literal,
    Answers(String, Vec<SocketAddr>),
}

/// Resolve a host name's socket addresses once (bounded by [`FETCH_TIMEOUT`]). `Err(UNRESOLVED)`
/// when the lookup fails, times out or returns no address.
pub(crate) async fn resolve_host_addrs(host: &str, port: u16) -> Result<Vec<SocketAddr>, Refused> {
    let addrs: Vec<SocketAddr> =
        match tokio::time::timeout(FETCH_TIMEOUT, tokio::net::lookup_host((host, port))).await {
            Ok(Ok(a)) => a.collect(),
            _ => return Err(UNRESOLVED),
        };
    if addrs.is_empty() {
        return Err(UNRESOLVED);
    }
    Ok(addrs)
}

/// Resolve `url`'s host exactly once (bounded by [`FETCH_TIMEOUT`]); a literal IP needs no lookup.
/// `Err(UNRESOLVED)` when the name has no address or the lookup timed out.
async fn resolve_host(url: &reqwest::Url) -> Result<ResolvedHost, Refused> {
    let host = url
        .host_str()
        .ok_or(Refused("the URL has no host"))?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    if host.parse::<IpAddr>().is_ok() {
        return Ok(ResolvedHost::Literal);
    }
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs = resolve_host_addrs(&host, port).await?;
    Ok(ResolvedHost::Answers(host, addrs))
}

/// A client builder for calls to `url` (already passed `check_url`): no proxy, no redirects, and for a host name
/// one lookup (bounded by [`FETCH_TIMEOUT`]) whose every answer passes `check_addrs`, the connection pinned to the
/// checked address (no second lookup, so DNS rebinding cannot swap it). [`UNRESOLVED`] when the name has no address.
pub async fn pinned_builder(
    url: &reqwest::Url,
    allow_loopback: bool,
) -> Result<reqwest::ClientBuilder, Refused> {
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy();
    if let ResolvedHost::Answers(host, addrs) = resolve_host(url).await? {
        let pinned = check_addrs(&addrs, allow_loopback)?;
        builder = builder.resolve(&host, pinned);
    }
    Ok(builder)
}

// ---- Service destination mode ---------------------------------------------------------------
//
// The tenant-services destination policy (docs/contracts/tenant-services/v1/destination-policy.json) is a
// SEPARATE guard from the webhook/source guard above: HTTPS only, public unicast plus RFC1918, Tailscale
// 100.64.0.0/10, IPv6 ULA fc00::/7, `*.internal` and `api.nonagentic.ai`; loopback, link-local/metadata,
// unspecified and multicast are refused. Refuse rules win over allow rules, IPv4-mapped IPv6 is evaluated as
// IPv4, URL checks (scheme, credentials) run first, and the connection is pinned to the checked address.

/// Why the service destination policy refused a URL or address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct ServiceDenied {
    pub reason_code: &'static str,
    pub message: &'static str,
}

impl ServiceDenied {
    pub fn detail(self) -> String {
        self.message.to_string()
    }
}

const SVC_LOOPBACK: ServiceDenied = ServiceDenied {
    reason_code: "loopback",
    message: "address is 127.0.0.0/8, ::1 or an IPv4-mapped loopback",
};
const SVC_LINK_LOCAL: ServiceDenied = ServiceDenied {
    reason_code: "link_local",
    message: "address is link-local (169.254.0.0/16 or fe80::/10), including 169.254.169.254",
};
const SVC_IPV6_METADATA: ServiceDenied = ServiceDenied {
    reason_code: "ipv6_metadata",
    message: "address is fd00:ec2::254",
};
const SVC_UNSPECIFIED: ServiceDenied = ServiceDenied {
    reason_code: "unspecified",
    message: "address is 0.0.0.0/8 or ::",
};
const SVC_MULTICAST: ServiceDenied = ServiceDenied {
    reason_code: "multicast",
    message: "address is IPv4 224.0.0.0/4 or IPv6 ff00::/8",
};
const SVC_NOT_PUBLIC: ServiceDenied = ServiceDenied {
    reason_code: "not_public",
    message: "address is not a globally routable unicast address (reserved, documentation, benchmarking, broadcast, IPv6-compatible, Teredo, 6to4 or site-local range)",
};
const SVC_HOST_NOT_ALLOWED: ServiceDenied = ServiceDenied {
    reason_code: "host_not_allowed",
    message: "host name is not allowed: only api.nonagentic.ai, the .internal suffix, or a host resolving to an allowed address; bare host internal is refused",
};
const SVC_INSECURE_SCHEME: ServiceDenied = ServiceDenied {
    reason_code: "insecure_scheme",
    message: "URL scheme is not https",
};
const SVC_CREDENTIALS: ServiceDenied = ServiceDenied {
    reason_code: "credentials_in_url",
    message: "URL carries userinfo; credentials belong only in the write-only token field",
};
const SVC_INVALID_URL: ServiceDenied = ServiceDenied {
    reason_code: "invalid_url",
    message: "URL is not an absolute https URL (parse error, whitespace, missing host) or carries a fragment; a query string is allowed and preserved",
};
const SVC_UNRESOLVED: ServiceDenied = ServiceDenied {
    reason_code: "unresolved_host",
    message: "host name did not resolve",
};
const SVC_REDIRECT: ServiceDenied = ServiceDenied {
    reason_code: "redirect_not_allowed",
    message: "destination answered a 3xx; redirects are not followed",
};

/// Decide one address under the service destination policy. Returns the allow reason code, or the
/// refused reason code with its message. Refuse rules are checked before allow rules.
pub fn service_ip_decision(
    ip: IpAddr,
    allow_loopback: bool,
) -> Result<&'static str, ServiceDenied> {
    // IPv4-mapped IPv6 is evaluated as IPv4 (destination-policy: ipv4_mapped_ipv6), and NAT64
    // 64:ff9b::/96 as its embedded IPv4 address.
    if let IpAddr::V6(v6) = ip {
        if let Some(v4) = v6.to_ipv4_mapped() {
            return service_ip_decision(IpAddr::V4(v4), allow_loopback);
        }
        if let Some(v4) = nat64_embedded(v6) {
            return service_ip_decision(IpAddr::V4(v4), allow_loopback);
        }
    }
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, _, _] = v4.octets();
            if v4.is_loopback() {
                return if allow_loopback {
                    Ok("allowed_loopback_test")
                } else {
                    Err(SVC_LOOPBACK)
                };
            }
            if v4.is_link_local() {
                return Err(SVC_LINK_LOCAL);
            }
            if a == 0 {
                return Err(SVC_UNSPECIFIED);
            }
            if v4.is_multicast() {
                return Err(SVC_MULTICAST);
            }
            if v4.is_private() {
                Ok("allowed_private_rfc1918")
            } else if a == 100 && (64..=127).contains(&b) {
                Ok("allowed_tailscale")
            } else if public_v4(v4) {
                Ok("allowed_public_unicast")
            } else {
                Err(SVC_NOT_PUBLIC)
            }
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback() {
                return if allow_loopback {
                    Ok("allowed_loopback_test")
                } else {
                    Err(SVC_LOOPBACK)
                };
            }
            let s = v6.segments();
            if (s[0] & 0xffc0) == 0xfe80 {
                return Err(SVC_LINK_LOCAL);
            }
            if s == [0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254] {
                return Err(SVC_IPV6_METADATA);
            }
            if v6.is_unspecified() {
                return Err(SVC_UNSPECIFIED);
            }
            if v6.is_multicast() {
                return Err(SVC_MULTICAST);
            }
            if (s[0] & 0xfe00) == 0xfc00 {
                Ok("allowed_ipv6_ula")
            } else if public_v6(v6) {
                Ok("allowed_public_unicast")
            } else {
                Err(SVC_NOT_PUBLIC)
            }
        }
    }
}

/// The allow reason code reported for a host + an allowed address: the host rules take precedence in the
/// explanation (`api.nonagentic.ai`, `*.internal`), then the address class.
pub fn service_allow_reason(host: &str, ip: IpAddr, allow_loopback: bool) -> &'static str {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    let bare = h.trim_start_matches('[').trim_end_matches(']');
    if bare == "api.nonagentic.ai" {
        return "allowed_api_nonagentic";
    }
    if bare.ends_with(".internal") {
        return "allowed_internal_suffix";
    }
    service_ip_decision(ip, allow_loopback).unwrap_or("allowed_public_unicast")
}

/// Service-policy URL checks: https only, no userinfo, no fragment, no whitespace (a query string is
/// allowed and preserved), bare host `internal` refused (`host_not_allowed`), and a literal address
/// must pass [`service_ip_decision`]. Host names are checked after resolution (every answer).
pub fn service_check_url(raw: &str, allow_loopback: bool) -> Result<reqwest::Url, ServiceDenied> {
    if raw.chars().any(char::is_whitespace) {
        return Err(SVC_INVALID_URL);
    }
    let url = reqwest::Url::parse(raw).map_err(|_| SVC_INVALID_URL)?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(SVC_CREDENTIALS);
    }
    if url.scheme() != "https" && !(allow_loopback && url.scheme() == "http") {
        return Err(SVC_INSECURE_SCHEME);
    }
    if url.fragment().is_some() {
        return Err(SVC_INVALID_URL);
    }
    let host = url.host_str().ok_or(SVC_INVALID_URL)?;
    let trimmed = host.trim_end_matches('.');
    let bare = trimmed.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<IpAddr>() {
        service_ip_decision(ip, allow_loopback)?;
    } else if trimmed.eq_ignore_ascii_case("internal") {
        // Only the `.internal` suffix is admitted; bare host `internal` is refused.
        return Err(SVC_HOST_NOT_ALLOWED);
    }
    Ok(url)
}

/// Every resolved answer must pass the service destination policy; returns the address to pin.
pub fn service_check_addrs(
    addrs: &[SocketAddr],
    allow_loopback: bool,
) -> Result<SocketAddr, ServiceDenied> {
    let first = *addrs.first().ok_or(SVC_UNRESOLVED)?;
    for a in addrs {
        service_ip_decision(a.ip(), allow_loopback)?;
    }
    Ok(first)
}

/// The connect-time check for a name that was resolved at save/probe time (`initial`) and again at connect
/// (`connect`): if the connect answers contain a refused address the decision is `dns_rebinding`. Production
/// pins the connection to the checked address, so a second resolution never happens; this function is the
/// policy's statement of the rebinding vector and is exercised by the contract-vector tests.
pub fn service_connect_decision(
    initial: &[SocketAddr],
    connect: &[SocketAddr],
    allow_loopback: bool,
) -> Result<SocketAddr, ServiceDenied> {
    let pinned = service_check_addrs(initial, allow_loopback)?;
    if connect.is_empty() {
        return Ok(pinned);
    }
    if connect
        .iter()
        .any(|a| service_ip_decision(a.ip(), allow_loopback).is_err())
    {
        return Err(ServiceDenied {
            reason_code: "dns_rebinding",
            message: "address changed between resolution and connect and the connect address is refused",
        });
    }
    Ok(*connect.first().unwrap_or(&pinned))
}

/// The destination-policy response-status rule: a 3xx is refused `redirect_not_allowed` (redirects
/// are never followed). Other statuses are left to the caller.
pub fn service_status_decision(status: u16) -> Result<(), ServiceDenied> {
    if (300..400).contains(&status) {
        Err(SVC_REDIRECT)
    } else {
        Ok(())
    }
}

/// Validate a destination URL and, for a host name that resolves, every resolved address (service policy).
/// An unresolvable name is not a policy refusal (the probe reports it unreachable).
pub async fn service_validate_destination(
    raw: &str,
    allow_loopback: bool,
) -> Result<reqwest::Url, ServiceDenied> {
    let url = service_check_url(raw, allow_loopback)?;
    if let Ok(ResolvedHost::Answers(_, addrs)) = resolve_host(&url).await {
        service_check_addrs(&addrs, allow_loopback)?;
    }
    Ok(url)
}

/// The service-destination counterpart of [`check_and_pin`]: URL policy, one resolution whose every
/// address passes the service policy, and a client builder pinned to a checked address with redirects
/// refused and no proxy.
pub async fn service_check_and_pin(
    raw: &str,
    allow_loopback: bool,
) -> Result<(reqwest::Url, reqwest::ClientBuilder), ServiceDenied> {
    let url = service_check_url(raw, allow_loopback)?;
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy();
    match resolve_host(&url).await {
        Ok(ResolvedHost::Literal) => {}
        Ok(ResolvedHost::Answers(host, addrs)) => {
            let pinned = service_check_addrs(&addrs, allow_loopback)?;
            builder = builder.resolve(&host, pinned);
        }
        Err(_) => return Err(SVC_UNRESOLVED),
    }
    Ok((url, builder))
}

/// [`service_check_and_pin`] built into a client: URL policy, resolved and pinned connect, redirects
/// refused, no proxy, with an optional default timeout. Every outbound call to a tenant-chosen service
/// destination (including strata overrides and the deployment strata URL) goes through this or its
/// equivalent.
pub async fn service_client(
    raw: &str,
    allow_loopback: bool,
    timeout: Option<std::time::Duration>,
) -> Result<reqwest::Client, ServiceDenied> {
    let (_, builder) = service_check_and_pin(raw, allow_loopback).await?;
    let builder = match timeout {
        Some(t) => builder.timeout(t),
        None => builder,
    };
    builder.build().map_err(|_| SVC_INVALID_URL)
}

/// After DNS: every answer must be allowed (one private answer refuses the host). Returns the address to pin.
pub fn check_addrs(addrs: &[SocketAddr], allow_loopback: bool) -> Result<SocketAddr, Refused> {
    let first = *addrs
        .first()
        .ok_or(Refused("the host name does not resolve"))?;
    if addrs.iter().any(|a| !allowed(a.ip(), allow_loopback)) {
        return Err(Refused(
            "the host name resolves to a private, loopback, link-local or CGNAT address",
        ));
    }
    Ok(first)
}

pub const FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
pub const MAX_SAMPLE_BYTES: usize = 256 * 1024;
const EXCERPT_CHARS: usize = 2000;
const REDACTED: &str = "[redacted]";

/// How the stored credential is presented.
pub enum Auth<'a> {
    None,
    Bearer(&'a str),
    Header(&'a str, &'a str),
}

#[derive(Debug, Serialize)]
pub struct ApiSample {
    pub ok: bool,
    pub status: Option<u16>,
    pub detail: String,
    pub sample: Value,
    pub fields: Vec<String>,
    pub truncated: bool,
}

impl ApiSample {
    fn failed(detail: &str) -> Self {
        Self {
            ok: false,
            status: None,
            detail: detail.into(),
            sample: Value::Null,
            fields: Vec::new(),
            truncated: false,
        }
    }
}

/// The first item of a JSON array, a JSON object as is, other JSON as is, else the first 2000 characters as text.
/// `fields` are the sample's top-level keys, sorted.
pub fn sample_of(body: &[u8]) -> (Value, Vec<String>) {
    let sample = match serde_json::from_slice::<Value>(body) {
        Ok(Value::Array(a)) => a.into_iter().next().unwrap_or(Value::Null),
        Ok(v) => v,
        Err(_) => Value::String(
            String::from_utf8_lossy(body)
                .chars()
                .take(EXCERPT_CHARS)
                .collect(),
        ),
    };
    // sorted: the order is the same whether or not serde_json keeps insertion order
    let mut fields: Vec<String> = sample
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    fields.sort();
    (sample, fields)
}

/// ONE GET to `raw` with the credential.
/// - The host is checked by `check_url`, resolved once, every answer checked by `check_addrs`, and the
///   connection pinned to the checked address (no second lookup, so DNS rebinding cannot swap it).
/// - No proxy, no redirects, 5 s timeout, body capped at 256 KiB.
/// - `Err` only for a refused target. Network failures are `Ok` with `ok: false` and never echo the URL.
pub async fn fetch_sample(
    raw: &str,
    auth: Auth<'_>,
    allow_loopback: bool,
) -> Result<ApiSample, Refused> {
    // ONE 5 s deadline for DNS + connect + request + body, not 5 s per phase.
    match tokio::time::timeout(FETCH_TIMEOUT, fetch_inner(raw, auth, allow_loopback)).await {
        Ok(r) => r,
        Err(_) => Ok(ApiSample::failed("timed out after 5 s")),
    }
}

/// Replaces every occurrence of `secret` with `[redacted]`: in text, in JSON string values and in object keys.
pub fn redact(v: Value, secret: &str) -> Value {
    if secret.is_empty() {
        return v;
    }
    match v {
        Value::String(s) => Value::String(s.replace(secret, REDACTED)),
        Value::Array(a) => Value::Array(a.into_iter().map(|x| redact(x, secret)).collect()),
        Value::Object(o) => Value::Object(
            o.into_iter()
                .map(|(k, x)| (k.replace(secret, REDACTED), redact(x, secret)))
                .collect(),
        ),
        other => other,
    }
}

async fn fetch_inner(
    raw: &str,
    auth: Auth<'_>,
    allow_loopback: bool,
) -> Result<ApiSample, Refused> {
    let secret: String = match &auth {
        Auth::None => String::new(),
        Auth::Bearer(t) | Auth::Header(_, t) => (*t).to_string(),
    };
    let (url, builder) = match check_and_pin(raw, allow_loopback).await {
        Ok(p) => p,
        Err(UNRESOLVED) => return Ok(ApiSample::failed(UNRESOLVED.0)),
        Err(r) => return Err(r),
    };
    let client = builder
        .build()
        .map_err(|_| Refused("the HTTP client could not be built"))?;
    let mut req = client.get(url);
    match auth {
        Auth::None => {}
        Auth::Bearer(t) => req = req.bearer_auth(t),
        Auth::Header(name, value) => req = req.header(name, value),
    }
    let mut resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            let detail = if e.is_timeout() {
                "timed out after 5 s"
            } else if e.is_builder() {
                "the request could not be built (check the header name)"
            } else {
                "unreachable"
            };
            return Ok(ApiSample::failed(detail));
        }
    };
    let status = resp.status();
    let mut body: Vec<u8> = Vec::new();
    let mut truncated = false;
    loop {
        match resp.chunk().await {
            Ok(Some(c)) => {
                let room = MAX_SAMPLE_BYTES - body.len();
                if c.len() > room {
                    body.extend_from_slice(&c[..room]);
                    truncated = true;
                    break;
                }
                body.extend_from_slice(&c);
            }
            Ok(None) => break,
            Err(_) => {
                truncated = true; // timed out or broke mid-body: show what arrived
                break;
            }
        }
    }
    // Scrub before sampling (a secret cut by the excerpt limit would survive as a prefix), then again on the
    // parsed value (a secret that was JSON-escaped in the body).
    if !secret.is_empty() {
        let text = String::from_utf8_lossy(&body).replace(&secret, REDACTED);
        body = text.into_bytes();
    }
    let (sample, _) = sample_of(&body);
    let sample = redact(sample, &secret);
    let mut fields: Vec<String> = sample
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    fields.sort();
    let detail = if status.is_success() {
        "reachable"
    } else if status.is_redirection() {
        "answered with a redirect, which is not followed"
    } else {
        "answered with an error status"
    };
    Ok(ApiSample {
        ok: status.is_success(),
        status: Some(status.as_u16()),
        detail: detail.into(),
        sample,
        fields,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_and_reserved_ranges_are_not_public() {
        for ip in [
            "127.0.0.1",
            "127.255.0.9",
            "10.0.0.1",
            "10.255.255.255",
            "172.16.0.1",
            "172.31.9.9",
            "192.168.1.119",
            "169.254.169.254",
            "100.64.0.1",
            "100.64.0.7",
            "100.127.255.255",
            "0.0.0.0",
            "0.1.2.3",
            "255.255.255.255",
            "224.0.0.1",
            "240.0.0.1",
            "192.0.0.8",
            "192.88.99.1",
            "198.18.0.1",
            "198.51.100.7",
            "203.0.113.7",
            "192.0.2.1",
            "::1",
            "::",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "fec0::1",
            "100::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.1.2.3",
            "::ffff:169.254.169.254",
            "64:ff9b::a9fe:a9fe",
            "2001:db8::1",
            "::127.0.0.1",
            "2002:7f00:1::1",                       // 6to4 embedding 127.0.0.1
            "2002:0a00:0001::",                     // 6to4 embedding 10.0.0.1
            "2002:808:808::1", // 6to4 even embedding a public v4: not routable here
            "2001::1",         // Teredo
            "2001:0:4136:e378:8000:63bf:3fff:fdd2", // Teredo
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip} must be refused");
        }
    }

    #[test]
    fn public_addresses_pass() {
        for ip in [
            "1.1.1.1",
            "217.160.28.34",
            "100.63.255.255",
            "100.128.0.1",
            "172.32.0.1",
            "2a00:1450:4001::1",
            "::ffff:8.8.8.8",
            "64:ff9b::808:808",
        ] {
            assert!(is_public(ip.parse().unwrap()), "{ip} is public");
        }
    }

    #[test]
    fn internal_names() {
        for h in [
            "localhost",
            "minio",
            "postgres.internal",
            "carebus-api.some-ns.svc",
            "x.svc.cluster.local",
            "printer.local",
            "API.INTERNAL.",
            "internal",
        ] {
            assert!(internal_hostname(h), "{h}");
        }
        for h in ["api.example.com", "internal.example.com", "svc.example.org"] {
            assert!(!internal_hostname(h), "{h}");
        }
    }

    #[test]
    fn check_url_refuses_internal_and_private_targets() {
        for u in [
            "http://127.0.0.1:9/x",
            "http://10.0.0.1/x",
            "http://169.254.169.254/latest/meta-data",
            "http://100.64.0.1/",
            "http://[::1]/",
            "http://[::ffff:10.0.0.1]/",
            "http://2130706433/",
            "http://0x7f.1/",
            "http://api.internal/x",
            "http://carebus-api.some-ns.svc/x",
            "http://x.svc.cluster.local/",
            "http://localhost/x",
            "http://minio:9000/",
            "ftp://example.com/x",
            "http://user:pw@example.com/",
            "https://example.com/#frag",
            "not a url",
        ] {
            assert!(check_url(u, false).is_err(), "{u} must be refused");
        }
        assert!(check_url("https://api.example.com/v2/customers?page=1", false).is_ok());
        assert!(
            check_url("http://127.0.0.1:9/x", true).is_ok(),
            "the test-only loopback allowance"
        );
        assert!(
            check_url("http://10.0.0.1/x", true).is_err(),
            "...opens nothing else"
        );
        assert!(check_url("http://localhost/x", true).is_err());
    }

    #[test]
    fn every_resolved_address_must_be_public() {
        let a = |s: &str| s.parse::<SocketAddr>().unwrap();
        assert_eq!(
            check_addrs(&[a("93.184.216.34:443")], false),
            Ok(a("93.184.216.34:443"))
        );
        assert!(
            check_addrs(&[a("93.184.216.34:443"), a("10.0.0.5:443")], false).is_err(),
            "one private answer refuses the host"
        );
        assert!(check_addrs(&[a("[::1]:443")], false).is_err());
        assert!(check_addrs(&[], false).is_err());
        assert!(check_addrs(&[a("127.0.0.1:80")], true).is_ok());
        assert!(check_addrs(&[a("192.168.1.1:80")], true).is_err());
    }

    #[test]
    fn service_destination_allows_query_and_still_refuses_fragment() {
        assert!(
            service_check_url("https://api.example.com/v1?api-version=2024-01-01", false).is_ok(),
            "a query-bearing https destination is allowed by the destination policy"
        );
        let denied = service_check_url("https://api.example.com/v1#frag", false).unwrap_err();
        assert_eq!(denied.reason_code, "invalid_url");
    }

    const DESTINATION_POLICY_JSON: &str =
        include_str!("../../../docs/contracts/tenant-services/v1/destination-policy.json");

    #[test]
    fn the_service_destination_policy_file_is_byte_pinned() {
        use sha2::{Digest, Sha256};
        assert_eq!(
            hex::encode(Sha256::digest(DESTINATION_POLICY_JSON.as_bytes())),
            "dbc6f095fb67fb3c70e08a050d7e4c97c9e8642db2d876ebc7ccc4ffcaa14f0f"
        );
    }

    #[test]
    fn service_policy_refuses_reserved_and_bare_internal() {
        for (url, code) in [
            ("https://192.0.2.10/v1", "not_public"),
            ("https://198.18.0.1/v1", "not_public"),
            ("https://240.0.0.1/v1", "not_public"),
            ("https://255.255.255.255/v1", "not_public"),
            ("https://192.88.99.1/v1", "not_public"),
            ("https://[2001:db8::1]/v1", "not_public"),
            ("https://[::127.0.0.1]/v1", "not_public"),
            ("https://[100::1]/v1", "not_public"),
            ("https://[fec0::1]/v1", "not_public"),
            ("https://[2001::1]/v1", "not_public"),
            ("https://[2002::1]/v1", "not_public"),
            ("https://[64:ff9b::c000:201]/v1", "not_public"), // NAT64 of 192.0.2.1
            ("https://internal/v1", "host_not_allowed"),
            ("https://internal./v1", "host_not_allowed"),
            ("https://INTERNAL/v1", "host_not_allowed"),
            ("https://api.example.com/a b", "invalid_url"),
        ] {
            let denied = service_check_url(url, false).expect_err(url);
            assert_eq!(denied.reason_code, code, "{url}");
        }
        // Trailing dots on allowed hosts are trimmed for the host rules; a query is preserved.
        assert!(service_check_url("https://model.internal./v1", false).is_ok());
        assert!(service_check_url("https://api.nonagentic.ai./v1", false).is_ok());
        assert_eq!(
            service_allow_reason("model.internal.", "10.0.0.5".parse().unwrap(), false),
            "allowed_internal_suffix"
        );
        assert_eq!(
            service_allow_reason(
                "api.nonagentic.ai.",
                "93.184.216.34".parse().unwrap(),
                false
            ),
            "allowed_api_nonagentic"
        );
        // NAT64 of a public address is allowed public unicast.
        assert!(service_check_url("https://[64:ff9b::808:808]/v1", false).is_ok());
    }

    #[test]
    fn the_service_destination_policy_vectors_all_agree() {
        let doc: Value = serde_json::from_str(DESTINATION_POLICY_JSON).unwrap();
        let vectors = doc["vectors"].as_array().unwrap();
        let addr_list = |v: &Value, key: &str| -> Option<Vec<SocketAddr>> {
            v.get(key).and_then(Value::as_array).map(|a| {
                a.iter()
                    .map(|x| SocketAddr::new(x.as_str().unwrap().parse().unwrap(), 443))
                    .collect()
            })
        };
        let mut checked = 0;
        for v in vectors {
            let url = v["url"].as_str().unwrap();
            let expected = v["expected"].as_str().unwrap();
            let want_reason = v["reason_code"].as_str().unwrap();
            if let Some(status) = v.get("response_status").and_then(Value::as_u64) {
                // A 3xx response is refused `redirect_not_allowed`; redirects are never followed.
                assert!(service_check_url(url, false).is_ok(), "{url}");
                let initial =
                    addr_list(v, "resolved_addresses_initial").expect("redirect vector addresses");
                service_check_addrs(&initial, false).unwrap_or_else(|e| panic!("{url}: {e}"));
                if let Some(connect) = addr_list(v, "resolved_addresses_connect") {
                    service_connect_decision(&initial, &connect, false)
                        .unwrap_or_else(|e| panic!("{url}: {e}"));
                }
                let denied =
                    service_status_decision(status as u16).expect_err("a 3xx response is refused");
                assert_eq!(expected, "refuse", "{url}");
                assert_eq!(denied.reason_code, want_reason, "{url}");
                checked += 1;
                continue;
            }
            match service_check_url(url, false) {
                Err(denied) => {
                    assert_eq!(expected, "refuse", "{url}");
                    assert_eq!(denied.reason_code, want_reason, "{url}");
                }
                Ok(parsed) => {
                    let host = parsed
                        .host_str()
                        .unwrap()
                        .trim_start_matches('[')
                        .trim_end_matches(']')
                        .to_string();
                    let initial = match addr_list(v, "resolved_addresses_initial") {
                        Some(a) => a,
                        None => vec![SocketAddr::new(host.parse().unwrap(), 443)],
                    };
                    let connect = addr_list(v, "resolved_addresses_connect");
                    if expected == "refuse" && want_reason == "dns_rebinding" {
                        let connect = connect.expect("rebinding vector has connect addresses");
                        let denied = service_connect_decision(&initial, &connect, false)
                            .expect_err("rebinding must be refused");
                        assert_eq!(denied.reason_code, "dns_rebinding", "{url}");
                        checked += 1;
                        continue;
                    }
                    match service_check_addrs(&initial, false) {
                        Err(denied) => {
                            assert_eq!(expected, "refuse", "{url}");
                            assert_eq!(denied.reason_code, want_reason, "{url}");
                        }
                        Ok(pinned) => {
                            assert_eq!(expected, "allow", "{url}");
                            let reason = service_allow_reason(&host, pinned.ip(), false);
                            assert_eq!(reason, want_reason, "{url}");
                            if let Some(connect) = connect {
                                service_connect_decision(&initial, &connect, false)
                                    .unwrap_or_else(|e| panic!("{url}: {e}"));
                            }
                        }
                    }
                }
            }
            checked += 1;
        }
        assert_eq!(checked, vectors.len(), "every policy vector is checked");
        assert_eq!(checked, 32, "contract v2 has 32 policy vectors");
    }

    #[test]
    fn every_emitted_reason_code_is_in_policy_reason_codes() {
        let doc: Value = serde_json::from_str(DESTINATION_POLICY_JSON).unwrap();
        let codes: std::collections::BTreeSet<&str> = doc["reason_codes"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut emitted: Vec<&'static str> = Vec::new();
        for ip in [
            "127.0.0.1",
            "::1",
            "169.254.169.254",
            "fe80::1",
            "fd00:ec2::254",
            "0.0.0.0",
            "::",
            "224.0.0.1",
            "ff02::1",
            "192.0.2.10",
            "198.18.0.1",
            "240.0.0.1",
            "255.255.255.255",
            "192.88.99.1",
            "2001:db8::1",
            "::127.0.0.1",
            "100::1",
            "fec0::1",
            "2001::1",
            "2002::1",
            "64:ff9b::a9fe:a9fe",
            "::ffff:127.0.0.1",
        ] {
            let ip: IpAddr = ip.parse().unwrap();
            emitted.push(service_ip_decision(ip, false).unwrap_err().reason_code);
        }
        emitted.push(
            service_check_url("http://api.example.com/v1", false)
                .unwrap_err()
                .reason_code,
        );
        emitted.push(
            service_check_url("https://u:p@api.example.com/v1", false)
                .unwrap_err()
                .reason_code,
        );
        emitted.push(
            service_check_url("https://api.example.com/v1#frag", false)
                .unwrap_err()
                .reason_code,
        );
        emitted.push(
            service_check_url("not a url", false)
                .unwrap_err()
                .reason_code,
        );
        emitted.push(
            service_check_url("https://internal/v1", false)
                .unwrap_err()
                .reason_code,
        );
        emitted.push(service_status_decision(302).unwrap_err().reason_code);
        emitted.push(service_check_addrs(&[], false).unwrap_err().reason_code);
        let a = |s: &str| s.parse::<SocketAddr>().unwrap();
        emitted.push(
            service_connect_decision(
                &[a("93.184.216.34:443")],
                &[a("169.254.169.254:443")],
                false,
            )
            .unwrap_err()
            .reason_code,
        );
        // Allow reason codes emitted by the address and host rules.
        emitted.push(service_ip_decision("10.0.0.5".parse().unwrap(), false).unwrap());
        emitted.push(service_ip_decision("100.100.100.100".parse().unwrap(), false).unwrap());
        emitted.push(service_ip_decision("fd12:3456::10".parse().unwrap(), false).unwrap());
        emitted.push(service_allow_reason(
            "api.nonagentic.ai",
            "93.184.216.34".parse().unwrap(),
            false,
        ));
        emitted.push(service_allow_reason(
            "model.internal",
            "10.2.3.4".parse().unwrap(),
            false,
        ));
        emitted.push(service_allow_reason(
            "api.example.com",
            "93.184.216.34".parse().unwrap(),
            false,
        ));
        for code in &emitted {
            assert!(
                codes.contains(code),
                "emitted reason code {code} is not in destination-policy reason_codes"
            );
        }
        assert!(!codes.contains("not_unicast"));
        for v in doc["vectors"].as_array().unwrap() {
            let want = v["reason_code"].as_str().unwrap();
            assert!(
                codes.contains(want),
                "vector {} reason code {want}",
                v["id"]
            );
        }
    }

    #[test]
    fn sample_is_the_first_item_the_object_or_a_text_excerpt() {
        let (s, f) = sample_of(br#"[{"b":1,"a":2},{"c":3}]"#);
        assert_eq!(s, serde_json::json!({"a": 2, "b": 1}));
        assert_eq!(f, ["a", "b"]);
        let (s, f) = sample_of(br#"{"items":[1],"next":null}"#);
        assert_eq!(f, ["items", "next"]);
        assert!(s.is_object());
        assert_eq!(sample_of(b"[]").0, serde_json::Value::Null);
        let (s, f) = sample_of(b"plain text body");
        assert_eq!((s, f.len()), (serde_json::json!("plain text body"), 0));
        let long = "x".repeat(5000);
        assert_eq!(sample_of(long.as_bytes()).0.as_str().unwrap().len(), 2000);
    }
}
