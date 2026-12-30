//! Tenant-owned service endpoints (`docs/contracts/tenant-services/v1/` is authority).
//!
//! One row per (tenant, canonical service key) in `tenant_service_endpoint`, with a sealed credential
//! (`v2:` keyring, write-only) and the closed per-service settings. Rows backfilled by migration 0044
//! may hold only the legacy `secret_enc` envelope under `CAREBUS_SOURCE_KEY`; migration 0045 keeps
//! that column and `provider_secret::open` still reads it, while new writes store `v2:` and clear
//! `secret_enc` on a token replacement. Resolution is always tenant row ->
//! typed `unconfigured` (for a model service) or `standard_dependency` (for `strata_rag`/`strata_ingest`);
//! there is no platform model fallback and no environment default for a model service.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use chrono::Utc;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::audit;
use crate::crypto::SourceKey;
use crate::error::{ApiError, ApiResult};
use crate::netguard;
use crate::provider_keyring::Keyring;
use crate::provider_secret::{self, Secrets};
use crate::state::AppState;
use crate::strata_tokens::{StrataApp, StrataCred, StrataTokens};
use crate::tenancy::{TenantCtx, begin_scoped};
use crate::upstream::{self, Extra, Payload, Reply};

pub const CATALOGUE_JSON: &str =
    include_str!("../../../docs/contracts/tenant-services/v1/catalogue.json");
pub const DESTINATION_POLICY_JSON: &str =
    include_str!("../../../docs/contracts/tenant-services/v1/destination-policy.json");

const MAX_TOKEN_CHARS: usize = 4096;
const MAX_URL_CHARS: usize = 2048;
const MAX_PROVIDER_CHARS: usize = 120;
const MAX_MODEL_CHARS: usize = 200;
const MAX_API_FORMAT_CHARS: usize = 64;
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const SLOT_SYNC_TIMEOUT: Duration = Duration::from_secs(45);

// ---- embedded catalogue -------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
pub struct ServiceSpec {
    pub key: String,
    pub label: String,
    pub group: String,
    pub absent_behavior: String,
    #[serde(default)]
    pub closed_field_values: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub default_model_format: Option<String>,
    pub formats: Vec<String>,
    #[serde(default)]
    pub optional_fields: Vec<String>,
    pub probe: ProbeSpec,
    #[serde(default)]
    pub required_any_of: Vec<String>,
    pub required_fields: Vec<String>,
    pub settings_schema: SettingsSchema,
    #[serde(default)]
    pub slot_sync: Option<SlotSpec>,
    pub strata_standard_dependency: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProbeSpec {
    #[serde(default)]
    pub path_by_format: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SettingsSchema {
    #[serde(default)]
    pub properties: BTreeMap<String, SettingProp>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SettingProp {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub minimum: Option<f64>,
    #[serde(rename = "minLength", default)]
    pub min_length: Option<u64>,
    #[serde(rename = "maxLength", default)]
    pub max_length: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct SlotSpec {
    pub owner: String,
    pub slot: String,
}

carebus::optional_serde_fields! {
    #[derive(Clone, Debug, Deserialize)]
    pub struct FormatDef {
        fields [
            pub auth_header: String,
            pub probe_path: String,
        ]
        defaults [
            pub method: Option<String>,
            pub path: Option<String>,
            pub default_model: Option<String>,
        ]
    }
}

#[derive(Deserialize)]
struct RawCatalogue {
    services: Vec<ServiceSpec>,
    format_definitions: BTreeMap<String, FormatDef>,
}

pub struct Catalogue {
    pub services: Vec<ServiceSpec>,
    pub formats: BTreeMap<String, FormatDef>,
}

static CATALOGUE: LazyLock<Catalogue> = LazyLock::new(|| {
    let raw: RawCatalogue = serde_json::from_str(CATALOGUE_JSON)
        .expect("embedded tenant-services catalogue is valid JSON");
    Catalogue {
        services: raw.services,
        formats: raw.format_definitions,
    }
});

pub fn catalogue() -> &'static Catalogue {
    &CATALOGUE
}

pub fn spec(key: &str) -> Option<&'static ServiceSpec> {
    CATALOGUE.services.iter().find(|s| s.key == key)
}

pub fn format_def(fmt: &str) -> Option<&'static FormatDef> {
    CATALOGUE.formats.get(fmt)
}

/// The default api_format for a service when omitted: `default_model_format`, else the service's
/// sole format.
pub fn default_format(spec: &ServiceSpec) -> Option<String> {
    spec.default_model_format
        .clone()
        .or_else(|| (spec.formats.len() == 1).then(|| spec.formats[0].clone()))
}

/// Join a service base URL and a request path (`path_and_query` may carry its own `?query`) with
/// URL-aware joining, so a query on the destination stays a query after the request path instead
/// of being corrupted by string concatenation.
///
/// Rules:
/// - `base` is parsed with `reqwest::Url`; trailing `/` is trimmed from its path only, never from
///   its query.
/// - The request path is joined onto the base path with a single `/`. The existing version/API
///   prefix dedupe applies: when the base path already ends with the request path's first segment
///   (base `/v1` + path `/v1/chat/completions`), that segment is not repeated.
/// - Query merge: the base query is kept first; a query carried by `path_and_query` is appended
///   after it with `&` when both exist (base query first, incoming query second). Neither query is
///   dropped.
/// - A `#fragment` is never introduced: a fragment on `base` or in `path_and_query` returns `None`
///   (service destination policy refuses fragments).
///
/// Returns `None` when `base` cannot be parsed or either input carries a fragment.
pub fn join_url(base: &str, path_and_query: &str) -> Option<String> {
    let mut url = reqwest::Url::parse(base.trim()).ok()?;
    if url.fragment().is_some() || path_and_query.contains('#') {
        return None;
    }
    let (raw_path, incoming_query) = path_and_query
        .split_once('?')
        .map_or((path_and_query, None), |(p, q)| (p, Some(q)));
    let base_query = url.query().filter(|q| !q.is_empty()).map(str::to_owned);
    let base_path = url.path().trim_end_matches('/').to_owned();
    let normalized = if raw_path.starts_with('/') {
        raw_path.to_owned()
    } else {
        format!("/{raw_path}")
    };
    let first = normalized
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or("");
    let path = if !first.is_empty() && base_path.ends_with(&format!("/{first}")) {
        let prefix = format!("/{first}");
        format!(
            "{base_path}{}",
            normalized.strip_prefix(&prefix).unwrap_or("")
        )
    } else {
        format!("{base_path}{normalized}")
    };
    let query = match (
        base_query,
        incoming_query.filter(|q| !q.is_empty()).map(str::to_owned),
    ) {
        (Some(base), Some(incoming)) => Some(format!("{base}&{incoming}")),
        (Some(base), None) => Some(base),
        (None, Some(incoming)) => Some(incoming),
        (None, None) => None,
    };
    url.set_path(&path);
    url.set_query(query.as_deref());
    url.set_fragment(None);
    Some(url.to_string())
}

/// Join a provider base URL with a format path without repeating a version/API prefix the
/// tenant already included, preserving any query on either side ([`join_url`]).
///
/// An unparseable base or a forbidden `#fragment` falls back to the historical textual join so the
/// caller still hands the string to the destination policy (which refuses it) rather than panicking.
pub fn join_endpoint(base: &str, path: &str) -> String {
    join_url(base, path).unwrap_or_else(|| legacy_join_endpoint(base, path))
}

fn legacy_join_endpoint(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    let normalized = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    let first = normalized
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or("");
    if !first.is_empty() && base.ends_with(&format!("/{first}")) {
        let prefix = format!("/{first}");
        format!("{base}{}", normalized.strip_prefix(&prefix).unwrap_or(""))
    } else {
        format!("{base}{normalized}")
    }
}

/// The OpenAI-compatible base URL a chat-completions client (which appends `/chat/completions`)
/// must use so the full URL equals `destination_url` + the format's contract path.
#[cfg(test)]
pub fn chat_base_for_format(dest: &str, api_format: &str) -> Result<String, String> {
    let path = match api_format {
        "openai_chat" => "/v1/chat/completions",
        "inference_router" => "/api/chat/completions",
        other => {
            return Err(format!(
                "api_format {other} is not an OpenAI-compatible chat format"
            ));
        }
    };
    let full = join_url(dest, path).ok_or_else(|| {
        "the destination URL is not a valid URL or carries a fragment".to_string()
    })?;
    let mut url = reqwest::Url::parse(&full)
        .map_err(|_| "the chat base URL is not a valid URL".to_string())?;
    let stripped = url
        .path()
        .strip_suffix("/chat/completions")
        .ok_or_else(|| "the chat base URL lost its chat-completions suffix".to_string())?
        .to_owned();
    url.set_path(&stripped);
    Ok(url.to_string())
}

/// Full request URL: `destination_url` plus the format's request path (with `{model}` substituted).
pub fn format_request_url(dest: &str, api_format: &str, model: Option<&str>) -> Option<String> {
    let def = format_def(api_format)?;
    let path = def.path.as_deref()?;
    let path = match model {
        Some(m) => path.replace("{model}", m),
        None => path.replace("{model}", ""),
    };
    Some(join_endpoint(dest, &path))
}

/// The probe path for a service/format from the catalogue (`path_by_format`, then the format definition).
pub fn probe_path(spec: &ServiceSpec, api_format: &str) -> Option<String> {
    spec.probe
        .path_by_format
        .get(api_format)
        .cloned()
        .or_else(|| format_def(api_format).map(|d| d.probe_path.clone()))
}

/// A deterministic format for a stored row that has none (e.g. `jeveration`, saved without
/// `api_format`): the first format when every format of the service shares one probe path.
fn inferred_probe_format(spec: &ServiceSpec) -> Option<String> {
    let first = spec.formats.first()?.clone();
    let path = probe_path(spec, &first)?;
    spec.formats
        .iter()
        .all(|f| probe_path(spec, f).as_deref() == Some(path.as_str()))
        .then_some(first)
}

// ---- DTOs and errors ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct FieldIssue {
    pub field: String,
    pub code: &'static str,
    pub detail: String,
}

fn issue(field: &str, code: &'static str, detail: impl Into<String>) -> FieldIssue {
    FieldIssue {
        field: field.to_string(),
        code,
        detail: detail.into(),
    }
}

/// A 422 envelope carrying every field issue; the top-level code is the first issue's code.
fn fail(issues: Vec<FieldIssue>) -> ApiError {
    let first = issues.first().cloned().unwrap_or(FieldIssue {
        field: "body".to_string(),
        code: "invalid_field",
        detail: "the request is not valid".to_string(),
    });
    ApiError::Detailed(
        StatusCode::UNPROCESSABLE_ENTITY,
        first.code,
        first.detail.clone(),
        json!({"fields": issues}),
    )
}

fn canonical_spec(service: &str) -> ApiResult<&'static ServiceSpec> {
    spec(service).ok_or_else(|| {
        fail(vec![issue(
            "service",
            "unknown_service",
            format!("{service} is not a canonical service key"),
        )])
    })
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ServiceView {
    pub service: String,
    pub source: String,
    pub destination_url: Option<String>,
    pub provider: Option<String>,
    pub api_format: Option<String>,
    pub model: Option<String>,
    pub token_present: bool,
    pub settings: Value,
}

#[derive(Debug, Serialize)]
pub struct ServiceListOut {
    pub services: Vec<ServiceView>,
}

#[derive(Debug, Serialize)]
pub struct ServiceProbeOut {
    pub service: String,
    pub source: String,
    pub destination_url: Option<String>,
    pub state: String,
    pub http_status: Option<u16>,
    pub status_class: Option<String>,
    pub latency_ms: Option<u64>,
    pub detail: Option<String>,
}

/// One stored row as callers resolve it (never serialized; no token field in any DTO).
#[derive(Clone, sqlx::FromRow)]
pub(crate) struct EndpointRow {
    pub destination_url: Option<String>,
    pub provider: Option<String>,
    pub api_format: Option<String>,
    pub model: Option<String>,
    pub settings: Value,
    pub secret_sealed: Option<String>,
    pub secret_enc: Option<String>,
    pub secret_id: Uuid,
    pub version: i64,
}

impl std::fmt::Debug for EndpointRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EndpointRow")
            .field("destination_url", &self.destination_url)
            .field("provider", &self.provider)
            .field("api_format", &self.api_format)
            .field("model", &self.model)
            .field(
                "secret_sealed",
                &self.secret_sealed.as_ref().map(|_| "[sealed]"),
            )
            .field("secret_enc", &self.secret_enc.as_ref().map(|_| "[sealed]"))
            .field("secret_id", &self.secret_id)
            .field("version", &self.version)
            .finish()
    }
}

impl EndpointRow {
    pub(crate) fn token_present(&self) -> bool {
        self.secret_sealed.is_some() || self.secret_enc.is_some()
    }
}

/// A resolved registration with its opened token. `Debug` never prints the token.
#[derive(Clone)]
pub struct ServiceRegistration {
    pub service: String,
    pub destination_url: Option<String>,
    pub provider: Option<String>,
    pub api_format: Option<String>,
    pub model: Option<String>,
    pub settings: Value,
    pub token: Option<String>,
    pub secret_id: Uuid,
    pub version: i64,
}

impl std::fmt::Debug for ServiceRegistration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceRegistration")
            .field("service", &self.service)
            .field("destination_url", &self.destination_url)
            .field("provider", &self.provider)
            .field("api_format", &self.api_format)
            .field("model", &self.model)
            .field("token", &self.token.as_ref().map(|_| "[redacted]"))
            .field("secret_id", &self.secret_id)
            .field("version", &self.version)
            .finish()
    }
}

const SELECT_ROW: &str = "SELECT destination_url, provider, api_format, model, settings,
        secret_sealed, secret_enc, secret_id, version
   FROM tenant_service_endpoint WHERE service = $1";

pub(crate) async fn row_in(
    conn: &mut PgConnection,
    service: &str,
) -> ApiResult<Option<EndpointRow>> {
    Ok(sqlx::query_as(SELECT_ROW)
        .bind(service)
        .fetch_optional(conn)
        .await?)
}

pub(crate) fn open_row_token(
    secrets: Secrets<'_>,
    tenant: Uuid,
    row: &EndpointRow,
) -> ApiResult<Option<String>> {
    provider_secret::open(
        secrets,
        tenant,
        row.secret_id,
        row.secret_sealed.as_deref(),
        row.secret_enc.as_deref(),
    )
    .map_err(ApiError::from)
}

/// Load and open one tenant service row (no row: `None`).
pub async fn load_registration(
    st: &AppState,
    tenant: Uuid,
    service: &str,
) -> ApiResult<Option<ServiceRegistration>> {
    let mut tx = begin_scoped(&st.db, tenant, None).await?;
    let row = row_in(&mut tx, service).await?;
    drop(tx);
    let Some(row) = row else { return Ok(None) };
    let token = open_row_token(st.cfg.secrets(), tenant, &row)?;
    Ok(Some(ServiceRegistration {
        service: service.to_string(),
        destination_url: row.destination_url,
        provider: row.provider,
        api_format: row.api_format,
        model: row.model,
        settings: row.settings,
        token,
        secret_id: row.secret_id,
        version: row.version,
    }))
}

/// Load and open one service row with explicit key material (the researcher runner has no AppState).
pub async fn load_registration_with(
    db: &PgPool,
    tenant: Uuid,
    service: &str,
    secrets: Secrets<'_>,
) -> ApiResult<Option<ServiceRegistration>> {
    let mut tx = begin_scoped(db, tenant, None).await?;
    let row = row_in(&mut tx, service).await?;
    drop(tx);
    let Some(row) = row else { return Ok(None) };
    let token = open_row_token(secrets, tenant, &row)?;
    Ok(Some(ServiceRegistration {
        service: service.to_string(),
        destination_url: row.destination_url,
        provider: row.provider,
        api_format: row.api_format,
        model: row.model,
        settings: row.settings,
        token,
        secret_id: row.secret_id,
        version: row.version,
    }))
}

/// Whether the tenant has a row for `service` (used for strata standard-dependency checks).
pub async fn has_registration(st: &AppState, tenant: Uuid, service: &str) -> ApiResult<bool> {
    let mut tx = begin_scoped(&st.db, tenant, None).await?;
    Ok(row_in(&mut tx, service).await?.is_some())
}

fn absent_view(spec: &ServiceSpec) -> ServiceView {
    ServiceView {
        service: spec.key.clone(),
        source: if spec.strata_standard_dependency {
            "standard_dependency".to_string()
        } else {
            "unconfigured".to_string()
        },
        destination_url: None,
        provider: None,
        api_format: None,
        model: None,
        token_present: false,
        settings: json!({}),
    }
}

fn row_view(service: &str, row: &EndpointRow) -> ServiceView {
    let settings = if row.settings.is_object() {
        row.settings.clone()
    } else {
        json!({})
    };
    ServiceView {
        service: service.to_string(),
        source: "tenant".to_string(),
        destination_url: row.destination_url.clone(),
        provider: row.provider.clone(),
        api_format: row.api_format.clone(),
        model: row.model.clone(),
        token_present: row.token_present(),
        settings,
    }
}

// ---- read API ----------------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct ListedEndpoint {
    service: String,
    #[sqlx(flatten)]
    row: EndpointRow,
}

pub async fn list_in(conn: &mut PgConnection) -> ApiResult<Vec<ServiceView>> {
    let rows: Vec<ListedEndpoint> = sqlx::query_as(
        "SELECT service, destination_url, provider, api_format, model, settings,
                secret_sealed, secret_enc, secret_id, version
           FROM tenant_service_endpoint",
    )
    .fetch_all(conn)
    .await?;
    let mut by_service: BTreeMap<String, EndpointRow> = BTreeMap::new();
    for listed in rows {
        by_service.insert(listed.service, listed.row);
    }
    Ok(catalogue()
        .services
        .iter()
        .map(|spec| match by_service.get(&spec.key) {
            Some(row) => row_view(&spec.key, row),
            None => absent_view(spec),
        })
        .collect())
}

pub async fn view_of_in(conn: &mut PgConnection, service: &str) -> ApiResult<ServiceView> {
    let spec = canonical_spec(service)?;
    Ok(match row_in(conn, service).await? {
        Some(row) => row_view(&spec.key, &row),
        None => absent_view(spec),
    })
}

// ---- validation --------------------------------------------------------------------------------

#[derive(Debug, Default)]
struct ParsedWrite {
    destination_url: Option<String>,
    provider: Option<String>,
    api_format: Option<String>,
    model: Option<String>,
    token: Option<String>,
    token_supplied: bool,
    clear_token: bool,
    settings: Option<Value>,
}

fn string_field(key: &str, value: &Value, issues: &mut Vec<FieldIssue>) -> Option<String> {
    if value.is_null() {
        return None;
    }
    match value.as_str() {
        Some(s) => Some(s.trim().to_string()),
        None => {
            issues.push(issue(
                key,
                "invalid_field",
                format!("{key} must be a string"),
            ));
            None
        }
    }
}

fn check_settings_value(spec: &ServiceSpec, value: &Value, issues: &mut Vec<FieldIssue>) {
    let Value::Object(map) = value else {
        issues.push(issue(
            "settings",
            "invalid_field",
            "settings must be an object",
        ));
        return;
    };
    for (key, val) in map {
        let field = format!("settings.{key}");
        let Some(prop) = spec.settings_schema.properties.get(key) else {
            let allowed: Vec<&str> = spec
                .settings_schema
                .properties
                .keys()
                .map(String::as_str)
                .collect();
            issues.push(issue(
                &field,
                "unknown_setting",
                format!(
                    "unknown setting {key}; allowed settings: [{}]",
                    allowed.join(", ")
                ),
            ));
            continue;
        };
        match prop.ty.as_str() {
            "integer" => match val.as_i64() {
                Some(n) => {
                    if let Some(min) = prop.minimum
                        && (n as f64) < min
                    {
                        issues.push(issue(
                            &field,
                            "invalid_setting",
                            format!("{key} must be at least {min}"),
                        ));
                    }
                }
                None => issues.push(issue(
                    &field,
                    "invalid_setting",
                    format!("{key} must be an integer"),
                )),
            },
            "string" => match val.as_str() {
                Some(s) => {
                    let len = s.chars().count() as u64;
                    if let Some(min) = prop.min_length
                        && len < min
                    {
                        issues.push(issue(
                            &field,
                            "invalid_setting",
                            format!("{key} must be at least {min} characters"),
                        ));
                    }
                    if let Some(max) = prop.max_length
                        && len > max
                    {
                        issues.push(issue(
                            &field,
                            "invalid_setting",
                            format!("{key} must be at most {max} characters"),
                        ));
                    }
                }
                None => issues.push(issue(
                    &field,
                    "invalid_setting",
                    format!("{key} must be a string"),
                )),
            },
            _ => issues.push(issue(
                &field,
                "invalid_setting",
                format!("{key} has an unsupported schema type"),
            )),
        }
    }
}

/// Whether `field` is listed for `spec` in `required_fields` or `optional_fields` (parity with
/// the sibling apps' `check_write_fields`). `api_format` and `settings` are validated by their own
/// rules (formats / closed settings schema) and are not gated here.
fn field_allowed(spec: &ServiceSpec, field: &str) -> bool {
    spec.required_fields.iter().any(|f| f == field)
        || spec.optional_fields.iter().any(|f| f == field)
}

fn check_field_allowed(
    spec: &ServiceSpec,
    field: &str,
    present: bool,
    issues: &mut Vec<FieldIssue>,
) {
    if present && !field_allowed(spec, field) {
        issues.push(issue(
            field,
            "invalid_field",
            format!("{field} is not a field of {}", spec.key),
        ));
    }
}

fn parse_write_body(spec: &ServiceSpec, body: &Value) -> Result<ParsedWrite, Vec<FieldIssue>> {
    let Value::Object(map) = body else {
        return Err(vec![issue(
            "body",
            "invalid_field",
            "the body must be a JSON object",
        )]);
    };
    const ALLOWED: [&str; 7] = [
        "destination_url",
        "provider",
        "api_format",
        "model",
        "token",
        "clear_token",
        "settings",
    ];
    let mut issues = Vec::new();
    let mut out = ParsedWrite::default();
    for (key, value) in map {
        if !ALLOWED.contains(&key.as_str()) {
            issues.push(issue(key, "invalid_field", format!("unknown field {key}")));
            continue;
        }
        match key.as_str() {
            "destination_url" => {
                // Blank or null is not a destination: it does not satisfy `required_any_of`
                // (contract) and, for strata, clears any stored override URL.
                if let Some(s) = string_field("destination_url", value, &mut issues) {
                    if s.chars().count() > MAX_URL_CHARS {
                        issues.push(issue(
                            "destination_url",
                            "invalid_field",
                            "destination_url is too long",
                        ));
                    } else if !s.is_empty() {
                        out.destination_url = Some(s);
                    }
                }
            }
            "provider" => {
                if let Some(s) = string_field("provider", value, &mut issues) {
                    if s.chars().count() > MAX_PROVIDER_CHARS {
                        issues.push(issue(
                            "provider",
                            "invalid_field",
                            format!("provider must be at most {MAX_PROVIDER_CHARS} characters"),
                        ));
                    } else if !s.is_empty() {
                        out.provider = Some(s);
                    }
                }
            }
            "api_format" => {
                if let Some(s) = string_field("api_format", value, &mut issues) {
                    if s.chars().count() > MAX_API_FORMAT_CHARS {
                        issues.push(issue(
                            "api_format",
                            "invalid_field",
                            format!("api_format must be at most {MAX_API_FORMAT_CHARS} characters"),
                        ));
                    } else if !s.is_empty() {
                        out.api_format = Some(s);
                    }
                }
            }
            "model" => {
                if let Some(s) = string_field("model", value, &mut issues) {
                    if s.chars().count() > MAX_MODEL_CHARS {
                        issues.push(issue(
                            "model",
                            "invalid_field",
                            format!("model must be at most {MAX_MODEL_CHARS} characters"),
                        ));
                    } else if !s.is_empty() {
                        out.model = Some(s);
                    }
                }
            }
            "token" => {
                if let Some(s) = string_field("token", value, &mut issues) {
                    if s.chars().count() > MAX_TOKEN_CHARS {
                        issues.push(issue("token", "invalid_field", "token is too long"));
                    } else if !s.is_empty() {
                        out.token = Some(s);
                        out.token_supplied = true;
                    }
                }
            }
            "clear_token" => match value.as_bool() {
                Some(b) => out.clear_token = b,
                None => issues.push(issue(
                    "clear_token",
                    "invalid_field",
                    "clear_token must be a boolean",
                )),
            },
            "settings" => {
                if value.is_null() {
                    issues.push(issue(
                        "settings",
                        "invalid_field",
                        "settings must be an object",
                    ));
                } else {
                    check_settings_value(spec, value, &mut issues);
                    out.settings = Some(value.clone());
                }
            }
            _ => {}
        }
    }
    // Per-service field set: a field outside required_fields ∪ optional_fields is refused like the
    // sibling agent's check_write_fields (e.g. `provider` on image_gen, `model` on docling).
    for (field, present) in [
        ("destination_url", out.destination_url.is_some()),
        ("provider", out.provider.is_some()),
        ("model", out.model.is_some()),
        ("token", out.token_supplied),
    ] {
        check_field_allowed(spec, field, present, &mut issues);
    }
    if issues.is_empty() {
        Ok(out)
    } else {
        Err(issues)
    }
}

/// Validate the draft body of `POST /api/services/{service}/test`: every field is optional.
fn validate_draft_settings(spec: &ServiceSpec, value: &Value) -> Result<Value, Vec<FieldIssue>> {
    let mut issues = Vec::new();
    check_settings_value(spec, value, &mut issues);
    if issues.is_empty() {
        Ok(value.clone())
    } else {
        Err(issues)
    }
}

#[derive(Debug)]
struct CheckedWrite {
    destination_url: Option<String>,
    provider: Option<String>,
    api_format: Option<String>,
    model: Option<String>,
    settings: Value,
    /// `None` keep, `Some(None)` clear, `Some(Some(t))` replace.
    token: Option<Option<String>>,
}

fn check_write_fields(
    spec: &ServiceSpec,
    parsed: ParsedWrite,
    existing: Option<&EndpointRow>,
) -> Result<CheckedWrite, Vec<FieldIssue>> {
    let mut issues: Vec<FieldIssue> = Vec::new();
    let stored_token = existing.is_some_and(EndpointRow::token_present);

    // clear_token conflict comes first so its code is the top-level error.
    if parsed.clear_token && parsed.token.is_some() {
        issues.push(issue(
            "clear_token",
            "clear_token_conflict",
            "clear_token=true cannot be combined with a non-blank token",
        ));
    }

    let api_format = match parsed.api_format.as_deref() {
        Some(f) => {
            if !spec.formats.iter().any(|x| x == f) {
                issues.push(issue(
                    "api_format",
                    "invalid_format",
                    format!("api_format must be one of: {}", spec.formats.join(", ")),
                ));
            }
            Some(f.to_string())
        }
        None => default_format(spec),
    };
    if parsed.api_format.is_none()
        && spec.required_fields.iter().any(|f| f == "api_format")
        && api_format.is_none()
    {
        issues.push(issue(
            "api_format",
            "missing_required_field",
            "api_format is required",
        ));
    }

    let mut model = parsed.model.clone();
    if model.is_none()
        && spec.key == "decision_model"
        && api_format.as_deref() == Some("systemone_jev")
    {
        model = Some(
            spec.default_model
                .clone()
                .unwrap_or_else(|| "jev-latest".to_string()),
        );
    }

    // closed_field_values (video_gen provider dialect)
    for (field, allowed) in &spec.closed_field_values {
        let value = match field.as_str() {
            "provider" => parsed.provider.as_deref(),
            "api_format" => api_format.as_deref(),
            "model" => model.as_deref(),
            _ => None,
        };
        if let Some(v) = value
            && !allowed.iter().any(|a| a == v)
        {
            issues.push(issue(
                field,
                "invalid_field",
                format!("{field} must be one of: {}", allowed.join(", ")),
            ));
        }
    }

    // required_fields
    for field in &spec.required_fields {
        match field.as_str() {
            "token" => {
                // A stored token satisfies the requirement unless this write replaces it; an
                // explicit clear_token may delete an existing token, while a first save with no
                // stored token must still supply one.
                let has = parsed.token.is_some() || stored_token;
                if !has {
                    issues.push(issue(
                        "token",
                        "token_required",
                        "this service requires a token and none is stored",
                    ));
                }
            }
            "destination_url" => {
                if parsed.destination_url.is_none() {
                    issues.push(issue(
                        "destination_url",
                        "missing_required_field",
                        "destination_url is required",
                    ));
                }
            }
            "provider" => {
                if parsed.provider.is_none() {
                    issues.push(issue(
                        "provider",
                        "missing_required_field",
                        "provider is required",
                    ));
                }
            }
            "api_format" => {
                if api_format.is_none() {
                    issues.push(issue(
                        "api_format",
                        "missing_required_field",
                        "api_format is required",
                    ));
                }
            }
            "model" => {
                if model.is_none() {
                    issues.push(issue(
                        "model",
                        "missing_required_field",
                        "model is required",
                    ));
                }
            }
            other => {
                if !parsed_has_field(&parsed, other) {
                    issues.push(issue(
                        other,
                        "missing_required_field",
                        format!("{other} is required"),
                    ));
                }
            }
        }
    }

    // required_any_of (strata: at least one non-blank destination_url or a token on the PUT; a
    // blank/null destination_url does not satisfy the requirement)
    if !spec.required_any_of.is_empty() {
        let satisfied = spec.required_any_of.iter().any(|f| match f.as_str() {
            "destination_url" => parsed.destination_url.is_some(),
            "token" => parsed.token_supplied,
            other => parsed_has_field(&parsed, other),
        });
        if !satisfied {
            let first = spec
                .required_any_of
                .first()
                .cloned()
                .unwrap_or_else(|| "destination_url".to_string());
            issues.push(issue(
                &first,
                "missing_required_field",
                format!(
                    "at least one of {} is required",
                    spec.required_any_of.join(" or ")
                ),
            ));
        }
    }

    if !issues.is_empty() {
        return Err(issues);
    }

    // For strata the only preserve-on-omit field is the token: omitted, blank or null
    // `destination_url` clears the stored override URL so resolution uses the deployment URL
    // (token-only override) instead of keeping a previous tenant-chosen host.
    let destination_url = parsed.destination_url;
    let token = if parsed.clear_token {
        Some(None)
    } else {
        parsed.token.map(Some)
    };
    Ok(CheckedWrite {
        destination_url,
        provider: parsed.provider,
        api_format,
        model,
        settings: parsed.settings.unwrap_or_else(|| json!({})),
        token,
    })
}

fn parsed_has_field(p: &ParsedWrite, field: &str) -> bool {
    match field {
        "destination_url" => p.destination_url.is_some(),
        "provider" => p.provider.is_some(),
        "api_format" => p.api_format.is_some(),
        "model" => p.model.is_some(),
        "token" => p.token_supplied,
        "settings" => p.settings.is_some(),
        _ => false,
    }
}

// ---- writes ------------------------------------------------------------------------------------

async fn check_destination(
    destination_url: Option<&str>,
    allow_loopback: bool,
) -> Result<(), ApiError> {
    let Some(url) = destination_url else {
        return Ok(());
    };
    if let Err(denied) = netguard::service_validate_destination(url, allow_loopback).await {
        return Err(fail(vec![issue(
            "destination_url",
            "destination_not_allowed",
            denied.detail(),
        )]));
    }
    Ok(())
}

pub async fn set(
    st: &AppState,
    ctx: &TenantCtx,
    service: &str,
    body: Value,
) -> ApiResult<ServiceView> {
    let spec = canonical_spec(service)?;
    let parsed = parse_write_body(spec, &body).map_err(fail)?;
    let dest_supplied = parsed.destination_url.is_some();

    let mut tx = ctx.begin(&st.db).await?;
    let existing = row_in(&mut tx, service).await?;
    let checked = check_write_fields(spec, parsed, existing.as_ref()).map_err(fail)?;
    // Validate only a destination supplied by this request (a token-only or clearing strata update
    // has no tenant URL to check).
    if dest_supplied {
        check_destination(
            checked.destination_url.as_deref(),
            st.cfg.source_fetch_allow_loopback || st.cfg.service_allow_loopback,
        )
        .await?;
    }

    let secret_id = existing
        .as_ref()
        .map(|r| r.secret_id)
        .unwrap_or_else(Uuid::new_v4);
    let replace = checked.token.is_some();
    let (insert_sealed, insert_fpr, insert_updated) = match &checked.token {
        Some(Some(t)) => {
            let stored = provider_secret::seal(st.cfg.secrets(), ctx.tenant, secret_id, t)?;
            (
                Some(stored.sealed),
                Some(stored.fingerprint),
                Some(Utc::now()),
            )
        }
        // Clear, or an insert with no token: the row stores none.
        Some(None) | None => (None, None, None),
    };

    let existed = existing.is_some();
    sqlx::query(
        "INSERT INTO tenant_service_endpoint
             (service, destination_url, provider, api_format, model, settings,
              secret_sealed, secret_fpr, secret_updated_at, secret_enc, secret_id, version,
              updated_at, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NULL, $10, 1, now(), $11)
         ON CONFLICT (tenant_id, service) DO UPDATE SET
             destination_url = EXCLUDED.destination_url,
             provider = EXCLUDED.provider,
             api_format = EXCLUDED.api_format,
             model = EXCLUDED.model,
             settings = EXCLUDED.settings,
             secret_sealed = CASE WHEN $12 THEN EXCLUDED.secret_sealed ELSE tenant_service_endpoint.secret_sealed END,
             secret_fpr = CASE WHEN $12 THEN EXCLUDED.secret_fpr ELSE tenant_service_endpoint.secret_fpr END,
             secret_updated_at = CASE WHEN $12 THEN EXCLUDED.secret_updated_at ELSE tenant_service_endpoint.secret_updated_at END,
             secret_enc = CASE WHEN $12 THEN NULL ELSE tenant_service_endpoint.secret_enc END,
             version = tenant_service_endpoint.version + 1,
             updated_at = now(),
             updated_by = EXCLUDED.updated_by",
    )
    .bind(&spec.key)
    .bind(&checked.destination_url)
    .bind(&checked.provider)
    .bind(&checked.api_format)
    .bind(&checked.model)
    .bind(&checked.settings)
    .bind(&insert_sealed)
    .bind(&insert_fpr)
    .bind(insert_updated)
    .bind(secret_id)
    .bind(&ctx.caller.actor)
    .bind(replace)
    .execute(&mut *tx)
    .await?;

    let written = row_in(&mut tx, service).await?.ok_or_else(|| {
        ApiError::Internal(anyhow::anyhow!("the service row vanished after write"))
    })?;
    let view = row_view(&spec.key, &written);
    audit::record(
        &mut tx,
        &ctx.caller.actor,
        ctx.caller.actor_type(),
        if existed { "update" } else { "create" },
        "tenant_service_endpoint",
        &spec.key,
        true,
        json!({
            "service": spec.key,
            "source": view.source,
            "destination_url": view.destination_url,
            "provider": view.provider,
            "api_format": view.api_format,
            "model": view.model,
            "token_present": view.token_present,
            "token_changed": replace,
        }),
    )
    .await?;
    tx.commit().await?;

    if spec.slot_sync.is_some() {
        // The endpoint trigger (migrations 0046/0047) enqueued the durable slot-sync row; attempt it
        // inline, leaving a failure queued for the background drainer with backoff.
        if let Err(e) = drain_slot_sync(st, ctx.tenant).await {
            tracing::warn!(error = ?e, "inline slot sync drain failed");
        }
    }
    Ok(view)
}

pub async fn delete(st: &AppState, ctx: &TenantCtx, service: &str) -> ApiResult<ServiceView> {
    let spec = canonical_spec(service)?;
    let mut tx = ctx.begin(&st.db).await?;
    let existed = row_in(&mut tx, service).await?.is_some();
    if existed {
        sqlx::query("DELETE FROM tenant_service_endpoint WHERE service = $1")
            .bind(&spec.key)
            .execute(&mut *tx)
            .await?;
        audit::record(
            &mut tx,
            &ctx.caller.actor,
            ctx.caller.actor_type(),
            "delete",
            "tenant_service_endpoint",
            &spec.key,
            true,
            json!({"service": spec.key}),
        )
        .await?;
    }
    tx.commit().await?;
    if spec.slot_sync.is_some() {
        // The endpoint trigger enqueued the removal; attempt it inline (a failure stays queued).
        if let Err(e) = drain_slot_sync(st, ctx.tenant).await {
            tracing::warn!(error = ?e, "inline slot sync drain failed");
        }
    }
    Ok(absent_view(spec))
}

// ---- probe -------------------------------------------------------------------------------------

#[derive(Default)]
struct Draft {
    destination_url: Option<String>,
    provider: Option<String>,
    api_format: Option<String>,
    model: Option<String>,
    token: Option<String>,
    settings: Option<Value>,
    used: bool,
}

fn parse_draft(spec: &ServiceSpec, body: &Value) -> Result<Draft, Vec<FieldIssue>> {
    let Value::Object(map) = body else {
        return Err(vec![issue(
            "body",
            "invalid_field",
            "the body must be a JSON object",
        )]);
    };
    const ALLOWED: [&str; 6] = [
        "destination_url",
        "token",
        "provider",
        "api_format",
        "model",
        "settings",
    ];
    let mut issues = Vec::new();
    let mut d = Draft::default();
    for (key, value) in map {
        if !ALLOWED.contains(&key.as_str()) {
            issues.push(issue(key, "invalid_field", format!("unknown field {key}")));
            continue;
        }
        match key.as_str() {
            "destination_url" => {
                if let Some(s) = string_field("destination_url", value, &mut issues) {
                    if s.chars().count() > MAX_URL_CHARS {
                        issues.push(issue(
                            "destination_url",
                            "invalid_field",
                            "destination_url is too long",
                        ));
                    } else if !s.is_empty() {
                        d.destination_url = Some(s);
                        d.used = true;
                    }
                }
            }
            "provider" => {
                if let Some(s) =
                    string_field("provider", value, &mut issues).filter(|s| !s.is_empty())
                {
                    if s.chars().count() > MAX_PROVIDER_CHARS {
                        issues.push(issue(
                            "provider",
                            "invalid_field",
                            format!("provider must be at most {MAX_PROVIDER_CHARS} characters"),
                        ));
                    } else {
                        d.provider = Some(s);
                        d.used = true;
                    }
                }
            }
            "api_format" => {
                if let Some(s) =
                    string_field("api_format", value, &mut issues).filter(|s| !s.is_empty())
                {
                    if !spec.formats.iter().any(|f| f == &s) {
                        issues.push(issue(
                            "api_format",
                            "invalid_format",
                            format!("api_format must be one of: {}", spec.formats.join(", ")),
                        ));
                    } else {
                        d.api_format = Some(s);
                        d.used = true;
                    }
                }
            }
            "model" => {
                if let Some(s) = string_field("model", value, &mut issues).filter(|s| !s.is_empty())
                {
                    if s.chars().count() > MAX_MODEL_CHARS {
                        issues.push(issue(
                            "model",
                            "invalid_field",
                            format!("model must be at most {MAX_MODEL_CHARS} characters"),
                        ));
                    } else {
                        d.model = Some(s);
                        d.used = true;
                    }
                }
            }
            "token" => {
                if let Some(s) = string_field("token", value, &mut issues) {
                    if s.chars().count() > MAX_TOKEN_CHARS {
                        issues.push(issue("token", "invalid_field", "token is too long"));
                    } else if !s.is_empty() {
                        d.token = Some(s);
                        d.used = true;
                    }
                }
            }
            "settings" => {
                if value.is_null() {
                    issues.push(issue(
                        "settings",
                        "invalid_field",
                        "settings must be an object",
                    ));
                } else {
                    match validate_draft_settings(spec, value) {
                        Ok(v) => {
                            d.settings = Some(v);
                            d.used = true;
                        }
                        Err(mut e) => issues.append(&mut e),
                    }
                }
            }
            _ => {}
        }
    }
    // Validation parity with the agent's draft merge: per-service fields, closed values and lengths.
    for (field, present) in [
        ("destination_url", d.destination_url.is_some()),
        ("provider", d.provider.is_some()),
        ("model", d.model.is_some()),
        ("token", d.token.is_some()),
    ] {
        check_field_allowed(spec, field, present, &mut issues);
    }
    for (field, allowed) in &spec.closed_field_values {
        let value = match field.as_str() {
            "provider" => d.provider.as_deref(),
            "api_format" => d.api_format.as_deref(),
            "model" => d.model.as_deref(),
            _ => None,
        };
        if let Some(v) = value
            && !allowed.iter().any(|a| a == v)
        {
            issues.push(issue(
                field,
                "invalid_field",
                format!("{field} must be one of: {}", allowed.join(", ")),
            ));
        }
    }
    if issues.is_empty() {
        Ok(d)
    } else {
        Err(issues)
    }
}

fn probe_auth(
    req: reqwest::RequestBuilder,
    def: &FormatDef,
    api_format: &str,
    token: &str,
) -> reqwest::RequestBuilder {
    let req = match def.auth_header.as_str() {
        "Authorization: Bearer" => req.bearer_auth(token),
        "x-api-key" => req.header("x-api-key", token),
        "x-goog-api-key" => req.header("x-goog-api-key", token),
        other => match other.split_once(':') {
            Some((name, value)) => {
                let v = value.trim();
                if v.is_empty() {
                    req.header(name.trim(), format!("Bearer {token}"))
                } else {
                    req.header(name.trim(), format!("{v} {token}"))
                }
            }
            None => req,
        },
    };
    // The Anthropic Messages format requires its version header (the chat adapter sends the same
    // constant, crate::chat_format::ANTHROPIC_VERSION).
    if api_format == "anthropic_messages" {
        req.header("anthropic-version", crate::chat_format::ANTHROPIC_VERSION)
    } else {
        req
    }
}

pub async fn test(
    st: &AppState,
    ctx: &TenantCtx,
    service: &str,
    body: Value,
) -> ApiResult<ServiceProbeOut> {
    let spec = canonical_spec(service)?;
    let draft = parse_draft(spec, &body).map_err(fail)?;

    let row = {
        let mut tx = ctx.begin(&st.db).await?;
        row_in(&mut tx, service).await?
    };
    let stored_token = match &row {
        Some(row) if draft.token.is_none() => open_row_token(st.cfg.secrets(), ctx.tenant, row)?,
        _ => None,
    };
    let token = draft.token.clone().or(stored_token);

    let strata_app = match spec.key.as_str() {
        "strata_rag" if spec.strata_standard_dependency => Some(StrataApp::Rag),
        "strata_ingest" if spec.strata_standard_dependency => Some(StrataApp::Ingest),
        _ => None,
    };
    let deployment_url = match strata_app {
        Some(StrataApp::Rag) => st.cfg.strata_rag_url.clone(),
        Some(StrataApp::Ingest) => st.cfg.strata_ingest_url.clone(),
        None => None,
    };
    let source = if draft.used {
        "draft"
    } else if row.is_some() {
        "tenant"
    } else if strata_app.is_some() {
        "standard_dependency"
    } else {
        "unconfigured"
    }
    .to_string();
    let tenant_destination = draft
        .destination_url
        .clone()
        .or_else(|| row.as_ref().and_then(|r| r.destination_url.clone()));
    let destination_url = tenant_destination.clone().or(deployment_url);
    let api_format = draft
        .api_format
        .clone()
        .or_else(|| row.as_ref().and_then(|r| r.api_format.clone()))
        .or_else(|| default_format(spec))
        .or_else(|| inferred_probe_format(spec));

    let Some(dest) = destination_url.clone() else {
        return Ok(ServiceProbeOut {
            service: spec.key.clone(),
            source,
            destination_url: None,
            state: "unconfigured".to_string(),
            http_status: None,
            status_class: None,
            latency_ms: None,
            detail: Some("no destination is configured for this service".to_string()),
        });
    };
    // Draft values are never echoed: a probe that used a draft reports only the stored destination
    // (null when the tenant has no stored row).
    let response_destination = if draft.used {
        row.as_ref().and_then(|r| r.destination_url.clone())
    } else {
        Some(dest.clone())
    };
    let Some(fmt) = api_format else {
        return Err(fail(vec![issue(
            "api_format",
            "missing_required_field",
            "api_format is required to probe this service",
        )]));
    };
    let Some(path) = probe_path(spec, &fmt) else {
        return Err(fail(vec![issue(
            "api_format",
            "invalid_format",
            "no probe path is defined for this format",
        )]));
    };
    let probe_url = join_endpoint(&dest, &path);

    let started = Instant::now();
    // Evaluate the destination policy before the strata token short-circuit: a refused draft or
    // stored URL is `destination_not_allowed`, not `unconfigured`.
    let (url, builder) = match netguard::service_check_and_pin(
        &probe_url,
        st.cfg.source_fetch_allow_loopback || st.cfg.service_allow_loopback,
    )
    .await
    {
        Ok(pair) => pair,
        Err(denied) => {
            let state = if denied.reason_code == "unresolved_host" {
                "unreachable"
            } else {
                "destination_not_allowed"
            };
            audit_probe(st, ctx, &spec.key, source.as_str(), state, None).await;
            return Ok(ServiceProbeOut {
                service: spec.key.clone(),
                source,
                destination_url: response_destination.clone(),
                state: state.to_string(),
                http_status: None,
                status_class: None,
                latency_ms: None,
                detail: Some(denied.detail()),
            });
        }
    };
    // A tenant-chosen strata URL must carry the tenant's own token: the deployment/minted
    // standard-dependency credential is never sent to a tenant-chosen host.
    if strata_app.is_some() && tenant_destination.is_some() && token.is_none() {
        return Ok(ServiceProbeOut {
            service: spec.key.clone(),
            source,
            destination_url: response_destination,
            state: "unconfigured".to_string(),
            http_status: None,
            status_class: None,
            latency_ms: None,
            detail: Some(
                "the tenant override URL has no tenant token; no request was sent".to_string(),
            ),
        });
    }
    let client = match builder.build() {
        Ok(c) => c,
        Err(_) => {
            return Ok(ServiceProbeOut {
                service: spec.key.clone(),
                source,
                destination_url: response_destination.clone(),
                state: "unreachable".to_string(),
                http_status: None,
                status_class: None,
                latency_ms: None,
                detail: Some("the probe client could not be built".to_string()),
            });
        }
    };
    let mut req = client.get(url).timeout(PROBE_TIMEOUT);
    if let Some(app) = strata_app {
        // Match the invocation path (crate::services::strata_target): the stored/draft token is
        // the tenant override, else the deployment standard/minted credential. strata_rag carries
        // the tenant/app/actor headers; strata_ingest is Bearer only (contract v1).
        let cred = match token.as_deref() {
            Some(t) => {
                StrataCred::tenant_override(t.to_string(), ctx.tenant, app, st.cfg.service_actor)
            }
            None => {
                let static_token = match app {
                    StrataApp::Rag => st.cfg.strata_rag_token.as_deref(),
                    StrataApp::Ingest => st.cfg.strata_ingest_token.as_deref(),
                };
                st.strata_tokens
                    .cred_for(
                        app,
                        ctx.tenant,
                        static_token,
                        st.cfg.strata_tenant,
                        st.cfg.service_actor,
                    )
                    .await?
            }
        };
        req = cred.auth().apply(req);
    } else if let Some(t) = token.as_deref().filter(|t| !t.is_empty())
        && let Some(def) = format_def(&fmt)
    {
        req = probe_auth(req, def, &fmt, t);
    }
    let sent = req.send().await;
    let latency_ms = Some(started.elapsed().as_millis() as u64);
    let (state, http_status, status_class, detail) = match sent {
        Ok(resp) => {
            let status = resp.status();
            let code = status.as_u16();
            let class = format!("{}xx", code / 100);
            let (state, detail) = if status.is_success() {
                ("reachable", None)
            } else if code == 401 || code == 403 {
                (
                    "unauthorized",
                    Some(format!("the destination answered {code}")),
                )
            } else if status.is_redirection() {
                (
                    "unexpected_status",
                    Some(format!(
                        "the destination answered {code}; a redirect is not followed"
                    )),
                )
            } else {
                (
                    "unexpected_status",
                    Some(format!("the destination answered {code}")),
                )
            };
            (state, Some(code), Some(class), detail)
        }
        Err(e) => {
            let detail = if e.is_timeout() {
                "the destination timed out".to_string()
            } else {
                "the destination is unreachable".to_string()
            };
            ("unreachable", None, None, Some(detail))
        }
    };
    audit_probe(st, ctx, &spec.key, source.as_str(), state, http_status).await;
    Ok(ServiceProbeOut {
        service: spec.key.clone(),
        source,
        destination_url: response_destination,
        state: state.to_string(),
        http_status,
        status_class,
        latency_ms,
        detail,
    })
}

async fn audit_probe(
    st: &AppState,
    ctx: &TenantCtx,
    service: &str,
    source: &str,
    state: &str,
    http_status: Option<u16>,
) {
    let Ok(mut tx) = ctx.begin(&st.db).await else {
        return;
    };
    let _ = audit::record(
        &mut tx,
        &ctx.caller.actor,
        ctx.caller.actor_type(),
        "test",
        "tenant_service_endpoint",
        service,
        true,
        json!({"service": service, "source": source, "state": state, "http_status": http_status}),
    )
    .await;
    let _ = tx.commit().await;
}

// ---- strata standard dependency / override -----------------------------------------------------

struct StrataBase {
    base: String,
    /// The tenant's own override token. A tenant-chosen URL is never paired with the deployment or
    /// minted credential, so `None` is only possible when `base` is the deployment URL.
    tenant_token: Option<String>,
}

/// Resolve the strata base URL and any tenant token. A tenant override URL requires a tenant
/// token (missing is typed `unconfigured`); only a deployment standard-dependency URL may fall
/// back to the static/minted credential. `None` when no URL is configured anywhere.
fn resolve_strata_base(
    reg: Option<&ServiceRegistration>,
    cfg_url: Option<String>,
    service: &str,
) -> ApiResult<Option<StrataBase>> {
    if let Some(base) = reg.and_then(|r| r.destination_url.clone()) {
        let Some(token) = reg.and_then(|r| r.token.clone()) else {
            return Err(ApiError::Unavailable(
                "unconfigured",
                format!("unconfigured: {service} has a tenant override URL without a tenant token"),
            ));
        };
        return Ok(Some(StrataBase {
            base,
            tenant_token: Some(token),
        }));
    }
    let Some(base) = cfg_url else {
        return Ok(None);
    };
    Ok(Some(StrataBase {
        base,
        tenant_token: reg.and_then(|r| r.token.clone()),
    }))
}

/// The URL and credentials for a strata app acting for `tenant`: a tenant row overrides the URL
/// and/or token (`strata_rag` / `strata_ingest`), absent those the deployment standard dependency
/// and its static-pinned or minted token are used. A tenant-chosen URL without a tenant token is
/// typed `unconfigured`; `None` when no URL is configured anywhere.
pub async fn strata_target(
    st: &AppState,
    tenant: Uuid,
    app: StrataApp,
) -> ApiResult<Option<(String, StrataCred)>> {
    let (service, cfg_url, static_token) = match app {
        StrataApp::Rag => (
            "strata_rag",
            st.cfg.strata_rag_url.clone(),
            st.cfg.strata_rag_token.as_deref(),
        ),
        StrataApp::Ingest => (
            "strata_ingest",
            st.cfg.strata_ingest_url.clone(),
            st.cfg.strata_ingest_token.as_deref(),
        ),
    };
    resolve_strata_target(
        &st.db,
        st.cfg.secrets(),
        st.strata_tokens.as_ref(),
        tenant,
        app,
        service,
        cfg_url,
        static_token,
        st.cfg.strata_tenant,
        st.cfg.service_actor,
    )
    .await
}

/// One strata request acting for `tenant` as `app`: resolve its target (unconfigured is `name`'s 503) and
/// send `payload` with the resolved credentials. A tenant the static token is not pinned to is 409
/// `strata_not_provisioned_for_tenant`, and nothing is sent.
pub(crate) async fn strata_call(
    s: &AppState,
    tenant: Uuid,
    app: StrataApp,
    name: &'static str,
    method: Method,
    path: &str,
    payload: Payload,
) -> ApiResult<Reply> {
    strata_send(
        s,
        tenant,
        app,
        name,
        method,
        path,
        payload,
        Extra::default(),
    )
    .await
}

/// [`strata_call`] with per-call extras (an acting user and/or a timeout). Every strata request,
/// tenant override or deployment URL, goes through the pinned service destination guard: URL and
/// resolved-address checks, no redirects, no proxy. A policy refusal is typed
/// `destination_not_allowed` and a redirect answered by the destination is refused unfollowed.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn strata_send(
    s: &AppState,
    tenant: Uuid,
    app: StrataApp,
    name: &'static str,
    method: Method,
    path: &str,
    payload: Payload,
    extra: Extra,
) -> ApiResult<Reply> {
    let (base, cred) = strata_target(s, tenant, app)
        .await?
        .ok_or(ApiError::Upstream(name))?;
    upstream::call_pinned(
        name,
        &base,
        cred.auth(),
        method,
        path,
        payload,
        extra,
        s.cfg.source_fetch_allow_loopback || s.cfg.service_allow_loopback,
    )
    .await
}

/// 409 `strata_not_provisioned_for_tenant` when `app` is configured and its static token is not pinned to
/// `tenant` (minted tokens: the mint's refusal, and a minted token is cached for the call that follows).
/// Writes check it first, so the refusal is neither sent nor audited as a write attempt. Unconfigured passes:
/// the call itself is then the 503.
pub(crate) async fn provisioned_for(s: &AppState, tenant: Uuid, app: StrataApp) -> ApiResult<()> {
    // Resolve through the invocation path: a tenant override URL without a tenant token is
    // typed unconfigured, and the deployment credential is checked only for the deployment URL.
    strata_target(s, tenant, app).await?;
    Ok(())
}

/// Deployment-standard strata dependency defaults plus tenant-override resolution, for callers without an
/// `AppState` (the researcher binary): the same `tenant_service_endpoint` override row, else the deployment URL
/// with [`StrataTokens::cred_for`]'s static-pinned or minted token.
#[derive(Clone)]
pub struct StrataTargetConfig {
    pub db: PgPool,
    pub source_key: Option<SourceKey>,
    pub provider_keyring: Option<Keyring>,
    pub tokens: Arc<StrataTokens>,
    pub strata_rag_url: Option<String>,
    pub strata_rag_token: Option<String>,
    pub strata_ingest_url: Option<String>,
    pub strata_ingest_token: Option<String>,
    pub strata_tenant: Option<Uuid>,
    pub service_actor: Option<Uuid>,
}

impl StrataTargetConfig {
    /// The resolved strata URL and the tenant override token (when the tenant row carries one): the caller
    /// decides how to obtain the standard dependency token (for example the researcher's MCP credentials).
    pub async fn resolve_base(
        &self,
        tenant: Uuid,
        app: StrataApp,
    ) -> ApiResult<Option<(String, Option<String>)>> {
        let (service, cfg_url) = match app {
            StrataApp::Rag => ("strata_rag", self.strata_rag_url.clone()),
            StrataApp::Ingest => ("strata_ingest", self.strata_ingest_url.clone()),
        };
        let secrets = Secrets {
            source_key: self.source_key.as_ref(),
            keyring: self.provider_keyring.as_ref(),
        };
        let reg = load_registration_with(&self.db, tenant, service, secrets).await?;
        let Some(resolved) = resolve_strata_base(reg.as_ref(), cfg_url, service)? else {
            return Ok(None);
        };
        Ok(Some((resolved.base, resolved.tenant_token)))
    }

    /// The deployment standard-dependency credential (minted per tenant when bundle tokens are on, else the static
    /// token pinned to `strata_tenant`).
    pub async fn standard_cred(&self, tenant: Uuid, app: StrataApp) -> ApiResult<StrataCred> {
        let static_token = match app {
            StrataApp::Rag => self.strata_rag_token.as_deref(),
            StrataApp::Ingest => self.strata_ingest_token.as_deref(),
        };
        self.tokens
            .cred_for(
                app,
                tenant,
                static_token,
                self.strata_tenant,
                self.service_actor,
            )
            .await
    }

    pub async fn target(
        &self,
        tenant: Uuid,
        app: StrataApp,
    ) -> ApiResult<Option<(String, StrataCred)>> {
        let Some((base, token)) = self.resolve_base(tenant, app).await? else {
            return Ok(None);
        };
        let cred = match token {
            Some(t) => StrataCred::tenant_override(t, tenant, app, self.service_actor),
            None => self.standard_cred(tenant, app).await?,
        };
        Ok(Some((base, cred)))
    }
}

#[allow(clippy::too_many_arguments)]
async fn resolve_strata_target(
    db: &PgPool,
    secrets: Secrets<'_>,
    tokens: &StrataTokens,
    tenant: Uuid,
    app: StrataApp,
    service: &str,
    cfg_url: Option<String>,
    static_token: Option<&str>,
    strata_tenant: Option<Uuid>,
    service_actor: Option<Uuid>,
) -> ApiResult<Option<(String, StrataCred)>> {
    let reg = load_registration_with(db, tenant, service, secrets).await?;
    let Some(resolved) = resolve_strata_base(reg.as_ref(), cfg_url, service)? else {
        return Ok(None);
    };
    let cred = match resolved.tenant_token {
        Some(t) => StrataCred::tenant_override(t, tenant, app, service_actor),
        None => {
            tokens
                .cred_for(app, tenant, static_token, strata_tenant, service_actor)
                .await?
        }
    };
    Ok(Some((resolved.base, cred)))
}

// ---- local slot sync, durable outbox and drift reconcile ----------------------------------------

/// Due outbox rows attempted per tenant per drain pass.
const SLOT_SYNC_BATCH: i64 = 100;
/// Tenants drained per background tick, and reconciled per reconcile pass (bounded). Bound as
/// `integer` to match `carebus_slot_sync_due_tenants(integer)` /
/// `carebus_slot_sync_tenants(integer)`.
const SLOT_SYNC_TENANT_BATCH: i32 = 200;
const SLOT_SYNC_RECONCILE_BATCH: i32 = SLOT_SYNC_TENANT_BATCH;
const SLOT_SYNC_INTERVAL: Duration = Duration::from_secs(30);
const SLOT_SYNC_RECONCILE_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// How long a per-tenant drain lease is held (renewed before each claimed row); longer than one
/// provider push timeout (`SLOT_SYNC_TIMEOUT`), short enough that a crashed drainer recovers.
const SLOT_SYNC_LEASE_SECS: f64 = 600.0;

fn slot_owner_app(owner: &str) -> Option<StrataApp> {
    [StrataApp::Rag, StrataApp::Ingest]
        .into_iter()
        .find(|app| strata_app_name(*app) == owner)
}

fn strata_app_name(app: StrataApp) -> &'static str {
    match app {
        StrataApp::Rag => crate::strata::NAME,
        StrataApp::Ingest => crate::ingest::NAME,
    }
}

fn slot_owner_services(owner: &str) -> Vec<String> {
    catalogue()
        .services
        .iter()
        .filter_map(|s| {
            s.slot_sync
                .as_ref()
                .filter(|sl| sl.owner == owner)
                .map(|_| s.key.clone())
        })
        .collect()
}

/// The strata provider dialect for one slot and its `api_format`, or `None` when strata has no
/// dialect for it. strata_rag's chat client posts `{base_url}/chat/completions` (the OpenAI
/// dialect only), so only `openai_chat` maps to the `openai` chat dialect; the contract's other
/// chat formats (`inference_router`, `anthropic_messages`, `google_generate_content`) are skipped
/// instead of being pushed as `openai`.
fn slot_dialect(slot: &str, api_format: Option<&str>) -> Option<&'static str> {
    match slot {
        "embed" => Some("openai"),
        "rerank" => Some("cohere"),
        "ocr" => Some("mistral"),
        "chat" => (api_format == Some("openai_chat")).then_some("openai"),
        "vision" => Some("openai"),
        "transcribe" => Some("openai"),
        _ => None,
    }
}

/// The estate's own GPU gateway. strata accepts exactly this host over https (its
/// `trusted_provider_hosts`), although it resolves to a tailnet address inside the cluster.
const PLATFORM_GATEWAY_HOST: &str = "api.nonagentic.ai";

/// `raw` as strata takes a `base_url`: strata refuses a URL that is not written as it serialises
/// (its `parse_base_url`, trailing slashes aside), e.g. an upper-case host or a spelled-out default
/// port. One that does not parse is left as it is.
fn canonical_base_url(raw: &str) -> String {
    match reqwest::Url::parse(raw.trim()) {
        Ok(u) => u.as_str().trim_end_matches('/').to_string(),
        Err(_) => raw.to_string(),
    }
}

/// Why a slot destination must not be pushed to strata: strata only accepts a public https host
/// (`provider_host_not_allowed`).
/// The one exception is the estate gateway: https on the default port with exactly
/// [`PLATFORM_GATEWAY_HOST`] is pushed without resolving it; any other port, or a trailing root
/// dot, is `platform_internal_destination`.
/// A malformed or non-https destination fails closed as `invalid_destination` (never treated as
/// syncable); a public-looking host name is resolved (the same resolver the service destination
/// guard uses) and every resolved address must be public; any non-public answer skips the row.
pub async fn slot_sync_skip_reason(destination_url: &str) -> Option<(&'static str, String)> {
    slot_sync_skip_reason_with(destination_url, |host, port| async move {
        netguard::resolve_host_addrs(&host, port)
            .await
            .ok()
            .map(|addrs| -> Vec<std::net::IpAddr> { addrs.into_iter().map(|a| a.ip()).collect() })
    })
    .await
}

async fn slot_sync_skip_reason_with<F, Fut>(
    destination_url: &str,
    resolve: F,
) -> Option<(&'static str, String)>
where
    F: FnOnce(String, u16) -> Fut,
    Fut: std::future::Future<Output = Option<Vec<std::net::IpAddr>>>,
{
    let raw = destination_url.trim();
    let Ok(parsed) = reqwest::Url::parse(raw) else {
        return Some(("invalid_destination", "unparseable_url".to_string()));
    };
    let Some(host_str) = parsed.host_str().filter(|h| !h.trim().is_empty()) else {
        return Some(("invalid_destination", "missing_host".to_string()));
    };
    if parsed.scheme() != "https" {
        return Some(("invalid_destination", host_str.to_ascii_lowercase()));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Some(("invalid_destination", host_str.to_ascii_lowercase()));
    }
    if host_str == PLATFORM_GATEWAY_HOST && parsed.port().is_none() {
        return None;
    }
    let host = host_str
        .trim_end_matches('.')
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if host == PLATFORM_GATEWAY_HOST {
        return Some(("platform_internal_destination", host));
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        // An IP literal is classified by address, not by the dotless-name rule (IPv6 has no dot).
        return if netguard::is_public(ip) {
            None
        } else {
            Some(("non_public_destination", host))
        };
    }
    if netguard::internal_hostname(&host) {
        return Some(("internal_destination", host));
    }
    let port = parsed.port_or_known_default().unwrap_or(443);
    match resolve(host.clone(), port).await {
        None => Some(("unresolved_destination", host)),
        Some(addrs) if addrs.is_empty() || addrs.iter().any(|ip| !netguard::is_public(*ip)) => {
            Some(("non_public_destination", host))
        }
        Some(_) => None,
    }
}

/// One slot's admission decision for the owner's full-set PUT.
enum SlotDecision {
    /// The slot is admissible: its provider entry plus what was pushed (for `slot_sync_state`).
    Entry {
        entry: Map<String, Value>,
        state: SlotStateRow,
    },
    /// Never pushed to strata; skipped with a machine reason and a non-secret detail.
    Skipped {
        reason: &'static str,
        detail: String,
    },
}

/// What one local row contributed to the last successful provider PUT.
struct SlotStateRow {
    service: String,
    slot: String,
    base_url: String,
    dialect: String,
    model: String,
}

/// Decide whether `row` for `service`/`slot` may be pushed to strata, and build its provider
/// entry (including the stored tenant token as `api_key` when present).
async fn slot_entry(
    st: &AppState,
    tenant: Uuid,
    service: &str,
    slot: &SlotSpec,
    row: &EndpointRow,
) -> SlotDecision {
    let Some(base_url) = row.destination_url.clone() else {
        return SlotDecision::Skipped {
            reason: "missing_destination",
            detail: String::new(),
        };
    };
    if let Some((reason, host)) = slot_sync_skip_reason(&base_url).await {
        return SlotDecision::Skipped {
            reason,
            detail: host,
        };
    }
    let Some(model) = row.model.clone() else {
        return SlotDecision::Skipped {
            reason: "missing_model",
            detail: String::new(),
        };
    };
    // Strata-specific admission: embedding dimensions must be 1024 and a model must not carry '@'.
    // Such a row is skipped with a reason; strata would refuse it.
    if model.contains('@') {
        return SlotDecision::Skipped {
            reason: "model_contains_at",
            detail: model,
        };
    }
    let Some(dialect) = slot_dialect(&slot.slot, row.api_format.as_deref()) else {
        return SlotDecision::Skipped {
            reason: "unsupported_chat_format",
            detail: row.api_format.clone().unwrap_or_default(),
        };
    };
    let dims = if slot.slot == "embed" {
        let dims = row
            .settings
            .get("dimensions")
            .and_then(Value::as_i64)
            .unwrap_or(1024);
        if dims != 1024 {
            return SlotDecision::Skipped {
                reason: "dimensions_not_1024",
                detail: dims.to_string(),
            };
        }
        Some(dims)
    } else {
        None
    };
    let token = match open_row_token(st.cfg.secrets(), tenant, row) {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!(
                service = %service,
                code = e.code(),
                reason = "token_unavailable",
                "slot_sync_skipped"
            );
            return SlotDecision::Skipped {
                reason: "token_unavailable",
                detail: String::new(),
            };
        }
    };
    let base_url = canonical_base_url(&base_url);
    let pushed_base_url = base_url.clone();
    let pushed_model = model.clone();
    let mut obj = json!({
        "base_url": base_url,
        "dialect": dialect,
        "model": model,
        "model_id": null,
        "regions": ["eu"],
        "zdr": true,
    });
    if let Some(dims) = dims {
        obj["dims"] = json!(dims);
    }
    let token = token.filter(|t| !t.is_empty());
    if let Some(api_key) = token {
        obj["api_key"] = Value::String(api_key);
    }
    let entry = obj.as_object().cloned().unwrap_or_default();
    SlotDecision::Entry {
        entry,
        state: SlotStateRow {
            service: service.to_string(),
            slot: slot.slot.clone(),
            base_url: pushed_base_url,
            dialect: dialect.to_string(),
            model: pushed_model,
        },
    }
}

/// Push the tenant's current local registrations for one strata owner as a full set to
/// `PUT /api/tenant/providers`. Every synced slot carries its stored tenant token as `api_key`:
/// strata may not hold the secret for a first sync or a changed `base_url`, and omitting it would
/// make strata reject the whole full-set PUT (`api_key_required`) or keep the old host's secret.
///
/// `force` pushes even when the set is empty (a reconcile repair where strata still holds a tenant
/// registration). A set that is empty and was never pushed is not sent: a skipped row is never
/// pushed and an owner with no tenant registration needs no PUT. On success the last-pushed state
/// is recorded in `slot_sync_state`; on failure the error text (never a token) is returned.
///
/// strata answers for the set as a whole, so one bad slot would hold back its siblings: the slots it
/// refuses are taken out ([`isolate_refused_slots`]; `attempts` = failed pushes so far) and returned
/// as (service, reason), the rest is pushed.
async fn sync_slot_owner(
    st: &AppState,
    tenant: Uuid,
    owner: &str,
    force: bool,
    attempts: i32,
) -> Result<Vec<(String, String)>, String> {
    let app = slot_owner_app(owner).ok_or_else(|| format!("unknown strata owner {owner}"))?;
    let name = strata_app_name(app);
    let rows: Vec<ListedEndpoint> = {
        let mut tx = begin_scoped(&st.db, tenant, None)
            .await
            .map_err(|e| format!("local rows unreadable ({})", e.code()))?;
        let fetched: Result<Vec<ListedEndpoint>, sqlx::Error> = sqlx::query_as(
            "SELECT service, destination_url, provider, api_format, model, settings,
                    secret_sealed, secret_enc, secret_id, version
               FROM tenant_service_endpoint",
        )
        .fetch_all(&mut *tx)
        .await;
        match fetched {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(error = %e, owner, "tenant service slot sync could not read local rows");
                return Err("local rows unreadable".to_string());
            }
        }
    };
    let mut set: Map<String, Value> = Map::new();
    let mut states: Vec<SlotStateRow> = Vec::new();
    for listed in rows {
        let service = listed.service;
        let row = listed.row;
        let Some(spec) = spec(&service) else { continue };
        let Some(slot) = spec.slot_sync.as_ref() else {
            continue;
        };
        if slot.owner != owner {
            continue;
        }
        match slot_entry(st, tenant, &service, slot, &row).await {
            SlotDecision::Skipped { reason, detail } => {
                tracing::info!(service = %service, detail = %detail, reason = %reason, "slot_sync_skipped");
            }
            SlotDecision::Entry { entry, state } => {
                set.insert(slot.slot.clone(), Value::Object(entry));
                states.push(state);
            }
        }
    }
    let owner_services = slot_owner_services(owner);
    let has_state: bool = {
        let mut tx = begin_scoped(&st.db, tenant, None)
            .await
            .map_err(|e| format!("slot state unreadable ({})", e.code()))?;
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM slot_sync_state WHERE service = ANY($1))",
        )
        .bind(&owner_services)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| "slot state unreadable".to_string())?
    };
    if !force && set.is_empty() && !has_state {
        return Ok(Vec::new());
    }
    let (base, cred) = match strata_target(st, tenant, app).await {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(Vec::new()),
        Err(e) => {
            tracing::warn!(
                owner,
                code = e.code(),
                "tenant service slot sync has no strata target"
            );
            return Err(format!("strata target unavailable ({})", e.code()));
        }
    };
    let api = SlotProviders {
        st,
        name,
        base,
        cred,
    };
    let mut reply = api
        .call(Method::PUT, PROVIDERS, Payload::Json(json!(set)))
        .await?;
    let mut refused = Vec::new();
    if reply.status == StatusCode::UNPROCESSABLE_ENTITY && !set.is_empty() {
        refused = isolate_refused_slots(&api, &mut set, &mut states, attempts).await?;
        if !refused.is_empty() {
            reply = api
                .call(Method::PUT, PROVIDERS, Payload::Json(json!(set)))
                .await?;
        }
    }
    if !reply.status.is_success() {
        tracing::warn!(
            owner,
            status = reply.status.as_u16(),
            "tenant service slot sync was refused"
        );
        return Err(format!(
            "strata refused the provider sync (HTTP {})",
            reply.status.as_u16()
        ));
    }
    // Record what strata now holds for the owner: the pushed slots, or none when the full set is
    // empty (the whole-set PUT removed every omitted slot).
    let mut tx = begin_scoped(&st.db, tenant, None)
        .await
        .map_err(|e| format!("slot state write failed ({})", e.code()))?;
    sqlx::query("DELETE FROM slot_sync_state WHERE service = ANY($1)")
        .bind(&owner_services)
        .execute(&mut *tx)
        .await
        .map_err(|_| "slot state write failed".to_string())?;
    for s in &states {
        sqlx::query(
            "INSERT INTO slot_sync_state (tenant_id, service, base_url, dialect, model, pushed_at)
             VALUES ($1, $2, $3, $4, $5, now())",
        )
        .bind(tenant)
        .bind(&s.service)
        .bind(&s.base_url)
        .bind(&s.dialect)
        .bind(&s.model)
        .execute(&mut *tx)
        .await
        .map_err(|_| "slot state write failed".to_string())?;
    }
    tx.commit()
        .await
        .map_err(|_| "slot state write failed".to_string())?;
    Ok(refused)
}

/// The tenant's provider set at strata: `GET` reads it, `PUT` replaces the whole of it.
const PROVIDERS: &str = "/api/tenant/providers";
/// The `PUT`'s validation and live probe of one slot; stores nothing.
const PROVIDERS_TEST: &str = "/api/tenant/providers/test";
/// The push at which a registration strata holds is given up although only its provider does not
/// answer. strata probes unchanged slots too, so until then the siblings wait; with the backoff that
/// is about half an hour of outage. The slot's own retries register it again once the provider is back.
const SLOT_OUTAGE_ATTEMPTS: i32 = 8;

/// One strata owner's provider API for one sync.
struct SlotProviders<'a> {
    st: &'a AppState,
    name: &'static str,
    base: String,
    cred: StrataCred,
}

/// What strata's test said about one slot.
#[derive(Debug, PartialEq, Eq)]
enum SlotTest {
    Passed,
    /// `outage`: the provider did not answer properly, which may pass by itself.
    Refused {
        reason: String,
        outage: bool,
    },
}

impl SlotProviders<'_> {
    /// One call; `Err` = no answer (never a token in the text).
    async fn call(&self, method: Method, path: &str, payload: Payload) -> Result<Reply, String> {
        upstream::call_pinned(
            self.name,
            &self.base,
            self.cred.auth(),
            method,
            path,
            payload,
            Extra {
                timeout: Some(SLOT_SYNC_TIMEOUT),
                ..Extra::default()
            },
            self.st.cfg.source_fetch_allow_loopback || self.st.cfg.service_allow_loopback,
        )
        .await
        .map_err(|e| {
            tracing::warn!(
                owner = self.name,
                code = e.code(),
                error = %e,
                "tenant service slot sync failed"
            );
            format!("strata provider sync failed ({})", e.code())
        })
    }

    /// Whether strata would take `entry` as `slot`. `Err`: strata itself could not tell.
    async fn test(&self, slot: &str, entry: &Map<String, Value>) -> Result<SlotTest, String> {
        let mut body = entry.clone();
        body.insert("capability".into(), json!(slot));
        // strata_ingest's test takes no such field and strata_rag's does not use it.
        body.remove("concurrency");
        let reply = self
            .call(Method::POST, PROVIDERS_TEST, Payload::Json(json!(body)))
            .await?;
        slot_test_of(self.name, &reply, entry.get("api_key"))
    }
}

/// Read a `providers/test` answer. The error class is `error_class` (strata_rag) or the last word of
/// `detail` (strata_ingest); a class that is strata's own fault says nothing about the slot.
fn slot_test_of(name: &str, reply: &Reply, api_key: Option<&Value>) -> Result<SlotTest, String> {
    let clean = |text: &str| -> String {
        let text = match api_key.and_then(Value::as_str).filter(|k| !k.is_empty()) {
            Some(key) => text.replace(key, "[redacted]"),
            None => text.to_string(),
        };
        text.chars().take(300).collect()
    };
    if reply.status == StatusCode::UNPROCESSABLE_ENTITY {
        return Ok(SlotTest::Refused {
            reason: clean(&upstream::message(name, reply.status, &reply.body)),
            outage: false,
        });
    }
    let ok = reply.body.get("ok").and_then(Value::as_bool);
    match ok.filter(|_| reply.status.is_success()) {
        Some(true) => Ok(SlotTest::Passed),
        Some(false) => {
            let detail = reply.body["detail"].as_str().unwrap_or("the probe failed");
            let class = reply.body["error_class"]
                .as_str()
                .or_else(|| detail.rsplit(' ').next())
                .unwrap_or_default();
            if matches!(class, "internal" | "misconfigured") {
                return Err(format!("strata could not probe the provider ({class})"));
            }
            Ok(SlotTest::Refused {
                reason: clean(detail),
                outage: !matches!(class, "auth" | "invalid_request" | "invalid_response"),
            })
        }
        None => Err(format!(
            "strata refused the provider test (HTTP {})",
            reply.status.as_u16()
        )),
    }
}

/// The registration strata holds for a slot as a `PUT` entry: without `api_key`, so strata keeps the
/// key it has for the same `base_url`. `None` = no tenant registration.
fn held_registration(remote: Option<&Value>) -> Option<Map<String, Value>> {
    let remote = remote.filter(|r| capability_is_tenant(r))?;
    let mut entry = Map::new();
    for key in [
        "base_url",
        "dialect",
        "model",
        "model_id",
        "dims",
        "regions",
        "zdr",
        "timeout_ms",
        "concurrency",
        "thinking",
        "temperature",
    ] {
        if let Some(v) = remote.get(key).filter(|v| !v.is_null()) {
            entry.insert(key.to_string(), v.clone());
        }
    }
    Some(entry)
}

/// strata refused the whole set: find the slots it refuses and take them out of `set` and `states`,
/// so the owner's other slots, deletions included, still arrive. Such a slot keeps the registration
/// strata holds for it when strata still accepts that one, else it is left out. Returns the refused
/// services with strata's reason; none = no slot is to blame.
///
/// `Err` fails the whole push: strata did not answer, or a registration it holds fails only because
/// its provider is out and this is an earlier attempt than [`SLOT_OUTAGE_ATTEMPTS`].
async fn isolate_refused_slots(
    api: &SlotProviders<'_>,
    set: &mut Map<String, Value>,
    states: &mut Vec<SlotStateRow>,
    attempts: i32,
) -> Result<Vec<(String, String)>, String> {
    let mut culprits: Vec<(String, String)> = Vec::new();
    for (slot, entry) in set.iter() {
        let Some(entry) = entry.as_object() else {
            continue;
        };
        if let SlotTest::Refused { reason, .. } = api.test(slot, entry).await? {
            culprits.push((slot.clone(), reason));
        }
    }
    if culprits.is_empty() {
        return Ok(Vec::new());
    }
    let held = api.call(Method::GET, PROVIDERS, Payload::Empty).await?;
    if !held.status.is_success() {
        return Err(format!(
            "strata refused the provider read (HTTP {})",
            held.status.as_u16()
        ));
    }
    let mut refused = Vec::new();
    for (slot, reason) in culprits {
        let Some(at) = states.iter().position(|s| s.slot == slot) else {
            continue;
        };
        let service = states[at].service.clone();
        let mut kept = None;
        if let Some(entry) = held_registration(held.body.get(&slot)) {
            match api.test(&slot, &entry).await? {
                SlotTest::Passed => kept = Some(entry),
                SlotTest::Refused { reason, outage } => {
                    if outage && attempts + 1 < SLOT_OUTAGE_ATTEMPTS {
                        return Err(format!("{service}: {reason}"));
                    }
                }
            }
        }
        tracing::warn!(
            owner = api.name,
            service = %service,
            reason = %reason,
            kept = kept.is_some(),
            "slot_sync_slot_refused"
        );
        match kept {
            Some(entry) => {
                let text = |k: &str| {
                    entry
                        .get(k)
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string()
                };
                states[at].base_url = text("base_url");
                states[at].dialect = text("dialect");
                states[at].model = text("model");
                set.insert(slot, Value::Object(entry));
            }
            None => {
                set.remove(&slot);
                states.remove(at);
            }
        }
        refused.push((service, reason));
    }
    Ok(refused)
}

/// What one [`drain_slot_sync`] pass did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlotSyncDrained {
    pub succeeded: usize,
    failed: usize,
}

/// One outbox row claimed for a push (held only in memory while the HTTP call runs; no
/// transaction or row lock is open across the push). `key` is `(id, revision)`: the finalize
/// UPDATE guards the row by both.
struct ClaimedSlotSync {
    key: (i64, i64),
    service: String,
    attempts: i32,
    force_push: bool,
}

/// The outcome of one claimed row's push, applied in a new short transaction.
enum SlotSyncOutcome {
    Pushed,
    Failed(String),
}

/// Claim the per-tenant drain lease for this pass (short transaction; released by
/// [`release_slot_sync_lease`]). `false` means another drainer holds a live lease or the pass
/// lost it; the rows stay queued for the ticker.
async fn acquire_slot_sync_lease(st: &AppState, tenant: Uuid, owner: Uuid) -> ApiResult<bool> {
    let mut tx = begin_scoped(&st.db, tenant, None).await?;
    let won: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO slot_sync_lease (tenant_id, owner, lease_until)
         VALUES ($1, $2, now() + make_interval(secs => $3))
         ON CONFLICT (tenant_id) DO UPDATE
            SET owner = EXCLUDED.owner, lease_until = EXCLUDED.lease_until
          WHERE slot_sync_lease.lease_until <= now()
         RETURNING tenant_id",
    )
    .bind(tenant)
    .bind(owner)
    .bind(SLOT_SYNC_LEASE_SECS)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(won.is_some())
}

/// Release this pass's lease (a short transaction; a lease held by another owner is untouched).
async fn release_slot_sync_lease(st: &AppState, tenant: Uuid, owner: Uuid) {
    let mut tx = match begin_scoped(&st.db, tenant, None).await {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!(%tenant, error = %e, "slot_sync_lease_release_failed");
            return;
        }
    };
    if let Err(e) = sqlx::query("DELETE FROM slot_sync_lease WHERE tenant_id = $1 AND owner = $2")
        .bind(tenant)
        .bind(owner)
        .execute(&mut *tx)
        .await
    {
        tracing::warn!(%tenant, error = %e, "slot_sync_lease_release_failed");
        return;
    }
    if let Err(e) = tx.commit().await {
        tracing::warn!(%tenant, error = %e, "slot_sync_lease_release_failed");
    }
}

/// Claim one due outbox row (`running`) in a short transaction: renews this pass's lease, then
/// takes the oldest due row with `FOR UPDATE SKIP LOCKED` and commits. No lock is held across the
/// push. `None` when the lease was lost or no row is due.
async fn claim_slot_sync_row(
    st: &AppState,
    tenant: Uuid,
    lease_owner: Uuid,
) -> ApiResult<Option<ClaimedSlotSync>> {
    let mut tx = begin_scoped(&st.db, tenant, None).await?;
    let renewed: Option<Uuid> = sqlx::query_scalar(
        "UPDATE slot_sync_lease
            SET lease_until = now() + make_interval(secs => $3)
          WHERE tenant_id = $1 AND owner = $2 AND lease_until > now()
          RETURNING tenant_id",
    )
    .bind(tenant)
    .bind(lease_owner)
    .bind(SLOT_SYNC_LEASE_SECS)
    .fetch_optional(&mut *tx)
    .await?;
    if renewed.is_none() {
        tx.rollback().await?;
        return Ok(None);
    }
    let row: Option<(i64, String, i32, bool, i64)> = sqlx::query_as(
        "WITH next AS (
             SELECT id FROM slot_sync_outbox
              WHERE tenant_id = $1
                AND status <> 'succeeded'
                AND next_attempt_at <= now()
              ORDER BY created_at, id
              LIMIT 1
              FOR UPDATE SKIP LOCKED
         )
         UPDATE slot_sync_outbox o
            SET status = 'running', updated_at = now()
           FROM next
          WHERE o.id = next.id
         RETURNING o.id, o.service, o.attempts, o.force_push, o.revision",
    )
    .bind(tenant)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(row.map(
        |(id, service, attempts, force_push, revision)| ClaimedSlotSync {
            key: (id, revision),
            service,
            attempts,
            force_push,
        },
    ))
}

/// Apply one claimed row's outcome in a new short transaction, guarded by the claimed revision
/// and `running` status: a concurrent save (which reset the row to `pending` and bumped
/// `revision`) leaves it queued for the fresh state instead of being marked with a stale result.
async fn finalize_slot_sync_row(
    st: &AppState,
    tenant: Uuid,
    row: &ClaimedSlotSync,
    outcome: SlotSyncOutcome,
) -> ApiResult<bool> {
    let (id, revision) = row.key;
    let mut tx = begin_scoped(&st.db, tenant, None).await?;
    let n = match outcome {
        SlotSyncOutcome::Pushed => sqlx::query(
            "UPDATE slot_sync_outbox
                SET status = 'succeeded', attempts = attempts + 1, last_error = NULL,
                    force_push = false, updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND revision = $3 AND status = 'running'",
        )
        .bind(tenant)
        .bind(id)
        .bind(revision)
        .execute(&mut *tx)
        .await?
        .rows_affected(),
        SlotSyncOutcome::Failed(message) => {
            let attempts_next = row.attempts.saturating_add(1);
            let backoff = crate::metering::backoff_secs(attempts_next) as i64;
            let message: String = message.chars().take(500).collect();
            let n = sqlx::query(
                "UPDATE slot_sync_outbox
                    SET status = 'failed', attempts = $4, last_error = $5,
                        next_attempt_at = now() + make_interval(secs => $6),
                        updated_at = now()
                  WHERE tenant_id = $1 AND id = $2 AND revision = $3 AND status = 'running'",
            )
            .bind(tenant)
            .bind(id)
            .bind(revision)
            .bind(attempts_next)
            .bind(&message)
            .bind(backoff)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if n > 0 {
                tracing::warn!(
                    %tenant,
                    service = %row.service,
                    attempts = attempts_next,
                    error = %message,
                    "slot_sync_failed"
                );
            }
            n
        }
    };
    tx.commit().await?;
    Ok(n > 0)
}

/// A sibling's push left `service` out because strata refuses it: it shows as `failed` with the
/// reason and is retried like any failed row. A row still waiting for its own push stays as it is.
async fn record_refused_slot(
    st: &AppState,
    tenant: Uuid,
    service: &str,
    reason: &str,
) -> ApiResult<()> {
    let mut tx = begin_scoped(&st.db, tenant, None).await?;
    sqlx::query(
        "INSERT INTO slot_sync_outbox
             (tenant_id, service, status, attempts, last_error, next_attempt_at)
         VALUES ($1, $2, 'failed', 1, $3, now() + make_interval(secs => $4))
         ON CONFLICT (tenant_id, service) WHERE status <> 'succeeded' DO NOTHING",
    )
    .bind(tenant)
    .bind(service)
    .bind(reason.chars().take(500).collect::<String>())
    .bind(crate::metering::backoff_secs(1))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// One drained pass under a held lease: claim each due row in a short transaction, push outside
/// any transaction, then finalize in a new short transaction. Bounded to `SLOT_SYNC_BATCH` rows.
async fn drain_slot_sync_leased(
    st: &AppState,
    tenant: Uuid,
    lease_owner: Uuid,
) -> ApiResult<SlotSyncDrained> {
    let mut out = SlotSyncDrained::default();
    for _ in 0..SLOT_SYNC_BATCH {
        let Some(claimed) = claim_slot_sync_row(st, tenant, lease_owner).await? else {
            break;
        };
        let owner_slot = spec(&claimed.service)
            .and_then(|s| s.slot_sync.as_ref())
            .map(|slot| slot.owner.clone());
        let (outcome, pushed) = match owner_slot {
            Some(owner) => {
                match sync_slot_owner(st, tenant, &owner, claimed.force_push, claimed.attempts)
                    .await
                {
                    Ok(refused) => {
                        let mut outcome = (SlotSyncOutcome::Pushed, true);
                        for (service, reason) in refused {
                            if service == claimed.service {
                                outcome = (SlotSyncOutcome::Failed(reason), false);
                            } else {
                                record_refused_slot(st, tenant, &service, &reason).await?;
                            }
                        }
                        outcome
                    }
                    Err(message) => (SlotSyncOutcome::Failed(message), false),
                }
            }
            // Unknown service rows are never produced by the trigger; drop them quietly.
            None => (SlotSyncOutcome::Pushed, true),
        };
        if finalize_slot_sync_row(st, tenant, &claimed, outcome).await? {
            if pushed {
                out.succeeded += 1;
            } else {
                out.failed += 1;
            }
        }
    }
    Ok(out)
}

/// Drain the tenant's due slot-sync outbox rows: each due row pushes its strata owner's full
/// provider set and is marked `succeeded`, or `failed` with `attempts`, a bounded error (never a
/// token) and a doubling backoff (`next_attempt_at`). A row is due while `pending`/`running` or
/// once a `failed` row's backoff elapsed; a save/delete before the drain folds into the same
/// active row.
///
/// Drains are serialised per tenant with a lease row (across replicas), so two drains cannot push
/// the same owner's provider set out of order; a drain that cannot take the lease leaves the rows
/// for the ticker. The lease, row claim and finalize are each short transactions around the push:
/// no DB transaction or row lock is held across the provider HTTP call. The per-row revision guard
/// stops an in-flight push from marking a newer save (which bumped `revision`) succeeded.
pub async fn drain_slot_sync(st: &AppState, tenant: Uuid) -> ApiResult<SlotSyncDrained> {
    let lease_owner = Uuid::new_v4();
    if !acquire_slot_sync_lease(st, tenant, lease_owner).await? {
        return Ok(SlotSyncDrained::default());
    }
    let result = drain_slot_sync_leased(st, tenant, lease_owner).await;
    release_slot_sync_lease(st, tenant, lease_owner).await;
    result
}

/// What one [`reconcile_slot_sync`] pass did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlotSyncReconcile {
    tenants: usize,
    pub drift_found: usize,
    pub drift_cleared: usize,
    pub unreachable: usize,
    pub failed: usize,
}

/// The non-secret fields of strata's reported capability for a slot (never an api key).
fn observed_capability(remote: &Value) -> Value {
    let mut out = Map::new();
    for key in ["source", "base_url", "dialect", "model"] {
        if let Some(v) = remote.get(key).filter(|v| !v.is_null()) {
            out.insert(key.to_string(), v.clone());
        }
    }
    Value::Object(out)
}

fn capability_is_tenant(remote: &Value) -> bool {
    remote.get("source").and_then(Value::as_str) == Some("tenant")
}

/// Whether strata's reported capability for a slot matches what the local row expects (source,
/// base_url, model, dialect); `None` expects no tenant registration at all.
fn capability_matches(expected: Option<(&str, &str, &str)>, remote: &Value) -> bool {
    match expected {
        Some((base_url, dialect, model)) => {
            capability_is_tenant(remote)
                && remote
                    .get("base_url")
                    .and_then(Value::as_str)
                    .is_some_and(|u| u.trim_end_matches('/') == base_url.trim_end_matches('/'))
                && remote.get("model").and_then(Value::as_str) == Some(model)
                && remote.get("dialect").and_then(Value::as_str) == Some(dialect)
        }
        None => !capability_is_tenant(remote),
    }
}

/// Reconcile one tenant's local slot rows against strata's current provider capabilities for
/// both owners. Returns `(drift_found, drift_cleared, unreachable)`.
async fn reconcile_slot_sync_tenant(
    st: &AppState,
    tenant: Uuid,
) -> ApiResult<(usize, usize, usize)> {
    let rows: Vec<ListedEndpoint> = {
        let mut tx = begin_scoped(&st.db, tenant, None).await?;
        sqlx::query_as(
            "SELECT service, destination_url, provider, api_format, model, settings,
                    secret_sealed, secret_enc, secret_id, version
               FROM tenant_service_endpoint",
        )
        .fetch_all(&mut *tx)
        .await?
    };
    let mut found = 0;
    let mut cleared = 0;
    let mut unreachable = 0;
    for app in [StrataApp::Rag, StrataApp::Ingest] {
        let owner = strata_app_name(app);
        let (base, cred) = match strata_target(st, tenant, app).await {
            Ok(Some(t)) => t,
            Ok(None) => continue,
            Err(e) => {
                tracing::warn!(%tenant, owner, code = e.code(), "slot drift target unavailable");
                unreachable += 1;
                continue;
            }
        };
        let view = match upstream::call_pinned(
            strata_app_name(app),
            &base,
            cred.auth(),
            Method::GET,
            "/api/tenant/providers",
            Payload::Empty,
            Extra {
                timeout: Some(SLOT_SYNC_TIMEOUT),
                ..Extra::default()
            },
            st.cfg.source_fetch_allow_loopback || st.cfg.service_allow_loopback,
        )
        .await
        {
            Ok(reply) if reply.status.is_success() && reply.body.is_object() => reply.body,
            Ok(reply) => {
                tracing::warn!(%tenant, owner, status = reply.status.as_u16(), "slot drift read refused");
                unreachable += 1;
                continue;
            }
            Err(e) => {
                tracing::warn!(%tenant, owner, code = e.code(), "slot drift read failed");
                unreachable += 1;
                continue;
            }
        };
        for service in slot_owner_services(owner) {
            let Some(spec) = spec(&service) else { continue };
            let Some(slot) = spec.slot_sync.as_ref() else {
                continue;
            };
            let listed = rows.iter().find(|l| l.service == service);
            let expected = match listed {
                Some(listed) => match slot_entry(st, tenant, &service, slot, &listed.row).await {
                    SlotDecision::Entry { state, .. } => {
                        Some((state.base_url, state.dialect, state.model))
                    }
                    SlotDecision::Skipped { .. } => None,
                },
                None => None,
            };
            let null = Value::Null;
            let remote = view.get(&slot.slot).unwrap_or(&null);
            let expected_ref: Option<(&str, &str, &str)> = expected
                .as_ref()
                .map(|(b, d, m)| (b.as_str(), d.as_str(), m.as_str()));
            let expected_json = match &expected {
                Some((base_url, dialect, model)) => json!({
                    "source": "tenant",
                    "base_url": base_url,
                    "dialect": dialect,
                    "model": model,
                }),
                None => json!({"source": "none"}),
            };
            if capability_matches(expected_ref, remote) {
                let mut tx = begin_scoped(&st.db, tenant, None).await?;
                let n = sqlx::query(
                    "DELETE FROM slot_sync_drift WHERE tenant_id = $1 AND service = $2",
                )
                .bind(tenant)
                .bind(&service)
                .execute(&mut *tx)
                .await?
                .rows_affected();
                tx.commit().await?;
                if n > 0 {
                    cleared += 1;
                }
                continue;
            }
            let observed = observed_capability(remote);
            let mut tx = begin_scoped(&st.db, tenant, None).await?;
            sqlx::query(
                "INSERT INTO slot_sync_drift
                     (tenant_id, service, owner, slot, expected, observed, detected_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, now(), now())
                 ON CONFLICT (tenant_id, service) DO UPDATE
                    SET owner = EXCLUDED.owner, slot = EXCLUDED.slot,
                        expected = EXCLUDED.expected, observed = EXCLUDED.observed,
                        detected_at = CASE
                            WHEN slot_sync_drift.expected IS DISTINCT FROM EXCLUDED.expected
                              OR slot_sync_drift.observed IS DISTINCT FROM EXCLUDED.observed
                            THEN now() ELSE slot_sync_drift.detected_at END,
                        updated_at = now()",
            )
            .bind(tenant)
            .bind(&service)
            .bind(owner)
            .bind(&slot.slot)
            .bind(&expected_json)
            .bind(&observed)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "INSERT INTO slot_sync_outbox (tenant_id, service, force_push)
                 VALUES ($1, $2, true)
                 ON CONFLICT (tenant_id, service) WHERE status <> 'succeeded'
                 DO UPDATE SET status = 'pending', next_attempt_at = now(), force_push = true,
                               revision = slot_sync_outbox.revision + 1, updated_at = now()",
            )
            .bind(tenant)
            .bind(&service)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            found += 1;
        }
    }
    Ok((found, cleared, unreachable))
}

/// Advance the reconcile rotation cursor for `tenant` (least recently reconciled visits first).
async fn mark_reconcile_cursor(st: &AppState, tenant: Uuid) -> ApiResult<()> {
    let mut tx = begin_scoped(&st.db, tenant, None).await?;
    sqlx::query(
        "INSERT INTO slot_sync_reconcile (tenant_id, last_reconciled_at)
         VALUES ($1, now())
         ON CONFLICT (tenant_id) DO UPDATE SET last_reconciled_at = now()",
    )
    .bind(tenant)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Bounded cross-tenant read shared by the drain and reconcile passes; only tenant ids leave it.
async fn slot_sync_tenant_ids(
    st: &AppState,
    sql: &'static str,
    limit: i32,
) -> ApiResult<Vec<Uuid>> {
    let tenants = sqlx::query_scalar::<_, Uuid>(sql)
        .bind(limit)
        .fetch_all(&st.db)
        .await?;
    Ok(tenants)
}

/// Reconcile a bounded batch of tenants that hold slot-synced rows (or drift/outbox rows):
/// compare the tenant-owned slots against strata's current provider capabilities, record drift in
/// `slot_sync_drift` and enqueue the repair, and clear a drift record when the slot is aligned or
/// skipped. A strata owner that does not answer is left untouched (drift kept for the next pass).
/// The batch is rotated by `slot_sync_reconcile.last_reconciled_at` (least recently reconciled
/// first), so every tenant is eventually visited even beyond one batch.
pub async fn reconcile_slot_sync(st: &AppState) -> ApiResult<SlotSyncReconcile> {
    let tenants = slot_sync_tenant_ids(
        st,
        "SELECT id FROM carebus_slot_sync_tenants($1::integer)",
        SLOT_SYNC_RECONCILE_BATCH,
    )
    .await?;
    let mut report = SlotSyncReconcile::default();
    for tenant in tenants {
        match reconcile_slot_sync_tenant(st, tenant).await {
            Ok((found, cleared, unreachable)) => {
                report.tenants += 1;
                report.drift_found += found;
                report.drift_cleared += cleared;
                report.unreachable += unreachable;
            }
            Err(e) => {
                report.failed += 1;
                tracing::warn!(%tenant, error = %e, "slot_sync_reconcile_tenant_failed");
            }
        }
        if let Err(e) = mark_reconcile_cursor(st, tenant).await {
            report.failed += 1;
            tracing::warn!(%tenant, error = %e, "slot_sync_reconcile_cursor_failed");
        }
    }
    Ok(report)
}

/// Drain due outbox rows for a bounded batch of tenants (the background ticker's pass, and the
/// SQL entry point that lists tenants through `carebus_slot_sync_due_tenants(integer)`).
pub async fn drain_due_slot_sync(st: &AppState) -> ApiResult<()> {
    let tenants = slot_sync_tenant_ids(
        st,
        "SELECT id FROM carebus_slot_sync_due_tenants($1::integer)",
        SLOT_SYNC_TENANT_BATCH,
    )
    .await?;
    for tenant in tenants {
        if let Err(e) = drain_slot_sync(st, tenant).await {
            tracing::warn!(%tenant, error = %e, "slot_sync_drain_failed");
        }
    }
    Ok(())
}

/// The background slot-sync ticker: drains due outbox rows and reconciles strata drift. The drain
/// and reconcile loops run as independent tasks, so a slow reconcile pass (a strata outage) can
/// never delay a drain tick. Errors are logged and each loop goes on.
pub fn spawn_slot_sync_ticker(st: AppState) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let drain_st = st.clone();
        let drain = tokio::spawn(async move {
            let mut tick = tokio::time::interval(SLOT_SYNC_INTERVAL);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                if let Err(e) = drain_due_slot_sync(&drain_st).await {
                    tracing::warn!(error = %e, "slot_sync_drain_tick_failed");
                }
            }
        });
        let reconcile = tokio::spawn(async move {
            let mut tick = tokio::time::interval(SLOT_SYNC_RECONCILE_INTERVAL);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                match reconcile_slot_sync(&st).await {
                    Ok(r) if r.drift_found > 0 || r.drift_cleared > 0 => {
                        tracing::info!(report = ?r, "slot_sync_reconcile")
                    }
                    Ok(_) => {}
                    Err(e) => tracing::warn!(error = %e, "slot_sync_reconcile_failed"),
                }
            }
        });
        let _ = tokio::join!(drain, reconcile);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_base_url_takes_the_form_strata_serialises() {
        for raw in [
            "https://api.nonagentic.ai/embedding/v1",
            "https://api.nonagentic.ai:443/embedding/v1/",
            " https://API.Nonagentic.AI/embedding/v1",
        ] {
            assert_eq!(
                canonical_base_url(raw),
                "https://api.nonagentic.ai/embedding/v1"
            );
        }
        assert_eq!(
            canonical_base_url("https://api.example:8443/"),
            "https://api.example:8443"
        );
        assert_eq!(canonical_base_url("not a url"), "not a url");
    }

    #[test]
    fn a_slot_test_reads_both_stratas_answers() {
        let read = |status: u16, body: Value| {
            let reply = Reply {
                status: StatusCode::from_u16(status).unwrap(),
                body,
            };
            slot_test_of("strata", &reply, Some(&json!("k-123")))
        };
        assert_eq!(read(200, json!({"ok": true})), Ok(SlotTest::Passed));
        // strata_rag names the class in a field, strata_ingest at the end of `detail`.
        for (body, outage) in [
            (
                json!({"ok": false, "error_class": "auth", "detail": "no"}),
                false,
            ),
            (
                json!({"ok": false, "error_class": "timeout", "detail": "no"}),
                true,
            ),
            (
                json!({"ok": false, "detail": "the probe failed with error class auth"}),
                false,
            ),
            (
                json!({"ok": false, "detail": "the probe failed with error class retryable"}),
                true,
            ),
        ] {
            let Ok(SlotTest::Refused { outage: got, .. }) = read(200, body.clone()) else {
                panic!("refused: {body}");
            };
            assert_eq!(got, outage, "{body}");
        }
        assert_eq!(
            read(422, json!({"error": {"message": "bad key k-123"}})),
            Ok(SlotTest::Refused {
                reason: "bad key [redacted]".into(),
                outage: false
            })
        );
        // strata's own fault says nothing about the slot.
        assert!(
            read(
                200,
                json!({"ok": false, "error_class": "internal", "detail": "x"})
            )
            .is_err()
        );
        assert!(read(404, json!({})).is_err());
    }

    #[test]
    fn join_endpoint_does_not_repeat_a_version_prefix() {
        assert_eq!(
            join_endpoint("https://provider.example/v1", "/v1/chat/completions"),
            "https://provider.example/v1/chat/completions"
        );
        assert_eq!(
            chat_base_for_format("https://provider.example/v1", "openai_chat").unwrap(),
            "https://provider.example/v1"
        );
        assert_eq!(
            chat_base_for_format("https://provider.example", "inference_router").unwrap(),
            "https://provider.example/api"
        );
    }

    #[test]
    fn join_url_keeps_the_query_after_the_joined_path() {
        // No query on either side: plain join and version-prefix dedupe.
        assert_eq!(
            join_url("https://provider.example", "/v1/models").as_deref(),
            Some("https://provider.example/v1/models")
        );
        assert_eq!(
            join_url("https://provider.example/v1", "/v1/chat/completions").as_deref(),
            Some("https://provider.example/v1/chat/completions")
        );
        // A base query survives the joined path (the path is not appended into the query).
        assert_eq!(
            join_url(
                "https://api.example.com/v1?api-version=2024-01-01",
                "/v1/models"
            )
            .as_deref(),
            Some("https://api.example.com/v1/models?api-version=2024-01-01")
        );
        assert_eq!(
            join_endpoint(
                "https://api.example.com/v1?api-version=2024-01-01",
                "/v1/models"
            ),
            "https://api.example.com/v1/models?api-version=2024-01-01"
        );
        // Trailing slash on the base path does not disturb the query; a path query alone works too.
        assert_eq!(
            join_url(
                "https://api.example.com/v1/?api-version=2024-01-01",
                "/v1/models"
            )
            .as_deref(),
            Some("https://api.example.com/v1/models?api-version=2024-01-01")
        );
        assert_eq!(
            join_url("https://provider.example", "v1/models?limit=10").as_deref(),
            Some("https://provider.example/v1/models?limit=10")
        );
        // Both sides carry a query: base query first, incoming appended with `&`; neither is dropped.
        assert_eq!(
            join_url(
                "https://api.example.com/v1?api-version=2024-01-01",
                "/v1/models?limit=10"
            )
            .as_deref(),
            Some("https://api.example.com/v1/models?api-version=2024-01-01&limit=10")
        );
        // Fragments are refused on either side and an unparseable base yields nothing.
        for (base, path) in [
            ("https://api.example.com/v1#frag", "/v1/models"),
            ("https://api.example.com/v1", "/v1/models#frag"),
            ("not a url", "/v1/models"),
        ] {
            assert_eq!(join_url(base, path), None);
        }
    }

    #[test]
    fn request_urls_preserve_the_destination_query() {
        assert_eq!(
            format_request_url(
                "https://api.example.com/v1?api-version=2024-01-01",
                "openai_chat",
                Some("m")
            )
            .as_deref(),
            Some("https://api.example.com/v1/chat/completions?api-version=2024-01-01")
        );
        assert_eq!(
            chat_base_for_format(
                "https://api.example.com/v1?api-version=2024-01-01",
                "openai_chat"
            )
            .unwrap(),
            "https://api.example.com/v1?api-version=2024-01-01"
        );
    }

    #[test]
    fn the_catalogue_lists_every_canonical_service_in_order() {
        let keys: Vec<&str> = catalogue()
            .services
            .iter()
            .map(|s| s.key.as_str())
            .collect();
        assert_eq!(
            keys,
            [
                "llm_small",
                "llm_medium",
                "llm_large",
                "decision_model",
                "embedding",
                "reranker",
                "vlm",
                "ocr",
                "asr",
                "tts",
                "image_gen",
                "video_gen",
                "unlimited_svg",
                "jeveration",
                "docling",
                "media_discovery",
                "strata_rag",
                "strata_ingest"
            ]
        );
        assert_eq!(spec("strata_rag").unwrap().slot_sync, None);
        let media = spec("media_discovery").unwrap();
        assert_eq!(media.formats, vec!["native".to_string()]);
        assert_eq!(
            media.required_fields,
            vec!["destination_url".to_string(), "token".to_string()]
        );
        assert_eq!(probe_path(media, "native").as_deref(), Some("/health"));
        assert_eq!(
            spec("embedding").unwrap().slot_sync.as_ref().unwrap().slot,
            "embed"
        );
    }

    #[test]
    fn write_validation_covers_the_contract_codes() {
        let llm = spec("llm_small").unwrap();
        let err = parse_write_body(llm, &json!({"provider": "a", "nope": 1})).unwrap_err();
        assert_eq!(err[0].code, "invalid_field");

        let bad = parse_write_body(
            llm,
            &json!({"provider": "a", "api_format": "wrong", "destination_url": "https://93.184.216.34", "model": "m", "token": "t"}),
        )
        .unwrap();
        let e = check_write_fields(llm, bad, None).unwrap_err();
        assert!(e.iter().any(|i| i.code == "invalid_format"), "{e:?}");

        let missing = parse_write_body(
            llm,
            &json!({"provider": "a", "api_format": "openai_chat", "destination_url": "https://93.184.216.34", "model": "m"}),
        )
        .unwrap();
        let e = check_write_fields(llm, missing, None).unwrap_err();
        assert_eq!(e[0].code, "token_required", "{e:?}");

        let dotted = parse_write_body(
            llm,
            &json!({"provider": "a", "api_format": "openai_chat", "destination_url": "https://93.184.216.34", "model": "m", "token": "t", "settings": {"x": 1}}),
        )
        .unwrap_err();
        assert_eq!(dotted[0].code, "unknown_setting", "{dotted:?}");

        let conflict = parse_write_body(
            llm,
            &json!({"provider": "a", "api_format": "openai_chat", "destination_url": "https://93.184.216.34", "model": "m", "token": "t", "clear_token": true}),
        )
        .unwrap();
        let e = check_write_fields(llm, conflict, None).unwrap_err();
        assert_eq!(e[0].code, "clear_token_conflict", "{e:?}");
    }

    #[test]
    fn slot_dialect_matches_what_strata_accepts() {
        // TSCF.1.1 (intentional contract change): strata_rag's chat client posts
        // {base_url}/chat/completions (the OpenAI dialect only), so only openai_chat maps to the
        // openai chat dialect. This test previously asserted every chat format mapped to openai;
        // the contract's other chat formats have no strata dialect and are skipped instead.
        assert_eq!(slot_dialect("chat", Some("openai_chat")), Some("openai"));
        for fmt in [
            "inference_router",
            "anthropic_messages",
            "google_generate_content",
        ] {
            assert_eq!(slot_dialect("chat", Some(fmt)), None, "{fmt}");
        }
        assert_eq!(slot_dialect("chat", None), None);
        assert_eq!(
            slot_dialect("embed", Some("openai_embeddings")),
            Some("openai")
        );
        assert_eq!(
            slot_dialect("rerank", Some("cohere_rerank")),
            Some("cohere")
        );
        assert_eq!(slot_dialect("ocr", Some("/v1/ocr")), Some("mistral"));
        assert_eq!(slot_dialect("vision", Some("openai_chat")), Some("openai"));
        assert_eq!(
            slot_dialect("transcribe", Some("/v1/audio/transcriptions")),
            Some("openai")
        );
    }

    #[tokio::test]
    async fn slot_sync_skip_reason_covers_platform_internal_hosts() {
        for (url, reason) in [
            (
                "https://api.nonagentic.ai:8443/v1",
                "platform_internal_destination",
            ),
            (
                "https://api.nonagentic.ai./v1",
                "platform_internal_destination",
            ),
            ("http://api.nonagentic.ai/v1", "invalid_destination"),
            (
                "https://user:pw@api.nonagentic.ai/v1",
                "invalid_destination",
            ),
            ("https://cache.lan:9000/v1", "internal_destination"),
            (
                "https://carebus-api.care-bus.svc/v1",
                "internal_destination",
            ),
            ("https://localhost:8080/v1", "internal_destination"),
            ("https://printer.local/v1", "internal_destination"),
            ("https://10.0.0.5/v1", "non_public_destination"),
            ("https://172.16.0.9/v1", "non_public_destination"),
            ("https://127.0.0.1/v1", "non_public_destination"),
            ("https://[fd12:3456::10]/v1", "non_public_destination"),
            ("https://[::1]/v1", "non_public_destination"),
        ] {
            let got = slot_sync_skip_reason(url).await;
            assert_eq!(got.map(|(r, _)| r), Some(reason), "{url}");
        }
        assert!(
            slot_sync_skip_reason("https://93.184.216.34/v1")
                .await
                .is_none()
        );
    }

    /// The estate gateway is an ordinary provider although it resolves to a tailnet address; a
    /// lookalike host that does is still skipped.
    #[tokio::test]
    async fn slot_sync_pushes_the_estate_gateway_and_no_lookalike() {
        let address: std::net::IpAddr = "10.0.0.9".parse().unwrap();
        let tailnet = move |_host: String, _port: u16| async move { Some(vec![address]) };
        for url in [
            "https://api.nonagentic.ai/embedding/v1",
            "https://api.nonagentic.ai/ocr/v1",
            "https://API.nonagentic.ai:443/inference-router/v1",
        ] {
            assert_eq!(
                slot_sync_skip_reason_with(url, tailnet).await,
                None,
                "{url}"
            );
        }
        for url in [
            "https://evil.api.nonagentic.ai/embedding/v1",
            "https://api.nonagentic.ai.evil.example/embedding/v1",
            "https://xapi.nonagentic.ai/embedding/v1",
        ] {
            let got = slot_sync_skip_reason_with(url, tailnet).await;
            assert_eq!(got.map(|(r, _)| r), Some("non_public_destination"), "{url}");
        }
    }

    #[tokio::test]
    async fn slot_sync_skip_reason_resolves_every_hostname_address() {
        let resolve_to = |ips: &[&str]| {
            let ips: Vec<std::net::IpAddr> = ips.iter().map(|s| s.parse().unwrap()).collect();
            move |_host: String, _port: u16| {
                let ips = ips.clone();
                async move { Some(ips) }
            }
        };
        for (url, ips) in [
            ("https://private.example/v1", &["10.0.0.5"][..]),
            (
                "https://mixed.example/v1",
                &["93.184.216.34", "10.0.0.5"][..],
            ),
            ("https://ula.example/v1", &["fd12:3456::10"][..]),
        ] {
            let got = slot_sync_skip_reason_with(url, resolve_to(ips)).await;
            assert_eq!(got.map(|(r, _)| r), Some("non_public_destination"), "{url}");
        }
        assert!(
            slot_sync_skip_reason_with("https://public.example/v1", resolve_to(&["93.184.216.34"]))
                .await
                .is_none(),
            "a public hostname still syncs"
        );
        assert_eq!(
            slot_sync_skip_reason_with("https://gone.example/v1", |_h: String, _p: u16| async {
                None::<Vec<std::net::IpAddr>>
            })
            .await
            .map(|(r, _)| r),
            Some("unresolved_destination")
        );
    }

    #[test]
    fn write_validation_rejects_overlong_fields_before_storage() {
        let llm = spec("llm_small").unwrap();
        let err = parse_write_body(
            llm,
            &json!({
                "provider": "p".repeat(121),
                "api_format": "f".repeat(65),
                "model": "m".repeat(201),
                "destination_url": "https://93.184.216.34/v1",
                "token": "t"
            }),
        )
        .unwrap_err();
        let mut fields: Vec<&str> = err.iter().map(|i| i.field.as_str()).collect();
        fields.sort();
        assert_eq!(fields, vec!["api_format", "model", "provider"]);
        assert!(err.iter().all(|i| i.code == "invalid_field"), "{err:?}");
    }

    #[test]
    fn jeveration_probe_format_is_inferred_when_all_formats_share_the_path() {
        let jeveration = spec("jeveration").unwrap();
        assert_eq!(
            inferred_probe_format(jeveration).as_deref(),
            Some("/v1/text-to-image")
        );
        assert_eq!(inferred_probe_format(spec("llm_small").unwrap()), None);
    }

    #[test]
    fn decision_model_defaults_its_model_for_systemone() {
        let decision = spec("decision_model").unwrap();
        let parsed = parse_write_body(
            decision,
            &json!({"provider": "acme", "api_format": "systemone_jev", "destination_url": "https://93.184.216.34", "token": "t"}),
        )
        .unwrap();
        let checked = check_write_fields(decision, parsed, None).unwrap();
        assert_eq!(checked.model.as_deref(), Some("jev-latest"));
    }
}
