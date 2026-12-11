//! The conveyor capture family takes the case's own conversation: the id comes from the case link
//! (`chat::case_conv_key`), never from a plan slot the model fills; a case with no link fails before any
//! tool call. Redis is real.
use carebus::bus::Envelope;
use carebus::chat;
use carebus::domain::{
    RequestType, TOOL_CALL, WORK_FAILED, WORK_REQUESTED, WorkOutcome, WorkRequest,
};
use carebus::spaces::{ContextSpace, SpaceCatalog};
use carebus::worker::{CASE_NO_CONVERSATION, Worker, takes_conversation};
use serde_json::json;

use crate::common::{bus, entries, wait_entries};

fn lead_space() -> ContextSpace {
    ContextSpace {
        key: "website:lead".into(),
        area: "faq".into(),
        request_type: "lead".into(),
        required: vec!["name".into(), "email".into(), "company".into()],
        procedure: "website_capture_lead".into(),
    }
}

fn capture(case_id: &str) -> WorkRequest {
    WorkRequest {
        work_id: format!("{case_id}:0:lead:1"),
        idempotency_key: format!("{case_id}:0:lead"),
        case_id: case_id.into(),
        phase: 0,
        as_name: "lead".into(),
        worker: "crm".into(),
        action: "capture_lead".into(),
        args: json!({
            "name": "Ada Lovelace",
            "source": "website",
            "email": "ada@example.com",
            "company_name": "Analytical Engines"
        }),
        attempt: 1,
        request_type: RequestType::new("lead").unwrap(),
        side_effect: None,
    }
}

async fn work(w: &Worker, sp: &ContextSpace, req: &WorkRequest) {
    w.on_work(Envelope::new(&sp.topic(WORK_REQUESTED), "orchestrator", &req.case_id, req).unwrap())
        .await
        .unwrap();
}

#[test]
fn only_the_conversation_tools_take_the_cases_conversation() {
    for (worker, action) in [
        ("handover", "request"),
        ("crm", "capture_lead"),
        ("crm", "add_note"),
        ("crm", "link_contact_company"),
    ] {
        assert!(takes_conversation(worker, action), "{worker}.{action}");
    }
    for (worker, action) in [
        ("crm", "verify_customer"),
        ("order", "get_order"),
        ("faq", "ask"),
        ("handover", "status"),
        ("helpdesk", "create_ticket"),
    ] {
        assert!(!takes_conversation(worker, action), "{worker}.{action}");
    }
}

#[tokio::test]
async fn the_capture_call_carries_the_cases_own_conversation() {
    let bus = bus("capture-scope").await;
    let _: () = redis::cmd("SET")
        .arg(chat::case_conv_key(&bus, "CASE-l1"))
        .arg("conv-77")
        .query_async(&mut bus.conn())
        .await
        .unwrap();
    let sp = lead_space();
    let w = Worker::new(bus.clone(), "crm").with_spaces(SpaceCatalog::new(vec![sp.clone()]));
    work(&w, &sp, &capture("CASE-l1")).await;
    let calls: Vec<carebus::domain::ToolCall> = entries(&bus, &bus.streams.tool("crm"))
        .await
        .iter()
        .filter(|e| e.event() == Some(TOOL_CALL))
        .map(|e| e.payload_as().unwrap())
        .collect();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].mcp_tool, "crm_capture_lead");
    assert_eq!(calls[0].arguments["conversation_id"], "conv-77");
    assert_eq!(calls[0].arguments["name"], "Ada Lovelace");
    assert_eq!(calls[0].arguments["source"], "website");
    assert_eq!(calls[0].arguments["email"], "ada@example.com");
    assert_eq!(calls[0].arguments["company_name"], "Analytical Engines");
    // The capture tool mints its own idempotency key from the conversation id; a second key in the
    // arguments would fail its schema (additionalProperties: false).
    assert!(calls[0].arguments.get("idempotency_key").is_none());
}

#[tokio::test]
async fn a_link_written_just_after_the_case_publishes_is_waited_for() {
    // carebus-api links the case right after publishing it, in its own task; the step may arrive
    // first (measured 63 ms). The worker waits for the link instead of failing the case.
    let bus = bus("capture-race").await;
    let linked = bus.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        let _: Result<(), _> = redis::cmd("SET")
            .arg(chat::case_conv_key(&linked, "CASE-r1"))
            .arg("conv-race")
            .query_async(&mut linked.conn())
            .await;
    });
    let sp = lead_space();
    let w = Worker::new(bus.clone(), "crm").with_spaces(SpaceCatalog::new(vec![sp.clone()]));
    work(&w, &sp, &capture("CASE-r1")).await;
    let calls: Vec<carebus::domain::ToolCall> = entries(&bus, &bus.streams.tool("crm"))
        .await
        .iter()
        .filter(|e| e.event() == Some(TOOL_CALL))
        .map(|e| e.payload_as().unwrap())
        .collect();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].mcp_tool, "crm_capture_lead");
    assert_eq!(calls[0].arguments["conversation_id"], "conv-race");
}

#[tokio::test]
async fn a_case_without_a_conversation_fails_before_any_capture() {
    let bus = bus("capture-nolink").await;
    let sp = lead_space();
    let w = Worker::new(bus.clone(), "crm").with_spaces(SpaceCatalog::new(vec![sp.clone()]));
    work(&w, &sp, &capture("CASE-l2")).await;
    let failed: Vec<WorkOutcome> =
        wait_entries(&bus, &bus.streams.worker_results(&sp.area), 1, |e| {
            e.event() == Some(WORK_FAILED)
        })
        .await
        .iter()
        .map(|e| e.payload_as().unwrap())
        .collect();
    assert_eq!(failed[0].error.as_deref(), Some(CASE_NO_CONVERSATION));
    assert!(!failed[0].retryable);
    assert!(
        entries(&bus, &bus.streams.tool("crm")).await.is_empty(),
        "no crm_capture_lead"
    );
}
