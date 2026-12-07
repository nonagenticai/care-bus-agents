//! conveyor: the upload dual-write (`conveyor::dual_write`) and the researcher's `drawing_vectorise` tool,
//! against a stub conveyor. No database: these exercise the HTTP client and the tool's gating.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use carebus::mcp_http::{FnSource, HttpMcp, McpCredentials, TenantCredentials};
use carebus_api::conveyor::{ConveyorCfg, MAX_DOCUMENT_BYTES, dual_write};
use carebus_api::research::Profile;
use carebus_api::research::tools::{DRAWING_VECTORISE, LiveTools, StepStatus, ToolCtx, ToolSet};
use serde_json::{Value, json};
use uuid::Uuid;

const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>";

#[derive(Default)]
struct Seen {
    /// (title, authorization, content_base64) of every `documents.create`
    documents: Vec<(String, String, String)>,
    /// (document, authorization) of every `media.generate_svg`
    renders: Vec<(String, String)>,
}

type Shared = Arc<Mutex<Seen>>;

/// A stub conveyor: `documents.create` answers 201 `{output: {id}}`, or 500 for the title `boom.png`;
/// `media.generate_svg` answers 200 `{output: {svg, document}}`.
async fn stub() -> (String, Shared) {
    let seen: Shared = Arc::default();
    let (d, r) = (seen.clone(), seen.clone());
    let app = Router::new()
        .route(
            "/api/actions/documents.create/invocations",
            post(move |h: HeaderMap, axum::Json(v): axum::Json<Value>| {
                let seen = d.clone();
                async move {
                    let input = &v["input"];
                    let title = input["title"].as_str().unwrap_or("").to_string();
                    let bearer = bearer(&h);
                    seen.lock().unwrap().documents.push((
                        title.clone(),
                        bearer,
                        input["content_base64"].as_str().unwrap_or("").to_string(),
                    ));
                    if title == "boom.png" {
                        return (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            axum::Json(json!({"error": {"message": "render failed"}})),
                        )
                            .into_response();
                    }
                    (
                        StatusCode::CREATED,
                        axum::Json(json!({"output": {"id": Uuid::new_v4().to_string()}})),
                    )
                        .into_response()
                }
            }),
        )
        .route(
            "/api/actions/media.generate_svg/invocations",
            post(move |h: HeaderMap, axum::Json(v): axum::Json<Value>| {
                let seen = r.clone();
                async move {
                    let document = v["input"]["document"].as_str().unwrap_or("").to_string();
                    seen.lock()
                        .unwrap()
                        .renders
                        .push((document.clone(), bearer(&h)));
                    axum::Json(json!({"output": {"svg": SVG, "document": {"id": document}}}))
                }
            }),
        );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (url, seen)
}

fn bearer(h: &HeaderMap) -> String {
    h.get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string()
}

fn mcp_licence(token: &'static str) -> Arc<HttpMcp> {
    Arc::new(HttpMcp::new(
        "http://127.0.0.1:9/mcp".into(),
        TenantCredentials::new(FnSource(move |_tenant: Uuid, _fresh: bool| async move {
            McpCredentials::new(token, "strata", Instant::now() + Duration::from_secs(600))
        })),
    ))
}

fn ctx<'a>(tenant: Uuid, stores: &'a [String]) -> ToolCtx<'a> {
    ToolCtx {
        tenant,
        profile: Profile::Research,
        store_ids: stores,
        actor: None,
        run: None,
        created_by: "",
    }
}

/// The dual-write stores image parts only, skips a part over the 10 MiB cap, and tolerates a refused document:
/// the upload continues (this returns, it does not fail) and only successful ids are recorded.
#[tokio::test]
async fn the_dual_write_stores_images_only_within_the_cap_and_tolerates_failure() {
    let (url, seen) = stub().await;
    let cfg = ConveyorCfg { url };
    let http = reqwest::Client::new();
    let small = vec![7u8; 16];
    let over = vec![7u8; MAX_DOCUMENT_BYTES + 1];
    let ids = dual_write(
        &http,
        &cfg,
        "lic-tenant",
        [
            ("photo.png", "image/png", small.as_slice()),
            ("notes.pdf", "application/pdf", small.as_slice()),
            ("huge.png", "image/png", over.as_slice()),
            ("boom.png", "image/png", small.as_slice()),
            ("two.jpg", "image/jpeg", small.as_slice()),
        ],
    )
    .await;
    assert_eq!(ids.len(), 2, "only the two successful images are recorded");
    let g = seen.lock().unwrap();
    assert_eq!(
        g.documents.iter().map(|d| d.0.as_str()).collect::<Vec<_>>(),
        ["photo.png", "boom.png", "two.jpg"],
        "the PDF and the over-cap image never reach conveyor"
    );
    assert!(
        g.documents.iter().all(|d| d.1 == "Bearer lic-tenant"),
        "every call carries the tenant's bearer"
    );
}

/// `drawing_vectorise` renders a document as the run's tenant and returns the SVG text.
#[tokio::test]
async fn drawing_vectorise_renders_a_document_as_the_runs_tenant() {
    let (url, seen) = stub().await;
    let tools = LiveTools::new(Some(mcp_licence("lic-A")), None, reqwest::Client::new())
        .with_conveyor(Some(ConveyorCfg { url }));
    let stores = vec![];
    let document = Uuid::new_v4();
    let c = ctx(Uuid::new_v4(), &stores);
    let out = tools
        .call(
            &c,
            DRAWING_VECTORISE,
            &json!({"document": document.to_string()}),
        )
        .await;
    assert_eq!(out.status, StepStatus::Ok, "{}", out.text);
    assert_eq!(out.text, SVG);
    let specs = tools.specs(&c).await;
    assert!(
        specs
            .iter()
            .any(|s| s["function"]["name"] == DRAWING_VECTORISE),
        "the tool is offered when conveyor and MCP are configured"
    );
    let g = seen.lock().unwrap();
    assert_eq!(
        g.renders,
        vec![(document.to_string(), "Bearer lic-A".to_string())]
    );
}

/// Without `CONVEYOR_URL` the tool is not offered and refuses visibly; `document` must be a uuid.
#[tokio::test]
async fn drawing_vectorise_refuses_when_conveyor_is_unconfigured() {
    let tools = LiveTools::new(Some(mcp_licence("lic-A")), None, reqwest::Client::new());
    let stores = vec![];
    let c = ctx(Uuid::new_v4(), &stores);
    let out = tools
        .call(
            &c,
            DRAWING_VECTORISE,
            &json!({"document": Uuid::new_v4().to_string()}),
        )
        .await;
    assert_eq!(out.status, StepStatus::Denied);
    assert!(out.text.contains("not configured"), "{}", out.text);
    let specs = tools.specs(&c).await;
    assert!(
        specs
            .iter()
            .all(|s| s["function"]["name"] != DRAWING_VECTORISE),
        "the tool is not offered without conveyor"
    );

    // Configured, but `document` is not an id: a visible error, never a call.
    let (url, seen) = stub().await;
    let tools = LiveTools::new(Some(mcp_licence("lic-A")), None, reqwest::Client::new())
        .with_conveyor(Some(ConveyorCfg { url }));
    let out = tools
        .call(&c, DRAWING_VECTORISE, &json!({"document": "not-a-uuid"}))
        .await;
    assert_eq!(out.status, StepStatus::Error, "{}", out.text);
    assert!(seen.lock().unwrap().renders.is_empty());
}
