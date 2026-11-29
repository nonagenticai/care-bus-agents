//! `tool-executor` — consumes tool.call on bus:tool:* of every registered scope, calls MCP, publishes tool.response.
//! `MCP_URL` is required: the binary never serves the compiled test double's demo records.
//! Real MCP: one client, one session PER TENANT, every call made with the scope tenant's own care-bus licence and
//! strata-rag token, fetched from carebus-api (`CAREBUS_API_URL` / `CAREBUS_API_TOKEN`, crate::mcp_http). A tenant
//! whose credentials cannot be fetched gets no MCP call.
use std::sync::Arc;

use carebus::Scope;
use carebus::executor::ToolExecutor;
use carebus::mcp::McpClient;
use carebus::mcp_http::HttpMcp;
use carebus::supervisor::run_per_scope;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    carebus::init_tracing();
    let root = carebus::bus_from_env().await?;
    let consumer = carebus::consumer_name("tool-executor");
    let mcp_url = carebus::optional_var("MCP_URL").ok_or_else(|| {
        anyhow::anyhow!("MCP_URL is required: the tool executor never serves compiled demo data")
    })?;
    tracing::info!(%consumer, %mcp_url, "tool-executor consuming bus:tool:* per scope -> MCP_URL, as each scope's tenant");
    let mcp = Arc::new(HttpMcp::from_env()?);
    serve(root, consumer, move |s: &Scope| mcp.for_tenant(s.tenant)).await
}

/// One executor per scope, with the MCP client `client` builds for that scope.
async fn serve<M, F>(root: carebus::Bus, consumer: String, client: F) -> anyhow::Result<()>
where
    M: McpClient,
    F: Fn(&Scope) -> M + Send + Sync + 'static,
{
    run_per_scope(root, "tool-executor", move |bus, s| {
        let ex = ToolExecutor::new(bus, client(&s));
        let consumer = consumer.clone();
        async move { Arc::new(ex).run(&consumer).await }
    })
    .await
}
