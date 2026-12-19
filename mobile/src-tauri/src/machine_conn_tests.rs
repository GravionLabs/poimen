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
