use super::*;

fn read(on: Value) -> Vec<Result<EventTrigger, String>> {
    entries(&on, Path::new("/r/.github/workflows/triage.md"))
        .iter()
        .enumerate()
        .filter_map(|(i, v)| parse(i, v))
        .collect()
}

fn one(on: Value) -> EventTrigger {
    let mut all = read(on);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0).unwrap()
}

fn issue(pull: bool) -> Value {
    let mut issue = json!({
        "number": 7, "title": "It breaks", "body": "details",
        "html_url": "https://github.com/o/r/issues/7",
        "created_at": "2026-01-10T09:00:00Z",
        "user": {"login": "alice", "type": "User"},
    });
    if pull {
        issue["pull_request"] = json!({});
    }
    issue
}

fn comment(text: &str, pull: bool) -> Happened {
    let comment = json!({"id": 50, "body": text, "created_at": "2026-01-10T09:00:00Z",
                         "user": {"login": "bob"}});
    commented(&comment, &issue(pull)).unwrap()
}

fn did(action: &str, label: Option<&str>, pull: bool) -> Happened {
    let mut event = json!({"id": 9, "event": action, "created_at": "2026-01-10T09:00:00Z",
                           "actor": {"login": "bob"}, "issue": issue(pull)});
    if let Some(label) = label {
        event["label"] = json!({"name": label});
    }
    acted(&event).unwrap()
}

#[test]
fn a_slash_command_takes_the_file_name_and_listens_where_it_says() {
    let all = one(json!({"slash_command": null}));
    assert_eq!(
        all.text(),
        "when /triage is written on an issue or pull request"
    );
    assert_eq!(
        all.matches(&comment("/triage now", true)).as_deref(),
        Some("/triage on pull request #7 by bob")
    );
    for miss in ["triage", "please /triage", "/triaged", ""] {
        assert_eq!(all.matches(&comment(miss, false)), None, "{miss}");
    }
    let comments = one(json!({"slash_command": {"name": ["/fix"], "events": "issue_comment"}}));
    assert_eq!(comments.text(), "when /fix is written on an issue");
    assert!(comments.matches(&comment("/fix", false)).is_some());
    assert_eq!(comments.matches(&comment("/fix", true)), None);
    assert_eq!(
        comments.sources(),
        Sources {
            comments: true,
            ..Sources::default()
        }
    );
    let shorthand = one(json!("/fix"));
    assert!(shorthand.matches(&comment("/fix", false)).is_some());
}

#[test]
fn label_commands_and_activity_types_match_their_events() {
    let label = one(json!({"label_command": "deploy"}));
    assert_eq!(
        label
            .matches(&did("labeled", Some("Deploy"), true))
            .as_deref(),
        Some("label Deploy on pull request #7 by bob")
    );
    assert_eq!(
        label.matches(&did("unlabeled", Some("deploy"), false)),
        None
    );
    assert_eq!(label.matches(&did("labeled", Some("other"), false)), None);

    let issues = one(json!({"issues": {"types": ["opened", "labeled", "edited"], "names": "bug"}}));
    let opened_issue = opened(&issue(false)).unwrap();
    assert_eq!(
        issues.matches(&opened_issue).as_deref(),
        Some("issue #7 opened by alice")
    );
    assert_eq!(issues.matches(&opened(&issue(true)).unwrap()), None);
    assert!(
        issues
            .matches(&did("labeled", Some("bug"), false))
            .is_some()
    );
    assert_eq!(issues.matches(&did("labeled", Some("x"), false)), None);
    assert_eq!(issues.matches(&did("closed", None, false)), None);
    assert_eq!(
        issues.sources(),
        Sources {
            opened: true,
            actions: true,
            comments: false
        }
    );

    let pull = one(json!({"pull_request": null}));
    assert!(pull.matches(&opened(&issue(true)).unwrap()).is_some());
    assert_eq!(pull.matches(&did("closed", None, true)), None);
}

#[test]
fn what_cannot_be_applied_switches_the_trigger_off() {
    let errors: Vec<_> = read(json!({
        "pull_request": {"types": ["opened"], "branches": ["main"]},
        "issues": {"types": ["edited"]},
    }))
    .into_iter()
    .map(Result::unwrap_err)
    .collect();
    assert!(
        errors[0].contains("on.issues: none of the types edited"),
        "{errors:?}"
    );
    assert!(errors[1].contains("the filter branches"), "{errors:?}");
    assert!(read(json!({"slash_command": {"events": ["discussion"]}}))[0].is_err());
    assert!(read(json!({"issues": null, "roles": ["read"]}))[0].is_err());
    assert!(read(json!({"push": null, "schedule": "daily"})).is_empty());
}

#[test]
fn only_roles_with_write_access_start_a_run_and_on_roles_narrows_them() {
    let any = one(json!({"slash_command": "x", "roles": "all"}));
    for (role, permission, allowed) in [
        ("admin", "admin", true),
        ("maintain", "write", true),
        ("write", "write", true),
        ("triage", "read", false),
        ("read", "read", false),
        ("deployer", "write", true),
        ("auditor", "read", false),
        ("", "none", false),
    ] {
        assert_eq!(any.allows(role, permission), allowed, "{role}");
    }
    let admins = one(json!({"slash_command": "x", "roles": ["admin", "maintainer"]}));
    assert!(admins.allows("maintain", "write"));
    assert!(!admins.allows("write", "write"));
}

#[test]
fn the_context_of_an_event_is_the_item_and_a_comment_is_the_text() {
    let event = comment("/triage please", true);
    let text_only = context(&event, "o/r", "Do {needs.activation.outputs.text}");
    assert_eq!(text_only.title, "");
    assert_eq!(text_only.body, "/triage please");
    let with_item = context(
        &event,
        "o/r",
        "{github.event.pull_request.title} {needs.activation.outputs.text}",
    );
    assert_eq!(
        with_item,
        ScriptEvent {
            kind: ScriptEventKind::PullRequest,
            number: 7,
            title: "It breaks".into(),
            body: "details".into(),
            url: "https://github.com/o/r/issues/7".into(),
            repository: "o/r".into(),
            actor: "bob".into(),
        }
    );
    assert_eq!(refusal("{github.event.issue.number}", false), None);
    assert!(refusal("{github.event.issue.number}", true).is_some());
    assert!(refusal("{github.event.pull_request.number}", false).is_some());
}

#[test]
fn the_entries_of_github_are_read_with_their_actor_and_time() {
    let event = did("labeled", Some("bug"), false);
    assert_eq!((event.id, event.number, event.pull), (9, 7, false));
    assert_eq!(event.at_ms, 1_768_035_600_000);
    let bot = json!({"number": 1, "created_at": "2026-01-10T09:00:00Z",
                     "user": {"login": "x[bot]", "type": "Bot"}});
    assert!(opened(&bot).unwrap().bot);
    assert_eq!(opened(&json!({"number": 1})), None);
}

#[test]
fn an_assignment_is_by_the_assigner_not_the_assignee() {
    for action in ["assigned", "unassigned"] {
        let mut event = json!({"id": 9, "event": action, "created_at": "2026-01-10T09:00:00Z",
                               "actor": {"login": "alice"}, "assignee": {"login": "alice"},
                               "assigner": {"login": "robot[bot]", "type": "Bot"},
                               "issue": issue(false)});
        let by = acted(&event).unwrap();
        assert_eq!((by.actor.as_str(), by.bot), ("robot[bot]", true));
        event.as_object_mut().unwrap().remove("assigner");
        assert_eq!(acted(&event), None, "{action} by nobody");
    }
}

#[test]
fn a_gate_that_is_not_applied_switches_the_event_triggers_off() {
    for gate in GATES {
        let mut on = json!({"issues": null});
        on[gate] = json!("x");
        let error = read(on).remove(0).unwrap_err();
        assert!(error.contains(gate), "{error}");
    }
}
