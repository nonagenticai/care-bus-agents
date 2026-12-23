//! Tool executor: the MCP bridge. Consumes `tool.call` on every `bus:tool:{tool}`
//! (group `tool-executor`), calls the MCP server with a time limit, and publishes
//! `tool.response` on the same stream for the worker group.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use redis::AsyncCommands;

use crate::bus::{Bus, ConsumeOptions, Envelope};
use crate::chat;
use crate::domain::{
    TOOL_CALL, TOOL_PROGRESS, TOOL_RESPONSE, TOOLS, ToolCall, ToolProgress, ToolResponse,
    with_event,
};
use crate::gates::Verdict;
use crate::mcp::{McpClient, unconfirmed_scope};

pub const GROUP: &str = "tool-executor";

/// Start of the error text of a call the executor cut off at its time limit.
pub const TIMEOUT_ERROR: &str = "timeout after ";

/// Whether a tool error is the executor's time limit (as opposed to the tool failing).
pub fn is_timeout_error(error: &str) -> bool {
    error.starts_with(TIMEOUT_ERROR)
}

pub struct ToolExecutor<M: McpClient> {
    bus: Bus,
    mcp: M,
    /// Upper bound per call for every tool except `faq`; a shorter `timeout_ms` on the call wins.
    pub timeout: Duration,
    /// Upper bound per call for the `faq` tool (strata_rag `/api/ask` runs a generation).
    pub faq_timeout: Duration,
    /// Upper bound per call for the website action tools (book fulfilment, Keycloak, handover).
    pub action_timeout: Duration,
    pub consume: ConsumeOptions,
}

/// Decision D5: per-tool budget. `TOOL_TIMEOUT_MS_FAQ` (default 300000) for `faq`,
/// `TOOL_TIMEOUT_MS_ACTION` (default 30000) for the website actions, `TOOL_TIMEOUT_MS` (default 3000) otherwise.
/// faq is `strata_rag` `/api/ask` now: retrieval plus chat generation, whose own timeout is 240 s, so the
/// tool budget must sit above it (the deployment's 300 s matches this default).
pub fn tool_timeout(tool: &str, get: impl Fn(&str) -> Option<String>) -> Duration {
    let (key, default) = match tool {
        "faq" => ("TOOL_TIMEOUT_MS_FAQ", 300_000),
        // Website actions, including the conveyor capture family: a capture makes four sequential
        // writes (the card and three field values), so the 3 s read budget cut a live capture off.
        "ebook" | "early-access" | "handover" | "crm" => ("TOOL_TIMEOUT_MS_ACTION", 30_000),
        _ => ("TOOL_TIMEOUT_MS", 3_000),
    };
    Duration::from_millis(get(key).and_then(|v| v.parse().ok()).unwrap_or(default))
}

/// Extra time an entry may stay pending beyond the largest tool budget before another
/// replica may reclaim it (Redis round trips, publishing the response).
pub const RECLAIM_SLACK: Duration = Duration::from_secs(5);

/// An entry is pending for as long as its call runs. If `reclaim_idle` is not longer than
/// the largest budget plus `RECLAIM_SLACK`, other replicas take over healthy calls
/// mid-flight: duplicate responses, rising delivery counters, dead-lettered calls.
pub fn check_reclaim(
    reclaim_idle: Duration,
    timeout: Duration,
    faq_timeout: Duration,
) -> Result<()> {
    let budget = timeout.max(faq_timeout);
    anyhow::ensure!(
        reclaim_idle > budget + RECLAIM_SLACK,
        "tool-executor: consume reclaim_idle {} ms must exceed the largest tool budget {} ms + {} ms slack \
         (TOOL_TIMEOUT_MS / TOOL_TIMEOUT_MS_FAQ); raise reclaim_idle or lower the budgets",
        reclaim_idle.as_millis(),
        budget.as_millis(),
        RECLAIM_SLACK.as_millis()
    );
    Ok(())
}

/// The executor's reclaim window, derived from its own budgets so that raising
/// `TOOL_TIMEOUT_MS_FAQ` (a slower `local-llm` behind strata_rag `/api/ask`) never needs a
/// matching code change: the largest budget plus twice `RECLAIM_SLACK`, and never below the
/// bus default. A crashed replica's call is reclaimed this long after it stalled — the price of
/// not reclaiming healthy calls mid-flight.
pub fn reclaim_idle_for(timeout: Duration, faq_timeout: Duration) -> Duration {
    let derived = timeout.max(faq_timeout) + RECLAIM_SLACK + RECLAIM_SLACK;
    derived.max(ConsumeOptions::default().reclaim_idle)
}

impl<M: McpClient> ToolExecutor<M> {
    pub fn check_reclaim(&self) -> Result<()> {
        check_reclaim(
            self.consume.reclaim_idle,
            self.timeout.max(self.action_timeout),
            self.faq_timeout,
        )
    }

    pub fn new(bus: Bus, mcp: M) -> Self {
        let env = |k: &str| std::env::var(k).ok();
        let timeout = tool_timeout("order", env);
        let faq_timeout = tool_timeout("faq", env);
        let action_timeout = tool_timeout("ebook", env);
        Self {
            bus,
            mcp,
            timeout,
            faq_timeout,
            action_timeout,
            // One entry per read: an entry is only pending while its own call runs, never
            // while it waits behind others in a batch (where other replicas would reclaim it).
            consume: ConsumeOptions {
                batch: 1,
                reclaim_idle: reclaim_idle_for(timeout.max(action_timeout), faq_timeout),
                ..ConsumeOptions::default()
            },
        }
    }

    /// Refuses to start (see `check_reclaim`) before consuming anything.
    pub async fn run(self: Arc<Self>, consumer: &str) -> Result<()> {
        self.check_reclaim()?;
        // Obtain the tool catalogue before consuming any call: a call is then validated against
        // its tool's schema before it reaches the server. A failed warm is retried here (bounded) and
        // again on demand at the next call, and the client refreshes the catalogue after its TTL, so a
        // transient failure or an upstream schema change does not disable validation for the
        // process's life. A catalogue that cannot be fetched at all does not stop the executor — its
        // calls are sent unvalidated and the MCP server validates them, exactly as before this
        // validation existed.
        if let Err(e) = self.mcp.warm_catalogue().await {
            tracing::warn!(
                error = %e.message,
                "tool catalogue unavailable; calls are sent unvalidated and the MCP server validates them"
            );
        }
        let streams: Vec<String> = TOOLS.iter().map(|t| self.bus.streams.tool(t)).collect();
        let me = self.clone();
        self.bus
            .consume_all(streams, GROUP, consumer, self.consume.clone(), move |env| {
                let me = me.clone();
                async move { me.on_call(env).await }
            })
            .await
    }

    pub async fn on_call(&self, env: Envelope) -> Result<()> {
        if env.event() != Some(TOOL_CALL) {
            return Ok(()); // tool.response is for the worker group
        }
        let call: ToolCall = env.payload_as()?;
        // The response goes out in the call's context space: its topic prefix, no catalog lookup needed.
        let topic = with_event(&env.topic, TOOL_RESPONSE);
        let progress_topic = with_event(&env.topic, TOOL_PROGRESS);
        let done = self.bus.streams.key(&format!("done:call:{}", call.call_id));
        let inflight = self
            .bus
            .streams
            .key(&format!("inflight:call:{}", call.call_id));
        let mut c = self.bus.conn();
        let resp = match c.get::<_, Option<String>>(&done).await? {
            // A redelivery: answer with what the first delivery got, never call MCP again.
            Some(prev) => serde_json::from_str::<ToolResponse>(&prev)?,
            None => {
                // Claim the call before calling MCP. The claim outlives the call's own
                // time limit, so a crashed claimant cannot block a redelivery for long.
                let ttl = self.limit_for(&call).as_secs() + 5;
                let claimed: Option<String> = redis::cmd("SET")
                    .arg(&inflight)
                    .arg("1")
                    .arg("NX")
                    .arg("EX")
                    .arg(ttl)
                    .query_async(&mut c)
                    .await?;
                if claimed.is_some() {
                    let resp = self.execute(&call, &progress_topic).await;
                    let payload = serde_json::to_string(&resp)?;
                    let work = &call.work;
                    let env = Envelope::new(
                        &topic,
                        &format!("mcp:{}", work.worker),
                        &work.case_id,
                        &resp,
                    )?;
                    // The stored response and the entry carrying it share one pipeline: one round trip.
                    self.bus
                        .publish_with(&self.bus.streams.tool(&work.worker), &env, |pipe| {
                            pipe.cmd("SET")
                                .arg(&done)
                                .arg(payload)
                                .arg("EX")
                                .arg(86_400);
                        })
                        .await?;
                    return Ok(());
                } else {
                    // Another replica is executing this call. Answer if it has finished;
                    // otherwise fail this delivery so the entry stays pending and a later
                    // redelivery finds the stored response.
                    match c.get::<_, Option<String>>(&done).await? {
                        Some(prev) => serde_json::from_str::<ToolResponse>(&prev)?,
                        None => anyhow::bail!("call {} is in flight elsewhere", call.call_id),
                    }
                }
            }
        };
        let w = &call.work;
        self.bus
            .publish(
                &self.bus.streams.tool(&w.worker),
                &Envelope::new(&topic, &format!("mcp:{}", w.worker), &w.case_id, &resp)?,
            )
            .await?;
        Ok(())
    }

    /// The call's time limit: the tool budget, or the call's own `timeout_ms` if shorter.
    fn limit_for(&self, call: &ToolCall) -> Duration {
        let budget = match call.work.worker.as_str() {
            "faq" => self.faq_timeout,
            "ebook" | "early-access" | "handover" => self.action_timeout,
            _ => self.timeout,
        };
        budget.min(Duration::from_millis(call.timeout_ms.max(1)))
    }

    async fn execute(&self, call: &ToolCall, progress_topic: &str) -> ToolResponse {
        let limit = self.limit_for(call);
        let started = Instant::now();
        // The faq answer streams: the MCP server's progress messages become `tool.progress`
        // events on this call's tool stream while it runs, so the worker can gate on the
        // retrieval frame and relay content deltas to the visitor. Every other tool is one
        // call and one response, exactly as before.
        let streaming = call.mcp_tool == "faq_ask";
        let res = if streaming {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
            let relay = {
                let bus = self.bus.clone();
                let worker = call.work.worker.clone();
                let call_id = call.call_id.clone();
                let case_id = call.work.case_id.clone();
                let progress_topic = progress_topic.to_string();
                tokio::spawn(async move {
                    // The visitor's preview text is appended here, by the one process that runs
                    // this call, in the order the frames arrive. The worker group has several
                    // members, so appends from there landed as each consumer happened to finish
                    // and the visitor read the answer scrambled. One process, one call, one order.
                    let mut preview = Preview::default();
                    while let Some(chunk) = rx.recv().await {
                        let progress = ToolProgress {
                            call_id: call_id.clone(),
                            chunk: chunk.clone(),
                        };
                        let Ok(env) = Envelope::new(
                            &progress_topic,
                            &format!("mcp:{worker}"),
                            &case_id,
                            &progress,
                        ) else {
                            break;
                        };
                        if bus.publish(&bus.streams.tool(&worker), &env).await.is_err() {
                            break;
                        }
                        preview.offer(&bus, &case_id, &call_id, &chunk).await;
                    }
                })
            };
            let out = tokio::time::timeout(
                limit,
                self.mcp
                    .call_tool_with_progress(&call.mcp_tool, call.arguments.clone(), tx),
            )
            .await;
            // The call's future owns the sender: drained, the relay ends. Awaiting it keeps
            // every progress event ahead of the response on the stream.
            let _ = relay.await;
            out
        } else {
            tokio::time::timeout(
                limit,
                self.mcp.call_tool(&call.mcp_tool, call.arguments.clone()),
            )
            .await
        };
        let latency_ms = started.elapsed().as_millis() as u64;
        let (ok, result, error, retryable) = match res {
            // Checked before the answer is stored or published: an unconfirmed store filter drops it.
            Ok(Ok(v)) => match unconfirmed_scope(&call.arguments, &v) {
                None => (true, Some(v), None, false),
                Some(e) => {
                    tracing::warn!(call = %call.call_id, tool = %call.mcp_tool, "{e}");
                    (false, None, Some(e.to_string()), false)
                }
            },
            Ok(Err(e)) => (false, None, Some(e.message), e.retryable),
            Err(_) => (
                false,
                None,
                Some(format!("{TIMEOUT_ERROR}{} ms", limit.as_millis())),
                true,
            ),
        };
        ToolResponse {
            call_id: call.call_id.clone(),
            mcp_tool: call.mcp_tool.clone(),
            ok,
            result,
            error,
            retryable,
            latency_ms,
        }
    }
}

/// How long the first content frame waits for the response gate's verdict: the retrieval frame is
/// published just before it, and the worker evaluates the gate on that. The budget is the whole
/// gate budget (`gates::GATE_BUDGET_SECS`), because the worker has to pick the retrieval frame up
/// from its own stream first. Past this, the preview is dropped (fail closed) and the composed
/// answer still reaches the visitor.
const PREVIEW_VERDICT_WAIT: Duration = Duration::from_secs(crate::gates::GATE_BUDGET_SECS);

/// The visitor's preview of one call's answer: its content frames appended to the conversation log
/// as `agent_delta`, in the order the model produced them, and only when the response gate allows.
///
/// The verdict is read once, when the first content frame arrives, and remembered: a call's deltas
/// share one gate result, so reading it per frame would only add latency to the later frames.
#[derive(Default)]
struct Preview {
    /// `None` until the gate's verdict is known; `Some(true)` means preview text may be shown.
    allowed: Option<bool>,
}

impl Preview {
    /// Append `chunk` when it is a content delta and the gate allows it. The event carries the
    /// call id (the work id, including the attempt) so a retried attempt replaces the preview.
    async fn offer(&mut self, bus: &Bus, case_id: &str, call_id: &str, chunk: &str) {
        if self.allowed == Some(false) {
            return;
        }
        let Ok(frame) = serde_json::from_str::<serde_json::Value>(chunk) else {
            return;
        };
        if frame.get("type").and_then(serde_json::Value::as_str) != Some("delta") {
            return;
        }
        let Some(text) = frame
            .get("text")
            .and_then(serde_json::Value::as_str)
            .filter(|t| !t.is_empty())
        else {
            return;
        };
        if self.allowed.is_none() {
            self.allowed = Some(preview_allowed(bus, case_id).await);
        }
        if self.allowed != Some(true) {
            return;
        }
        let conv: Option<String> = bus
            .conn()
            .get(chat::case_conv_key(bus, case_id))
            .await
            .ok()
            .flatten();
        let Some(conv) = conv else {
            return;
        };
        let event = chat::ChatEvent::new(&conv, chat::AGENT_DELTA, text, Some(case_id.to_string()))
            .with_call_id(call_id.to_string());
        if let Err(e) = chat::append_and_publish(bus, &event).await {
            tracing::warn!(case = %case_id, error = %format!("{e:#}"), "preview delta not appended");
        }
    }
}

/// Whether the response gate lets preview text through: the verdict the worker stores on the
/// retrieval frame. Waits up to [`PREVIEW_VERDICT_WAIT`] for it, then fails closed.
async fn preview_allowed(bus: &Bus, case_id: &str) -> bool {
    let key = chat::gate_key(bus, case_id);
    let deadline = Instant::now() + PREVIEW_VERDICT_WAIT;
    loop {
        let stored: Option<String> = bus.conn().get(&key).await.ok().flatten();
        if let Some(stored) = stored {
            // An unreadable verdict is a closed one: the preview is not something to guess at.
            return serde_json::from_str::<Verdict>(&stored).is_ok_and(|v| !v.stops());
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}
