//! Deterministic A2UI 1.0 surfaces the agent emits beside its text.
//!
//! The agent decides *whether* (request type) and *what* (slots); this module decides the exact
//! wire. Messages use the Basic Catalog and carry no markup in text values. A composer or
//! validation error drops the surface with a warning — a UI bug must never fail a reply.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::domain::Resolution;
use crate::interaction::Draft;
use crate::spaces::SpaceCatalog;

pub const BASIC_CATALOG: &str = "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json";

/// One surface per conversation flow. Stable across the phases: `updateComponents` targets it.
const SURFACE_ID: &str = "common-practice";

/// The picker's language order; the native labels come from [`crate::language::LANGUAGES`].
const EDITION_ORDER: [&str; 8] = ["en", "nl", "de", "fr", "es", "pl", "ar", "he"];

fn native_name(code: &str) -> &str {
    crate::language::native_name(code).unwrap_or(code)
}

fn direction(language: &str) -> &'static str {
    match language {
        "ar" | "he" => "rtl",
        _ => "ltr",
    }
}

/// The surface for the question the agent is about to ask, or `None` when this turn gets none.
///
/// The card follows the field the agent actually asked for (`draft.awaiting`), never a fixed
/// order: the live `website:ebook` space requires `["email", "language"]`, so its first question
/// is the email and its card must be the form, not the picker.
pub fn for_ask(draft: &Draft, spaces: &SpaceCatalog, language: &str) -> Option<Vec<Value>> {
    if draft.request_type.as_str() != "ebook" {
        return None;
    }
    // Only request types this job still knows; a removed space gets no UI.
    spaces.space_of(&draft.request_type)?;
    let messages = match draft.awaiting.as_deref() {
        Some("language") => picker(language),
        Some("email") => email_form(draft.slots.get("language").unwrap_or(""), language),
        _ => return None,
    };
    finish(messages)
}

/// The result card for a completed ebook request, or `None`.
pub fn for_resolution(res: &Resolution, language: &str) -> Option<Vec<Value>> {
    let _ = language; // the createSurface's locale persists; updateComponents carries no metadata
    if res.request_type.as_str() != "ebook" {
        return None;
    }
    let ebook = res.facts.get("ebook")?.as_object()?;
    let text = |key: &str| ebook.get(key).and_then(Value::as_str).unwrap_or("");
    let status = text("status");
    let edition = text("edition");
    let email = text("email");
    let link = text("link");

    let done = match status {
        "sent" => format!("On its way to {email}."),
        "waitlist" => format!("You're on the waitlist for {edition}."),
        _ => "That didn't go through.".to_string(),
    };
    let mut children = vec![Value::from("done")];
    let mut components = vec![
        json!({"id": "root", "component": "Card", "child": "col"}),
        json!({"id": "done", "component": "Text", "text": done, "variant": "body"}),
    ];
    if !edition.is_empty() {
        children.push(Value::from("edition"));
        components.push(
            json!({"id": "edition", "component": "Text", "text": edition, "variant": "caption"}),
        );
    }
    // Only an https link becomes an action; anything else stays plain text on the reply.
    if link.starts_with("https://") {
        children.push(Value::from("open"));
        components.push(json!({
            "id": "open",
            "component": "Button",
            "variant": "primary",
            "child": "open-label",
            "action": {"event": {"name": "open_url", "context": {"url": link}}},
        }));
        components
            .push(json!({"id": "open-label", "component": "Text", "text": "Open your download"}));
    }
    // The flat list may reference ids defined after it; the column itself is appended last.
    components.push(json!({"id": "col", "component": "Column", "children": children}));

    finish(vec![json!({
        "version": "1.0",
        "updateComponents": {"surfaceId": SURFACE_ID, "components": components},
    })])
}

fn picker(language: &str) -> Vec<Value> {
    let mut components = vec![
        json!({"id": "root", "component": "Card", "child": "col"}),
        json!({"id": "title", "component": "Text", "text": "Common Practice", "variant": "body"}),
        json!({"id": "blurb", "component": "Text", "text": "Choose the edition you'd like — free EPUB.", "variant": "caption"}),
    ];
    let mut edition_ids = Vec::with_capacity(EDITION_ORDER.len());
    for code in EDITION_ORDER {
        let name = native_name(code);
        let id = format!("ed-{code}");
        let label = format!("ed-{code}-label");
        edition_ids.push(Value::from(id.clone()));
        components.push(json!({
            "id": id,
            "component": "Button",
            "variant": "borderless",
            "child": label.clone(),
            "action": {"event": {"name": "select_edition", "context": {"language": code}}},
        }));
        components
            .push(json!({"id": label, "component": "Text", "text": format!("{name} ({code})")}));
    }
    components.insert(
        2,
        json!({"id": "col", "component": "Column", "children": ["title", "blurb", "editions"]}),
    );
    components.push(json!({"id": "editions", "component": "List", "direction": "vertical", "children": edition_ids}));
    vec![json!({
        "version": "1.0",
        "createSurface": {
            "surfaceId": SURFACE_ID,
            "catalogId": BASIC_CATALOG,
            "metadata": {"extensions": {"nonagentic.ai/ui": {"locale": language, "direction": direction(language)}}},
            "components": components,
        },
    })]
}

/// `code` is the edition already chosen, or empty when the email is the first question.
/// A full `createSurface`: the live space asks email first, so this may be the first
/// surface of the conversation and `updateComponents` alone would have nothing to update.
fn email_form(code: &str, language: &str) -> Vec<Value> {
    let action = if code.is_empty() {
        json!({"event": {"name": "send_ebook", "context": {
            "email": {"@path": "/email"},
        }}})
    } else {
        json!({"event": {"name": "send_ebook", "context": {
            "language": code,
            "email": {"@path": "/email"},
        }}})
    };
    let mut children = Vec::new();
    let mut components = vec![
        json!({"id": "root", "component": "Card", "child": "col"}),
        json!({"id": "prompt", "component": "Text", "text": "Where should we email it?"}),
        json!({
            "id": "email",
            "component": "TextField",
            "label": "Email",
            "value": {"@path": "/email"},
            "placeholder": "you@example.com",
        }),
        json!({
            "id": "send",
            "component": "Button",
            "variant": "primary",
            "child": "send-label",
            "action": action,
        }),
        json!({"id": "send-label", "component": "Text", "text": "Send my copy"}),
    ];
    if !code.is_empty() {
        children.push(Value::from("chosen"));
        components.push(json!({
            "id": "chosen",
            "component": "Text",
            "text": format!("{} edition", native_name(code)),
            "variant": "body",
        }));
    }
    children.extend([
        Value::from("prompt"),
        Value::from("email"),
        Value::from("send"),
    ]);
    components.push(json!({"id": "col", "component": "Column", "children": children}));
    vec![
        json!({
            "version": "1.0",
            "createSurface": {
                "surfaceId": SURFACE_ID,
                "catalogId": BASIC_CATALOG,
                "metadata": {"extensions": {"nonagentic.ai/ui": {"locale": language, "direction": direction(language)}}},
                "components": components,
            },
        }),
        json!({
            "version": "1.0",
            "updateDataModel": {"surfaceId": SURFACE_ID, "path": "/", "value": {"email": ""}},
        }),
    ]
}

fn finish(messages: Vec<Value>) -> Option<Vec<Value>> {
    match validate(&messages) {
        Ok(()) => Some(messages),
        Err(e) => {
            tracing::warn!(error = %e, "dropping an invalid A2UI surface");
            None
        }
    }
}

/// Structural check: one v1.0 envelope per message, a `root`, every referenced id defined, and
/// every Button carrying a named event. Deliberately not a Basic Catalog schema validator.
fn validate(messages: &[Value]) -> Result<(), String> {
    for (i, message) in messages.iter().enumerate() {
        let msg = message
            .as_object()
            .ok_or_else(|| format!("message {i} is not an object"))?;
        if msg.get("version").and_then(Value::as_str) != Some("1.0") {
            return Err(format!("message {i} is not A2UI 1.0"));
        }
        let kinds = ["createSurface", "updateComponents", "updateDataModel"]
            .into_iter()
            .filter(|k| msg.contains_key(*k))
            .count();
        if kinds != 1 {
            return Err(format!("message {i} must carry exactly one message type"));
        }
        if let Some(data) = msg.get("updateDataModel") {
            let data = data
                .as_object()
                .ok_or_else(|| format!("message {i} updateDataModel is not an object"))?;
            if data.get("surfaceId").and_then(Value::as_str).is_none() {
                return Err(format!("message {i} updateDataModel has no surfaceId"));
            }
            if !data.contains_key("value") {
                return Err(format!("message {i} updateDataModel has no value"));
            }
            continue;
        }
        let body = msg
            .get("createSurface")
            .or_else(|| msg.get("updateComponents"))
            .and_then(Value::as_object)
            .ok_or_else(|| format!("message {i} has no message body"))?;
        if body.get("surfaceId").and_then(Value::as_str).is_none() {
            return Err(format!("message {i} has no surfaceId"));
        }
        let components = body
            .get("components")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("message {i} has no components"))?;
        let mut ids = HashSet::with_capacity(components.len());
        for component in components {
            let id = component
                .as_object()
                .and_then(|c| c.get("id"))
                .and_then(Value::as_str)
                .ok_or_else(|| format!("message {i} has a component without an id"))?;
            ids.insert(id.to_string());
        }
        if !ids.contains("root") {
            return Err(format!("message {i} has no root component"));
        }
        for component in components {
            let c = component.as_object().expect("checked above");
            if let Some(child) = c.get("child").and_then(Value::as_str)
                && !ids.contains(child)
            {
                return Err(format!("message {i} references missing child {child:?}"));
            }
            if let Some(children) = c.get("children").and_then(Value::as_array) {
                for child in children {
                    let child = child
                        .as_str()
                        .ok_or_else(|| format!("message {i} has a non-string child id"))?;
                    if !ids.contains(child) {
                        return Err(format!("message {i} references missing child {child:?}"));
                    }
                }
            }
            if c.get("component").and_then(Value::as_str) == Some("Button") {
                let named = c
                    .get("action")
                    .and_then(|a| a.get("event"))
                    .and_then(|e| e.get("name"))
                    .and_then(Value::as_str)
                    .is_some_and(|n| !n.is_empty());
                if !named {
                    return Err(format!("message {i} has a Button without an event name"));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Outcome, RequestType};
    use crate::spaces::ContextSpace;
    use serde_json::{Map, json};

    fn spaces() -> SpaceCatalog {
        SpaceCatalog::new(vec![ContextSpace {
            key: "website:ebook".into(),
            area: "faq".into(),
            request_type: "ebook".into(),
            required: vec!["email".into(), "language".into()],
            procedure: "website_ebook".into(),
        }])
    }

    fn draft(slots: &[(&str, &str)]) -> Draft {
        Draft {
            request_type: RequestType::new("ebook").unwrap(),
            slots: crate::domain::Slots::of(slots),
            utterance: "I'd like the ebook".into(),
            awaiting: None,
        }
    }

    /// The draft as `Interaction::handle` leaves it on an Ask turn.
    fn asking(slots: &[(&str, &str)], field: &str) -> Draft {
        let mut d = draft(slots);
        d.awaiting = Some(field.into());
        d
    }

    fn resolution(status: &str, link: &str) -> Resolution {
        let facts = json!({"ebook": {
            "status": status,
            "edition": "Nederlands",
            "email": "reader@example.com",
            "link": link,
        }});
        Resolution {
            case_id: "CASE-A2UI".into(),
            request_type: RequestType::new("ebook").unwrap(),
            outcome: Outcome::Completed,
            reason: None,
            facts: facts.as_object().unwrap().clone(),
        }
    }

    fn components(message: &Value) -> Vec<Map<String, Value>> {
        let body = message
            .get("createSurface")
            .or_else(|| message.get("updateComponents"))
            .unwrap();
        body.get("components")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .map(|c| c.as_object().unwrap().clone())
            .collect()
    }

    #[test]
    fn the_picker_lists_every_edition_with_an_action() {
        let messages = for_ask(&asking(&[], "language"), &spaces(), "en").expect("picker");
        assert_eq!(messages.len(), 1);
        assert!(validate(&messages).is_ok());
        let comps = components(&messages[0]);
        let buttons: Vec<&Map<String, Value>> = comps
            .iter()
            .filter(|c| c.get("component").and_then(Value::as_str) == Some("Button"))
            .collect();
        assert_eq!(buttons.len(), EDITION_ORDER.len());
        assert_eq!(
            EDITION_ORDER,
            ["en", "nl", "de", "fr", "es", "pl", "ar", "he"]
        );
        for (button, code) in buttons.iter().zip(EDITION_ORDER) {
            assert_eq!(
                button["action"]["event"]["name"], "select_edition",
                "button for {code}"
            );
            assert_eq!(button["action"]["event"]["context"]["language"], code);
            assert_eq!(button["variant"], "borderless");
            let label_id = format!("ed-{code}-label");
            let label = comps
                .iter()
                .find(|c| c.get("id").and_then(Value::as_str) == Some(label_id.as_str()))
                .expect("edition label");
            let native = crate::language::native_name(code).expect("canonical language");
            assert_eq!(label["text"], format!("{native} ({code})"));
        }
        let create = messages[0]["createSurface"].as_object().unwrap();
        assert_eq!(create["catalogId"], BASIC_CATALOG);
        assert_eq!(
            create["metadata"]["extensions"]["nonagentic.ai/ui"]["locale"],
            "en"
        );
        assert_eq!(
            create["metadata"]["extensions"]["nonagentic.ai/ui"]["direction"],
            "ltr"
        );
    }

    #[test]
    fn the_email_form_updates_the_same_surface_and_binds_the_field() {
        let messages =
            for_ask(&asking(&[("language", "nl")], "email"), &spaces(), "en").expect("form");
        assert_eq!(messages.len(), 2);
        assert!(validate(&messages).is_ok());
        let create = messages[0]["createSurface"].as_object().unwrap();
        assert_eq!(create["surfaceId"], SURFACE_ID);
        assert_eq!(
            create["metadata"]["extensions"]["nonagentic.ai/ui"]["direction"],
            "ltr"
        );
        let comps = components(&messages[0]);
        let field = comps
            .iter()
            .find(|c| c.get("component").and_then(Value::as_str) == Some("TextField"))
            .expect("email field");
        assert_eq!(field["value"], json!({"@path": "/email"}));
        let send = comps
            .iter()
            .find(|c| c.get("id").and_then(Value::as_str) == Some("send"))
            .expect("send button");
        assert_eq!(send["action"]["event"]["name"], "send_ebook");
        assert_eq!(send["action"]["event"]["context"]["language"], "nl");
        assert_eq!(
            send["action"]["event"]["context"]["email"],
            json!({"@path": "/email"})
        );
        let data = messages[1]["updateDataModel"].as_object().unwrap();
        assert_eq!(data["surfaceId"], SURFACE_ID);
        assert_eq!(data["path"], "/");
        assert_eq!(data["value"], json!({"email": ""}));
    }

    #[test]
    fn the_result_card_reports_the_outcome_and_links_only_https() {
        let sent = for_resolution(&resolution("sent", "https://books.example.com/get/1"), "en")
            .expect("sent card");
        assert!(validate(&sent).is_ok());
        let comps = components(&sent[0]);
        assert!(comps.iter().any(|c| {
            c.get("id").and_then(Value::as_str) == Some("done")
                && c.get("text").and_then(Value::as_str)
                    == Some("On its way to reader@example.com.")
        }));
        let open = comps
            .iter()
            .find(|c| c.get("id").and_then(Value::as_str) == Some("open"))
            .expect("open button");
        assert_eq!(open["action"]["event"]["name"], "open_url");
        assert_eq!(
            open["action"]["event"]["context"]["url"],
            "https://books.example.com/get/1"
        );

        let waitlist = for_resolution(&resolution("waitlist", ""), "en").expect("waitlist card");
        let comps = components(&waitlist[0]);
        assert!(comps.iter().any(|c| {
            c.get("id").and_then(Value::as_str) == Some("done")
                && c.get("text").and_then(Value::as_str)
                    == Some("You're on the waitlist for Nederlands.")
        }));
        assert!(
            !comps
                .iter()
                .any(|c| c.get("id").and_then(Value::as_str) == Some("open"))
        );
    }

    #[test]
    fn a_plain_http_link_is_never_an_action() {
        let card = for_resolution(&resolution("sent", "javascript:alert(1)"), "en").expect("card");
        let comps = components(&card[0]);
        assert!(
            !comps
                .iter()
                .any(|c| c.get("id").and_then(Value::as_str) == Some("open"))
        );
    }

    #[test]
    fn arabic_is_right_to_left() {
        let messages = for_ask(&asking(&[], "language"), &spaces(), "ar").expect("picker");
        assert_eq!(
            messages[0]["createSurface"]["metadata"]["extensions"]["nonagentic.ai/ui"]["direction"],
            "rtl"
        );
    }

    #[test]
    fn the_live_email_first_question_gets_the_email_form() {
        // The live space requires ["email", "language"], so this is the sequence the demo sees.
        let messages = for_ask(&asking(&[], "email"), &spaces(), "en").expect("form");
        let comps = components(&messages[0]);
        assert!(
            comps
                .iter()
                .any(|c| c.get("component").and_then(Value::as_str) == Some("TextField"))
        );
        assert!(
            !comps
                .iter()
                .any(|c| c.get("id").and_then(Value::as_str) == Some("chosen"))
        );
        let send = comps
            .iter()
            .find(|c| c.get("id").and_then(Value::as_str) == Some("send"))
            .expect("send button");
        assert_eq!(send["action"]["event"]["name"], "send_ebook");
        assert!(send["action"]["event"]["context"].get("language").is_none());
    }

    #[test]
    fn other_request_types_and_finished_drafts_get_no_surface() {
        let mut faq = draft(&[]);
        faq.request_type = RequestType::new("faq").unwrap();
        assert!(for_ask(&faq, &spaces(), "en").is_none());
        assert!(
            for_ask(
                &draft(&[("language", "nl"), ("email", "a@b.c")]),
                &spaces(),
                "en"
            )
            .is_none()
        );
        let mut other = resolution("sent", "https://example.com");
        other.request_type = RequestType::new("faq").unwrap();
        assert!(for_resolution(&other, "en").is_none());
    }

    #[test]
    fn validation_rejects_dangling_ids_and_unnamed_buttons() {
        let dangling = json!({
            "version": "1.0",
            "createSurface": {"surfaceId": "s", "components": [
                {"id": "root", "component": "Card", "child": "missing"}
            ]},
        });
        assert!(validate(&[dangling]).is_err());

        let unnamed = json!({
            "version": "1.0",
            "createSurface": {"surfaceId": "s", "components": [
                {"id": "root", "component": "Card", "child": "b"},
                {"id": "b", "component": "Button", "child": "l", "action": {"event": {}}},
                {"id": "l", "component": "Text", "text": "x"},
            ]},
        });
        assert!(validate(&[unnamed]).is_err());
    }
}
