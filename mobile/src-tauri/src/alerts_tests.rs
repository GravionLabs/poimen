//! Which lists and events of a machine make a notification, and what it says.

use serde_json::{Value, json};

use super::*;

fn spaces() -> Data {
    Data::Answer {
        method: "space.list".into(),
        result: json!({ "spaces": [{ "id": "s1", "name": "poimen" }] }),
    }
}

fn terminals(agents: &[(&str, Value)]) -> Data {
    let terminals: Vec<Value> = agents
        .iter()
        .map(|(id, agent)| {
            json!({ "id": id, "space_id": "s1", "name": format!("tab {id}"), "status": "running", "agent": agent })
        })
        .collect();
    Data::Answer {
        method: "terminal.list".into(),
        result: json!({ "terminals": terminals }),
    }
}

fn status(terminal: &str, status: &str) -> Data {
    Data::Event {
        event: "agent.status_changed".into(),
        data: json!({ "terminal_id": terminal, "status": status, "agent": "claude",
                      "message": "May I run the tests?" }),
    }
}

/// A watch that got the first lists of machine `m1`, with `t1` working.
fn listed() -> Watch {
    let mut watch = Watch::default();
    watch.observe("m1", "Studio", &spaces());
    let first = terminals(&[("t1", json!({ "status": "working", "agent": "claude" }))]);
    assert_eq!(watch.observe("m1", "Studio", &first), vec![]);
    watch
}

#[test]
fn an_agent_that_turns_blocked_is_announced_with_its_names_only() {
    let mut watch = listed();
    let alerts = watch.observe("m1", "Studio", &status("t1", "blocked"));
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].title, "claude waits");
    assert_eq!(alerts[0].body, "tab t1 · poimen · Studio");
    assert!(!alerts[0].body.contains("May I"), "no message of the agent");
}

#[test]
fn an_agent_that_turns_done_is_announced() {
    let mut watch = listed();
    let alerts = watch.observe("m1", "Studio", &status("t1", "done"));
    assert_eq!(alerts[0].title, "claude is done");
}

#[test]
fn other_statuses_are_not_announced() {
    let mut watch = listed();
    for s in ["idle", "working", "error", "gone"] {
        assert_eq!(
            watch.observe("m1", "Studio", &status("t1", s)),
            vec![],
            "{s}"
        );
    }
}

#[test]
fn a_status_is_announced_once_until_it_changes() {
    let mut watch = listed();
    assert_eq!(
        watch
            .observe("m1", "Studio", &status("t1", "blocked"))
            .len(),
        1
    );
    // The core asks the terminal list again on a blocked status; it repeats the status.
    let again = terminals(&[("t1", json!({ "status": "blocked", "agent": "claude" }))]);
    assert_eq!(watch.observe("m1", "Studio", &again), vec![]);
    assert_eq!(
        watch.observe("m1", "Studio", &status("t1", "blocked")),
        vec![]
    );
    watch.observe("m1", "Studio", &status("t1", "working"));
    assert_eq!(
        watch
            .observe("m1", "Studio", &status("t1", "blocked"))
            .len(),
        1
    );
}

#[test]
fn the_first_terminal_list_of_a_run_announces_nothing() {
    let mut watch = Watch::default();
    let first = terminals(&[
        ("t1", json!({ "status": "blocked", "agent": "claude" })),
        ("t2", json!({ "status": "done", "agent": "codex" })),
    ]);
    assert_eq!(watch.observe("m1", "Studio", &first), vec![]);
}

#[test]
fn a_list_after_a_reconnect_announces_what_changed_meanwhile() {
    let mut watch = listed();
    let after = terminals(&[
        ("t1", json!({ "status": "done", "agent": "claude" })),
        ("t2", json!({ "status": "blocked" })),
        ("t3", Value::Null),
    ]);
    let alerts = watch.observe("m1", "Studio", &after);
    let titles: Vec<&str> = alerts.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(titles, ["claude is done", "An agent waits"]);
}

#[test]
fn each_machine_has_its_own_first_list() {
    let mut watch = listed();
    let other = terminals(&[("t1", json!({ "status": "blocked", "agent": "claude" }))]);
    assert_eq!(watch.observe("m2", "Laptop", &other), vec![]);
}

#[test]
fn a_terminal_keeps_one_notification_id_and_terminals_differ() {
    let mut watch = listed();
    let blocked = watch.observe("m1", "Studio", &status("t1", "blocked"));
    let done = watch.observe("m1", "Studio", &status("t1", "done"));
    assert_eq!(blocked[0].id, done[0].id);
    assert!(blocked[0].id > 0);
    let other = watch.observe("m2", "Laptop", &status("t1", "blocked"));
    assert_ne!(other[0].id, blocked[0].id);
}

#[test]
fn an_event_of_an_unknown_terminal_names_the_machine() {
    let mut watch = Watch::default();
    let alerts = watch.observe("m1", "Studio", &status("t9", "blocked"));
    assert_eq!(alerts[0].body, "Studio");
}
