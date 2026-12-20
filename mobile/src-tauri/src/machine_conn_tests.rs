use serde_json::json;

use super::*;

#[test]
fn space_and_tab_events_make_the_space_list_stale_terminal_events_the_terminal_list() {
    for event in [
        "space.created",
        "space.renamed",
        "space.closed",
        "space.changed",
        "tab.created",
        "tab.changed",
        "tab.closed",
    ] {
        assert_eq!(stale_list(event), Some("space.list"), "{event}");
    }
    for event in [
        "terminal.created",
        "terminal.renamed",
        "terminal.closed",
        "terminal.exited",
    ] {
        assert_eq!(stale_list(event), Some("terminal.list"), "{event}");
    }
    // The views apply the status themselves: it carries the whole agent.
    assert_eq!(stale_list("agent.status_changed"), None);
}

#[test]
fn a_list_made_stale_in_flight_is_made_due_once_after_its_answer() {
    let mut lists = Lists::default();
    lists.sent("2".into(), "space.list");
    // Three events while it is in flight: none makes it due now.
    lists.invalidate("space.list");
    lists.invalidate("space.list");
    lists.invalidate("space.list");
    // Another list is not in flight: due at once, and only once.
    lists.invalidate("terminal.list");
    lists.invalidate("terminal.list");
    assert_eq!(lists.take_due(), ["terminal.list"]);
    assert_eq!(lists.answered("2"), Some("space.list"));
    assert_eq!(lists.take_due(), ["space.list"]);
    lists.sent("5".into(), "space.list");
    assert_eq!(lists.answered("5"), Some("space.list"));
    assert!(lists.take_due().is_empty());
    // A ping's answer is no list.
    assert_eq!(lists.answered("3"), None);
}

#[test]
fn data_serializes_for_the_views() {
    let answer = Data::Answer {
        method: "terminal.list".into(),
        result: json!({ "terminals": [] }),
    };
    assert_eq!(
        serde_json::to_value(&answer).unwrap(),
        json!({ "kind": "answer", "method": "terminal.list", "result": { "terminals": [] } })
    );
    let event = Data::Event {
        event: "agent.status_changed".into(),
        data: json!({ "terminal_id": "t1", "status": "blocked" }),
    };
    assert_eq!(
        serde_json::to_value(&event).unwrap(),
        json!({
            "kind": "event",
            "event": "agent.status_changed",
            "data": { "terminal_id": "t1", "status": "blocked" }
        })
    );
}

#[test]
fn a_call_gets_the_result_or_the_machines_error_verbatim() {
    let answered = json!({ "id": "4", "result": { "sent": true } });
    assert_eq!(call_reply(&answered), Ok(json!({ "sent": true })));
    let refused = json!({
        "id": "5",
        "error": {
            "code": "not_allowed",
            "message": "this device may not answer permission requests (allow_approvals is off)"
        }
    });
    assert_eq!(
        call_reply(&refused),
        Err(CallError::new(
            "not_allowed",
            "this device may not answer permission requests (allow_approvals is off)"
        ))
    );
}

#[test]
fn only_a_stale_answer_makes_the_terminal_list_be_asked_again() {
    let stale = Ok(json!({ "answered": false, "refused": "stale" }));
    assert!(closes_question("agent.answer", &stale));
    assert!(!closes_question(
        "agent.answer",
        &Ok(json!({ "answered": false, "refused": "draft" }))
    ));
    assert!(!closes_question(
        "agent.answer",
        &Ok(json!({ "answered": true }))
    ));
    assert!(!closes_question("agent.prompt", &stale));
    assert!(!closes_question(
        "agent.answer",
        &Err(CallError::new("not_found", "no terminal t9"))
    ));
}

#[test]
fn a_call_error_serializes_for_the_views() {
    assert_eq!(
        serde_json::to_value(CallError::new("timeout", "no answer")).unwrap(),
        json!({ "code": "timeout", "message": "no answer" })
    );
}

#[test]
fn a_blocked_status_asks_the_terminal_list_for_its_question() {
    let blocked = json!({ "terminal_id": "t1", "status": "blocked" });
    assert!(needs_question("agent.status_changed", &blocked));
    assert!(!needs_question(
        "agent.status_changed",
        &json!({ "terminal_id": "t1", "status": "working" })
    ));
    assert!(!needs_question("terminal.renamed", &blocked));
}

#[test]
fn the_late_answer_of_a_call_whose_caller_gave_up_asks_the_terminal_list_again() {
    let (reply, answer) = tokio::sync::oneshot::channel();
    let call = Call {
        method: "agent.prompt",
        params: Value::Null,
        reply,
    };
    let sent = Ok(json!({ "sent": true }));
    assert!(!asks_terminals_again(&call, &sent));
    drop(answer);
    assert!(asks_terminals_again(&call, &sent));
}

#[test]
fn a_list_answered_after_a_status_event_keeps_the_newer_status() {
    let mut lists = Lists::default();
    lists.sent("1".into(), "terminal.list");
    lists.status_event(&json!({ "terminal_id": "t1", "status": "done", "agent": "claude" }));
    lists.status_event(&json!({ "terminal_id": "t2", "status": "gone" }));
    let mut result = json!({ "terminals": [
        { "id": "t1", "agent": { "status": "blocked", "agent": "claude", "question": {} } },
        { "id": "t2", "agent": { "status": "working" } },
        { "id": "t3", "agent": { "status": "idle" } },
    ] });
    lists.overtake(&mut result);
    assert_eq!(
        result["terminals"][0]["agent"],
        json!({ "status": "done", "agent": "claude" })
    );
    assert_eq!(result["terminals"][1]["agent"], Value::Null);
    assert_eq!(result["terminals"][2]["agent"]["status"], "idle");
}

#[test]
fn a_status_event_before_the_request_does_not_change_its_answer() {
    let mut lists = Lists::default();
    lists.status_event(&json!({ "terminal_id": "t1", "status": "blocked" }));
    lists.sent("1".into(), "terminal.list");
    let before = json!({ "terminals": [{ "id": "t1", "agent": { "status": "done" } }] });
    let mut result = before.clone();
    lists.overtake(&mut result);
    assert_eq!(result, before);
}
