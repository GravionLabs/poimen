use super::*;
use crate::test_dir::TestDir;
use serde_json::json;

fn st(p: Value) -> Option<AgentStatus> {
    map_hook(&p).map(|r| r.status)
}

fn event(name: &str) -> Value {
    json!({"event": name, "session_id": "ses_1", "child": false})
}

#[test]
fn session_events_map_onto_working_blocked_and_done() {
    assert_eq!(
        st(json!({"event": "poimen.start"})),
        Some(AgentStatus::Idle)
    );
    let r = map_hook(&event("chat.message")).unwrap();
    assert_eq!(
        (r.status, r.session_id.as_deref()),
        (AgentStatus::Working, Some("ses_1"))
    );
    let status = |s: &str| json!({"event": "session.status", "session_id": "ses_1", "status": s});
    assert_eq!(st(status("busy")), Some(AgentStatus::Working));
    assert_eq!(st(status("retry")), Some(AgentStatus::Working));
    assert_eq!(st(status("idle")), Some(AgentStatus::Done));
    assert_eq!(st(status("other")), None);
    assert_eq!(st(event("session.idle")), Some(AgentStatus::Done));
    assert_eq!(st(event("session.compacted")), Some(AgentStatus::Working));
    assert_eq!(st(event("permission.replied")), Some(AgentStatus::Working));
    assert_eq!(st(event("question.rejected")), Some(AgentStatus::Working));
    assert_eq!(st(json!({"event": "poimen.exit"})), Some(AgentStatus::Gone));
}

#[test]
fn a_permission_blocks_with_its_tool_and_patterns() {
    let fixture: Value =
        serde_json::from_str(include_str!("../fixtures/opencode-permission.json")).unwrap();
    let r = map_hook(&fixture).unwrap();
    assert_eq!(r.status, AgentStatus::Blocked);
    assert_eq!(r.message.as_deref(), Some("bash: rm -rf build"));
    let bare = json!({"event": "permission.asked", "permission": "edit"});
    assert_eq!(map_hook(&bare).unwrap().message.as_deref(), Some("edit"));
    let question = json!({"event": "question.asked", "question": "Which branch?\u{202e}"});
    let r = map_hook(&question).unwrap();
    assert_eq!(
        (r.status, r.message.as_deref()),
        (AgentStatus::Blocked, Some("Which branch?"))
    );
}

#[test]
fn an_error_is_an_error_but_an_interrupt_is_not() {
    let error = |name: &str| json!({"event": "session.error", "error": name});
    assert_eq!(st(error("APIError")), Some(AgentStatus::Error));
    assert_eq!(
        st(json!({"event": "session.error"})),
        Some(AgentStatus::Error)
    );
    assert_eq!(st(error("MessageAbortedError")), None);
}

#[test]
fn a_subagent_reports_only_its_questions_for_the_root_session() {
    let child = |name: &str| json!({"event": name, "session_id": "ses_root", "child": true});
    let r = map_hook(&child("permission.asked")).unwrap();
    assert_eq!(
        (r.status, r.session_id.as_deref()),
        (AgentStatus::Blocked, Some("ses_root"))
    );
    assert_eq!(st(child("question.replied")), Some(AgentStatus::Working));
    for name in [
        "session.idle",
        "chat.message",
        "session.error",
        "session.compacted",
    ] {
        assert_eq!(st(child(name)), None, "{name}");
    }
}

#[test]
fn unknown_and_malformed_payloads_are_ignored() {
    assert_eq!(st(event("session.updated")), None);
    assert_eq!(st(event("message.part.updated")), None);
    assert_eq!(st(json!({"session_id": "x"})), None);
    assert_eq!(st(json!("nope")), None);
    assert_eq!(st(json!({"event": 3})), None);
    assert_eq!(map_hook(&event("session.idle")).unwrap().message, None);
}

#[test]
fn the_request_names_opencode() {
    let Some(HookRequest::Agent(r)) = request_for("t4", 9, &event("session.idle")) else {
        panic!("expected a status report");
    };
    assert_eq!(
        serde_json::to_value(r).unwrap(),
        json!({"terminal_id":"t4","seq":9,"status":"done","agent":"opencode","session_id":"ses_1"})
    );
    assert!(request_for("t4", 9, &event("session.updated")).is_none());
}

#[test]
fn a_completed_message_is_spend_and_no_status() {
    let message = json!({"event": "message.completed", "message_id": "msg_1", "provider": "anthropic", "cost": 0.25, "completed_at": 7});
    assert_eq!(st(message.clone()), None);
    assert_eq!(
        request_for("t4", 9, &message),
        Some(HookRequest::Spend(LimitsSpend {
            message_id: "msg_1".into(),
            provider: "anthropic".into(),
            cost: 0.25,
            completed_at: 7,
            terminal_id: Some("t4".into()),
        }))
    );
    for (key, bad) in [
        ("cost", json!(-0.1)),
        ("cost", Value::Null),
        ("message_id", json!("")),
        ("provider", Value::Null),
        ("completed_at", Value::Null),
    ] {
        let mut broken = message.clone();
        broken[key] = bad;
        assert_eq!(request_for("t4", 9, &broken), None, "{broken}");
    }
}

#[test]
fn the_plugin_calls_the_quoted_binary_and_carries_the_marker_of_its_channel() {
    let exe = Path::new(r#"/b/it's "p"/poimen-server"#);
    let text = plugin(exe, Channel::Stable);
    assert!(text.starts_with("// poimen-agent-hook: "), "{text}");
    assert!(text.contains(r#"const EXE = "/b/it's \"p\"/poimen-server";"#));
    assert_eq!(called_exe(&text).as_deref(), Some(exe));
    assert!(!text.contains("__"), "every placeholder is filled");
    let rc = plugin(exe, Channel::Rc);
    assert!(rc.starts_with("// poimen-rc-agent-hook: "));
    assert!(ours(&rc, Channel::Rc) && !ours(&rc, Channel::Stable));
    assert!(!ours(&text, Channel::Rc));
    let windows = plugin(Path::new(r"C:\P\poimen-server.exe"), Channel::Stable);
    assert!(windows.contains(r#"const EXE = "C:\\P\\poimen-server.exe";"#));
}

#[test]
fn the_plugin_forwards_every_event_map_hook_knows() {
    for name in [
        "session.status",
        "session.idle",
        "session.error",
        "session.compacted",
        "permission.asked",
        "permission.replied",
        "question.asked",
        "question.replied",
        "question.rejected",
    ] {
        assert!(TEMPLATE.contains(&format!("\"{name}\",")), "{name}");
    }
    for name in [
        "poimen.start",
        "poimen.exit",
        "chat.message",
        "message.completed",
    ] {
        assert!(TEMPLATE.contains(&format!("event: \"{name}\"")), "{name}");
    }
}

fn temp(name: &str) -> TestDir {
    TestDir::new(name)
}

#[test]
fn install_is_idempotent_and_leaves_other_plugins_alone() {
    let home = temp("install");
    let exe = home.join("poimen-server");
    std::fs::write(&exe, "").unwrap();
    let path = default_plugin_path(&home, Channel::Stable);
    assert!(path.ends_with(".config/opencode/plugins/poimen-agent-state.js"));
    let theirs = path.with_file_name("herdr-agent-state.js");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&theirs, "// theirs\n").unwrap();
    let status = |c| super::status(&path, c, None).unwrap();
    assert_eq!(status(Channel::Stable).missing, PARTS.to_vec());
    install(&path, &exe, Channel::Stable, None).unwrap();
    let first = std::fs::read_to_string(&path).unwrap();
    install(&path, &exe, Channel::Stable, None).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
    assert_eq!(status(Channel::Stable).installed, PARTS.to_vec());
    assert!(status(Channel::Rc).installed.is_empty());
    // The rc plugin is a file of its own beside it.
    let rc = default_plugin_path(&home, Channel::Rc);
    install(&rc, &exe, Channel::Rc, None).unwrap();
    assert!(uninstall(&path, Channel::Stable).unwrap());
    assert!(!path.exists() && rc.exists());
    assert!(!uninstall(&path, Channel::Stable).unwrap());
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "// theirs\n");
    let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 2, "no temp file is left: {names:?}");
}

#[test]
fn an_older_plugin_or_a_moved_binary_is_missing_and_install_repairs_it() {
    let home = temp("repair");
    let exe = home.join("poimen-server");
    std::fs::write(&exe, "").unwrap();
    let path = default_plugin_path(&home, Channel::Stable);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let old = format!(
        "{}: an older version\nconst EXE = {:?};\n",
        marker(Channel::Stable),
        exe.display().to_string()
    );
    std::fs::write(&path, old).unwrap();
    assert!(
        status(&path, Channel::Stable, None)
            .unwrap()
            .installed
            .is_empty()
    );
    install(&path, &exe, Channel::Stable, None).unwrap();
    assert_eq!(
        status(&path, Channel::Stable, None).unwrap().installed,
        PARTS.to_vec()
    );
    std::fs::remove_file(&exe).unwrap();
    assert!(
        status(&path, Channel::Stable, None)
            .unwrap()
            .installed
            .is_empty()
    );
}

#[test]
fn a_file_of_that_name_that_is_not_ours_is_refused_and_kept() {
    let home = temp("theirs");
    let path = default_plugin_path(&home, Channel::Stable);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "export const Mine = async () => ({});\n").unwrap();
    assert!(install(&path, Path::new("/x/p"), Channel::Stable, None).is_err());
    assert!(!uninstall(&path, Channel::Stable).unwrap());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "export const Mine = async () => ({});\n"
    );
}
