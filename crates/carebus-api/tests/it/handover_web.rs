//! The operator side of a handover, over the web channel: the channel door accepts an operator's message for a
//! topic of its own tenant and job (and only an allowed operator), writes it as a `human` event the visitor's
//! events route replays, and `/auto` releases the conversation; a visitor's message while a person holds the chat
//! goes into the topic instead of running a turn. The Bot API is a local stub.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::routing::post;
use serde_json::{Value, json};

use carebus_api::handover::HandoverConfig;

const HEADER: &str = "x-carebus-webchat-secret";
const OPERATOR: i64 = 42;
const CHAT: i64 = -1001234567890;
const THREAD: i64 = 9;

/// A Bot API stub: records every call body and answers `ok` (`createForumTopic` mints [`THREAD`]).
async fn bot_stub() -> (String, Arc<Mutex<Vec<Value>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let app = Router::new().fallback(post(move |axum::Json(body): axum::Json<Value>| {
        let s = s.clone();
        async move {
            s.lock().unwrap().push(body);
            axum::Json(
                json!({"ok": true, "result": {"message_thread_id": THREAD, "message_id": 1}}),
            )
        }
    }));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (url, seen)
}

async fn env_with_bot(test: &str) -> (crate::common::TestEnv, Arc<Mutex<Vec<Value>>>) {
    let (url, seen) = bot_stub().await;
    let e = crate::common::env_with_rules(test, move |cfg| {
        cfg.handover = Some(HandoverConfig {
            api_url: url,
            bot_token: "123:abc".into(),
            chat_id: CHAT,
            operator_ids: vec![OPERATOR],
        });
    })
    .await;
    (e, seen)
}

fn request(method: &str, uri: &str, secret: Option<&str>, body: Option<Value>) -> Request<Body> {
    let mut b = Request::builder().method(method).uri(uri);
    if let Some(secret) = secret {
        b = b.header(HEADER, secret);
    }
    match body {
        Some(v) => {
            b = b.header("content-type", "application/json");
            b.body(Body::from(v.to_string())).unwrap()
        }
        None => b.body(Body::empty()).unwrap(),
    }
}

async fn register(e: &crate::common::TestEnv) -> (String, String) {
    let (s, body) = crate::common::send(
        &e.app,
        crate::common::json(
            "PUT",
            &crate::common::j("/channels/webchat"),
            Some(&crate::common::admin()),
            json!({"label": "test"}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{body}");
    (
        body["key"].as_str().expect("key").to_string(),
        body["secret"].as_str().expect("secret").to_string(),
    )
}

/// A conversation with one visitor message in it; returns its id.
async fn conversation(e: &crate::common::TestEnv, key: &str, secret: &str) -> String {
    let uri = format!("/api/channel/webchat/{key}/messages");
    let (s, body) = crate::common::send(
        &e.app,
        request(
            "POST",
            &uri,
            Some(secret),
            Some(json!({"session_key": "s1", "text": "Hello"})),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{body}");
    body["conversation_id"].as_str().expect("id").to_string()
}

async fn open_handover(e: &crate::common::TestEnv, id: &str) {
    let (s, body) = crate::common::send(
        &e.app,
        crate::common::json(
            "POST",
            "/api/internal/handover",
            Some("svc-test-token"),
            json!({"tenant_id": crate::common::BOOT_TENANT,
                   "job": crate::common::BOOT_JOB,
                   "conversation_id": id,
                   "reason": "I want to talk to George"}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(body["thread_id"], json!(THREAD));
}

fn reply(key: &str, secret: &str, from: i64, text: &str) -> Request<Body> {
    request(
        "POST",
        &format!("/api/channel/webchat/{key}/handover/reply"),
        Some(secret),
        Some(json!({"chat_id": CHAT, "thread_id": THREAD, "from_id": from, "text": text})),
    )
}

async fn events(e: &crate::common::TestEnv, key: &str, secret: &str, id: &str) -> Vec<Value> {
    let uri = format!("/api/channel/webchat/{key}/conversations/{id}/events?after=0");
    let (s, page) = crate::common::send(&e.app, request("GET", &uri, Some(secret), None)).await;
    assert_eq!(s, StatusCode::OK, "{page}");
    page["events"].as_array().cloned().unwrap_or_default()
}

async fn state(e: &crate::common::TestEnv, key: &str, secret: &str, id: &str) -> Value {
    let uri = format!("/api/channel/webchat/{key}/conversations/{id}/state");
    let (s, body) = crate::common::send(&e.app, request("GET", &uri, Some(secret), None)).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    body
}

/// Each settle phase — waiting for the agent event, then for the lock release — is bounded at 30 s,
/// sized for the gate's full-suite load.
const SETTLE_POLLS: usize = 1200;

/// The webchat POST answers 202 before its turn task starts. Let the first turn finish before a handover
/// takes the chat: a turn still in flight can append its reply after the handover opens, and a drain that
/// loses the lock re-acquires it briefly, so an assertion made right after a handover races the turn
/// (gate run 46459885361, attempt 1 read `locked=true` after `/auto`). Two consecutive unlocked polls are
/// belt-and-braces against that re-acquire; waiting for the agent event is the real barrier.
async fn settle_first_turn(e: &crate::common::TestEnv, key: &str, secret: &str, id: &str) {
    for _ in 0..SETTLE_POLLS {
        if events(e, key, secret, id)
            .await
            .iter()
            .any(|ev| ev["role"] == "agent")
        {
            let mut unlocked = 0;
            for _ in 0..SETTLE_POLLS {
                if state(e, key, secret, id).await["locked"] == json!(false) {
                    unlocked += 1;
                    if unlocked == 2 {
                        return;
                    }
                } else {
                    unlocked = 0;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            panic!("the first turn wrote an agent event but never released its lock");
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the first turn never wrote an agent event");
}

#[tokio::test]
async fn an_operator_message_reaches_the_visitor_and_auto_releases_the_chat() {
    let (e, _seen) = env_with_bot("handover_reply").await;
    let (key, secret) = register(&e).await;
    let id = conversation(&e, &key, &secret).await;
    settle_first_turn(&e, &key, &secret, &id).await;
    open_handover(&e, &id).await;

    // only an allowed operator gets through
    let (s, _) = crate::common::send(&e.app, reply(&key, &secret, 7, "not an operator")).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = crate::common::send(&e.app, reply(&key, "wrong", OPERATOR, "hi")).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    let (s, body) =
        crate::common::send(&e.app, reply(&key, &secret, OPERATOR, "Hello, George here")).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(body["released"], json!(false));
    let human = events(&e, &key, &secret, &id)
        .await
        .into_iter()
        .find(|ev| ev["role"] == "human" && ev["text"] == "Hello, George here")
        .expect("the operator's message is replayed to the visitor");
    assert!(human["seq"].as_u64().is_some(), "{human}");

    // /auto hands the conversation back to the assistant: the human lock is gone
    let (s, body) = crate::common::send(&e.app, reply(&key, &secret, OPERATOR, "/auto")).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(body["released"], json!(true));
    let st = state(&e, &key, &secret, &id).await;
    assert_eq!(st["locked"], json!(false));
}

#[tokio::test]
async fn close_deletes_the_topic_mapping_while_auto_keeps_it() {
    let (e, _seen) = env_with_bot("handover_close").await;
    let (key, secret) = register(&e).await;
    let id = conversation(&e, &key, &secret).await;
    settle_first_turn(&e, &key, &secret, &id).await;
    open_handover(&e, &id).await;

    // `/auto` hands the chat back and leaves the topic (and its mapping) for the record.
    let (s, body) = crate::common::send(&e.app, reply(&key, &secret, OPERATOR, "/auto")).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let (s, _) = crate::common::send(&e.app, reply(&key, &secret, OPERATOR, "still here")).await;
    assert_eq!(s, StatusCode::OK, "an /auto topic keeps its mapping");

    // `/close` finishes the conversation and deletes the topic: its mapping is gone, so a later
    // update for that thread resolves to nothing instead of a conversation that ended.
    let (s, body) = crate::common::send(&e.app, reply(&key, &secret, OPERATOR, "/close")).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let (s, _) = crate::common::send(&e.app, reply(&key, &secret, OPERATOR, "late reply")).await;
    assert_eq!(
        s,
        StatusCode::NOT_FOUND,
        "the closed topic's mapping is gone"
    );
}

/// The topic mapping is global across tenants and jobs, but it carries the deployment key prefix. Two
/// environments sharing one Redis (as this suite does) must not overwrite each other's mapping; gate run
/// 46168702000 lost one operator's message exactly that way.
#[tokio::test]
async fn two_environments_at_the_same_topic_keep_separate_mappings() {
    let (a, _) = env_with_bot("handover_isolation_a").await;
    let (b, _) = env_with_bot("handover_isolation_b").await;
    let (ka, sa) = register(&a).await;
    let ia = conversation(&a, &ka, &sa).await;
    settle_first_turn(&a, &ka, &sa, &ia).await;
    open_handover(&a, &ia).await;
    let (kb, sb) = register(&b).await;
    let ib = conversation(&b, &kb, &sb).await;
    settle_first_turn(&b, &kb, &sb, &ib).await;
    open_handover(&b, &ib).await;

    // B's handover opened last. A reply delivered on A's channel must still land in A's conversation.
    let (s, body) = crate::common::send(&a.app, reply(&ka, &sa, OPERATOR, "Hello from A")).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let a_events = events(&a, &ka, &sa, &ia).await;
    assert!(
        a_events
            .iter()
            .any(|ev| ev["role"] == "human" && ev["text"] == "Hello from A"),
        "A's operator message is replayed in A's conversation: {a_events:?}"
    );
    let b_events = events(&b, &kb, &sb, &ib).await;
    assert!(
        !b_events.iter().any(|ev| ev["text"] == "Hello from A"),
        "A's operator message never appears in B's conversation: {b_events:?}"
    );
}

#[tokio::test]
async fn a_visitor_message_while_handed_over_goes_into_the_topic() {
    let (e, seen) = env_with_bot("handover_forward").await;
    let (key, secret) = register(&e).await;
    let id = conversation(&e, &key, &secret).await;
    settle_first_turn(&e, &key, &secret, &id).await;
    open_handover(&e, &id).await;
    let before = seen.lock().unwrap().len();

    let uri = format!("/api/channel/webchat/{key}/messages");
    let (s, body) = crate::common::send(
        &e.app,
        request(
            "POST",
            &uri,
            Some(&secret),
            Some(json!({"session_key": "s1", "text": "Are you there?"})),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["conversation_id"], json!(id));

    let calls = seen.lock().unwrap().clone();
    assert!(
        calls[before..]
            .iter()
            .any(|c| c["text"] == "Are you there?" && c["message_thread_id"] == json!(THREAD)),
        "the visitor's message must reach the operator's topic: {calls:?}"
    );
    let logged = events(&e, &key, &secret, &id)
        .await
        .into_iter()
        .any(|ev| ev["role"] == "customer" && ev["text"] == "Are you there?");
    assert!(
        logged,
        "the visitor's message stays in the conversation log"
    );
}

/// A conversation opened with the visitor facts the web front end supplies (`visitor_header`,
/// `visitor_title`, `visitor_presence`, `intel`, `ip`), merged into the message body.
async fn conversation_with_facts(
    e: &crate::common::TestEnv,
    key: &str,
    secret: &str,
    text: &str,
    facts: Value,
) -> String {
    let uri = format!("/api/channel/webchat/{key}/messages");
    let mut body = json!({"session_key": "s1", "text": text});
    if let (Some(dst), Some(src)) = (body.as_object_mut(), facts.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    let (s, body) =
        crate::common::send(&e.app, request("POST", &uri, Some(secret), Some(body))).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{body}");
    body["conversation_id"].as_str().expect("id").to_string()
}

fn sent_note(seen: &Arc<Mutex<Vec<Value>>>) -> String {
    let calls = seen.lock().unwrap().clone();
    calls
        .iter()
        .filter(|c| c.get("message_thread_id") == Some(&json!(THREAD)))
        .filter_map(|c| c["text"].as_str())
        .next_back()
        .expect("the opening note is a sendMessage to the topic")
        .to_string()
}

#[tokio::test]
async fn a_handover_note_carries_the_visitor_facts_reason_and_transcript() {
    let (e, seen) = env_with_bot("handover_rich_note").await;
    let (key, secret) = register(&e).await;
    let title = "💬 Visitor 18:22 #v4e9642f6";
    let header = "🆕 New chat — Visitor 18:22\n🔑 #v4e9642f6 · first session from this network";
    let id = conversation_with_facts(
        &e,
        &key,
        &secret,
        "I want to talk to George https://nonagentic.ai/book/download?token=abc123",
        json!({
            "ip": "203.0.113.7",
            "user_agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Edg/158.0",
            "intel": "🌍 203.0.113.7 — The Netherlands (cf: NL)\n🏢 KPN B.V. · AS1136",
            "visitor_title": title,
            "visitor_header": header,
            "visitor_presence": "🟢 On the page right now — reply and they will see it live.",
        }),
    )
    .await;
    settle_first_turn(&e, &key, &secret, &id).await;
    open_handover(&e, &id).await;

    let topic = seen
        .lock()
        .unwrap()
        .iter()
        .find(|c| c.get("name").is_some())
        .cloned()
        .expect("createForumTopic");
    assert_eq!(
        topic["name"],
        json!(title),
        "the topic is titled from the visitor label"
    );

    let note = sent_note(&seen);
    assert!(note.starts_with(header), "{note}");
    assert!(
        note.contains("\nReason: I want to talk to George"),
        "{note}"
    );
    assert!(note.contains("🟢 On the page right now"), "{note}");
    assert!(note.contains("🏢 KPN B.V."), "{note}");
    assert!(note.contains("💬 I want to talk to George"), "{note}");
    assert!(note.contains("Reply here to take over"), "{note}");
    assert!(
        !note.contains("token=abc123"),
        "the one-time link must be redacted: {note}"
    );
    assert!(note.contains("[download link shown in the chat]"), "{note}");
}

#[tokio::test]
async fn without_facts_the_handover_note_keeps_the_legacy_opening() {
    let (e, seen) = env_with_bot("handover_legacy_note").await;
    let (key, secret) = register(&e).await;
    let id = conversation(&e, &key, &secret).await;
    settle_first_turn(&e, &key, &secret, &id).await;
    open_handover(&e, &id).await;

    let topic = seen
        .lock()
        .unwrap()
        .iter()
        .find(|c| c.get("name").is_some())
        .cloned()
        .expect("createForumTopic");
    assert!(
        topic["name"]
            .as_str()
            .unwrap_or_default()
            .starts_with("chat "),
        "{topic}"
    );
    let note = sent_note(&seen);
    assert!(
        note.starts_with(&format!(
            "Website chat {id}\nReason: I want to talk to George"
        )),
        "{note}"
    );
    assert!(note.contains("Reply here to take over"), "{note}");
}

/// The webchat events route carries the agent's A2UI messages unchanged — the transport half of
/// the Poppy surface (chat-bridge reads this field and relays it as the negotiated extension).
#[tokio::test]
async fn the_events_route_carries_the_agents_a2ui_messages() {
    let e = crate::common::env_rules("webchat_ui_events").await;
    let (key, secret) = register(&e).await;
    let id = conversation(&e, &key, &secret).await;
    settle_first_turn(&e, &key, &secret, &id).await;

    let bus = e.state.bus.scoped(&carebus::Scope {
        tenant: crate::common::BOOT_TENANT.parse().unwrap(),
        job: crate::common::BOOT_JOB.into(),
    });
    let ui = vec![json!({
        "version": "1.0",
        "createSurface": {
            "surfaceId": "common-practice",
            "catalogId": "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json",
            "components": [
                {"id": "root", "component": "Card", "child": "col"},
                {"id": "col", "component": "Text", "text": "Choose an edition"},
            ],
        },
    })];
    carebus::chat::append_and_publish(
        &bus,
        &carebus::chat::ChatEvent::new(&id, "agent", "Which edition?", None)
            .with_ui(Some(ui.clone())),
    )
    .await
    .unwrap();

    let got = events(&e, &key, &secret, &id).await;
    let event = got
        .iter()
        .find(|ev| ev["text"] == "Which edition?")
        .expect("the event we appended");
    assert_eq!(event["ui"], json!(ui));
}

/// An action is a visitor message in human-handover mode too: it must reach the operator's topic
/// and the replayable log with the middleware's synthesized text, and no turn may run.
#[tokio::test]
async fn an_a2ui_action_while_handed_over_reaches_the_topic_and_the_log() {
    let (e, seen) = env_with_bot("handover_action").await;
    let (key, secret) = register(&e).await;
    let id = conversation(&e, &key, &secret).await;
    settle_first_turn(&e, &key, &secret, &id).await;
    open_handover(&e, &id).await;
    let before = seen.lock().unwrap().len();

    let uri = format!("/api/channel/webchat/{key}/messages");
    let (s, body) = crate::common::send(
        &e.app,
        request(
            "POST",
            &uri,
            Some(&secret),
            Some(json!({
                "session_key": "s1",
                "action": {
                    "surfaceId": "common-practice",
                    "name": "select_edition",
                    "context": {"edition": "de"},
                },
            })),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["conversation_id"], json!(id));

    let prefix = "A2UI user action:\n";
    let calls = seen.lock().unwrap().clone();
    assert!(
        calls[before..].iter().any(|c| {
            c["message_thread_id"] == json!(THREAD)
                && c["text"]
                    .as_str()
                    .is_some_and(|t| t.starts_with(prefix) && t.contains("\"select_edition\""))
        }),
        "the action turn must reach the operator's topic: {calls:?}"
    );

    let listed = events(&e, &key, &secret, &id).await;
    assert!(
        listed.iter().any(|ev| {
            ev["role"] == "customer" && ev["text"].as_str().is_some_and(|t| t.starts_with(prefix))
        }),
        "the action turn is replayed as the customer message: {listed:?}"
    );
}
