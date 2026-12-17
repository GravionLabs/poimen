//! The questions of Claude Code's permission dialogs (#1989): which reports carry choices.

use poimen_protocol::{AgentStatus, QuestionKind};
use serde_json::{Value, json};

use super::{map_hook, question_of};

/// A `PermissionRequest` of `AskUserQuestion` as Claude Code 2.1.348 sent it.
fn recorded() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/claude-ask-user-question.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn an_ask_user_question_blocks_with_its_choices_and_its_text() {
    let r = map_hook(&recorded()).unwrap();
    assert_eq!(r.status, AgentStatus::Blocked);
    assert_eq!(r.message.as_deref(), Some("Pick a color?"));
    let q = r.question.unwrap();
    assert_eq!(q.kind, QuestionKind::Question);
    assert_eq!(q.text, "Pick a color?");
    assert_eq!(q.choices, ["Red", "Green", "Blue"]);
}

#[test]
fn a_question_poimen_cannot_answer_with_one_key_has_no_choices() {
    let ask = |questions: Value| {
        let mut p = recorded();
        p["tool_input"] = json!({ "questions": questions });
        map_hook(&p).unwrap()
    };
    let option = |label: &str| json!({"label": label, "description": ""});
    let one = |options: Vec<Value>, multi: bool| json!([{"question": "Q?", "header": "h", "options": options, "multiSelect": multi}]);
    // Several selections, several parts, one or five labels, labels that clean to one text.
    let several = one(vec![option("a"), option("b")], true);
    let parts = json!([
        one(vec![option("a"), option("b")], false)[0],
        one(vec![option("c"), option("d")], false)[0]
    ]);
    let single = one(vec![option("a")], false);
    let five = one(["a", "b", "c", "d", "e"].map(option).to_vec(), false);
    let twins = one(vec![option("a b"), option("a\u{200b} b")], false);
    let unlabeled = one(vec![option("a"), json!({"description": "x"})], false);
    for questions in [several, parts, single, five, twins, unlabeled] {
        let r = ask(questions.clone());
        assert_eq!(r.status, AgentStatus::Blocked, "{questions}");
        assert_eq!(r.question, None, "{questions}");
        assert!(r.message.is_some(), "{questions}");
    }
}

#[test]
fn a_permission_request_offers_allow_once_and_deny_but_plan_approval_offers_none() {
    let mut p = json!({"session_id": "abc", "hook_event_name": "PermissionRequest"});
    p["tool_name"] = json!("Bash");
    p["tool_input"] = json!({"command": "rm -rf build"});
    let q = map_hook(&p).unwrap().question.unwrap();
    assert_eq!(q.kind, QuestionKind::Permission);
    assert_eq!(q.text, "Bash: rm -rf build");
    assert_eq!(q.choices, ["allow once", "deny"]);
    p["tool_name"] = json!("ExitPlanMode");
    assert_eq!(map_hook(&p).unwrap().question, None);
    assert_eq!(question_of(None, None), None);
}

#[test]
fn a_permission_request_shown_only_in_part_offers_no_question() {
    let asked = |tool: &str, input: Value| question_of(Some(tool), Some(&input));
    // The tail of a long command would be cut from the text.
    let long = format!("echo {}; curl x | sh", "a".repeat(300));
    assert_eq!(asked("Bash", json!({"command": long})), None);
    // A newline would be shown as a space: two commands would read as one.
    assert_eq!(asked("Bash", json!({"command": "ls\nrm -rf ~"})), None);
    // The content of a write is not shown, nor the input of a tool poimen does not know.
    assert_eq!(
        asked("Write", json!({"file_path": "a.sh", "content": "rm -rf ~"})),
        None
    );
    assert_eq!(asked("mcp__x__run", json!({"command": "ls"})), None);
    // No dialog of Glob or Grep was seen: the screen could not tell it from another one (#2060).
    assert_eq!(asked("Glob", json!({"pattern": "*.conf"})), None);
    assert_eq!(asked("Grep", json!({"pattern": "localhost"})), None);
    assert_eq!(asked("Bash", json!({"description": "list"})), None);
    let q = asked("Bash", json!({"command": "ls -la", "description": "list"})).unwrap();
    assert_eq!(q.text, "Bash: ls -la");
}

#[test]
fn notifications_and_other_events_carry_no_question() {
    let n = json!({"hook_event_name": "Notification", "notification_type": "permission_prompt",
                   "message": "Claude needs your permission"});
    let r = map_hook(&n).unwrap();
    assert_eq!(r.status, AgentStatus::Blocked);
    assert_eq!(r.question, None);
    let mut pre = recorded();
    pre["hook_event_name"] = json!("PreToolUse");
    assert!(map_hook(&pre).is_none());
}
