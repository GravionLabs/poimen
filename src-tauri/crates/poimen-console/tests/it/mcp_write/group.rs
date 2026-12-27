//! `prompt_agent {to}` (#1348): a group of agents in the caller's own space.

use poimen_client::protocol::{AttachMode, decode_bytes};

use super::*;

/// A terminal of `space` whose agent of `kind` reports `status`.
fn agent_of(f: &Fixture, space: &str, kind: &str, status: AgentStatus) -> String {
    let id = f
        .client
        .create_terminal(&TerminalCreate {
            space_id: space.to_owned(),
            name: Some(kind.into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    f.client
        .request(
            "terminal.report_agent",
            json!({"terminal_id": id, "seq": 1, "status": status, "agent": kind}),
        )
        .unwrap();
    id
}

/// A terminal of the own space whose program reports `done` as `app` (OSC 7501) and `working`
/// once a line was typed; with `hook`, an idle agent of that kind runs behind the report.
fn program_of(f: &Fixture, rx: &Receiver<Event>, app: &str, hook: Option<&str>) -> String {
    let script = format!(
        r"printf '\033]7501;state=done:app={app}\007'; read line; printf '\033]7501;state=working:app={app}\007'; sleep 60"
    );
    let id = f
        .client
        .create_terminal(&TerminalCreate {
            space_id: f.own_space.clone(),
            name: Some(app.into()),
            command: Some(vec!["sh".into(), "-c".into(), script]),
            ..Default::default()
        })
        .unwrap()
        .id;
    if let Some(kind) = hook {
        f.client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": id, "seq": 1, "status": "idle", "agent": kind}),
            )
            .unwrap();
    }
    let reported = || {
        f.client.list_terminals(None).unwrap().iter().any(|t| {
            t.id == id
                && t.agent_source.as_deref() == Some("osc7501")
                && t.hook_agent_kind() == hook
        })
    };
    while !reported() {
        next_matching(rx, |e| matches!(e, Event::AgentStatusChanged { .. }));
    }
    id
}

/// The agent reports `working` once `typed` shows in its terminal's output, so a prompt of a
/// group is not answered before it was sent, however many go first.
fn work_when_typed(client: &Client, terminal: &str, kind: &str, typed: &str) {
    let mut attachment = client.attach(terminal, AttachMode::Observe, false).unwrap();
    let (client, terminal) = (client.clone(), terminal.to_owned());
    let (kind, typed) = (kind.to_owned(), typed.to_owned());
    thread::spawn(move || {
        let mut seen = decode_bytes(&attachment.info.snapshot).unwrap();
        while !String::from_utf8_lossy(&seen).contains(&typed) {
            // Ends with an error when the fixture's server goes away.
            match attachment.next_record() {
                Ok(Event::TerminalOutput { data, .. }) => {
                    seen.extend(decode_bytes(&data).unwrap());
                }
                Ok(_) => {}
                Err(_) => return,
            }
        }
        client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": terminal, "seq": 2, "status": "working", "agent": kind}),
            )
            .unwrap();
    });
}

/// The `key` of every entry of `list`, in terminal order.
fn column(answer: &Value, list: &str, key: &str) -> Vec<(String, Value)> {
    let mut rows: Vec<_> = answer["structuredContent"][list]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["terminal"].as_str().unwrap().to_owned(), e[key].clone()))
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows
}

fn sorted(rows: &[(&str, &str)]) -> Vec<(String, Value)> {
    let mut rows: Vec<_> = rows
        .iter()
        .map(|(t, v)| ((*t).to_owned(), json!(v)))
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows
}

fn prompt_group(f: &Fixture, args: Value) -> Value {
    call(
        &f.client,
        &env(Some(&f.caller), None, WAIT),
        "prompt_agent",
        args,
    )
}

#[test]
fn idle_prompts_the_free_agents_of_the_own_space_and_lists_the_busy_ones() {
    let f = fixture("groupidle");
    // Besides the idle claude `sibling`: three agents of different kinds and states.
    let codex = agent_of(&f, &f.own_space, "codex", AgentStatus::Done);
    let copilot = agent_of(&f, &f.own_space, "copilot", AgentStatus::Working);
    let gemini = agent_of(&f, &f.own_space, "gemini", AgentStatus::Blocked);
    let rx = app(&f.client);
    work_when_typed(&f.client, &f.sibling, "claude", "status?");
    work_when_typed(&f.client, &codex, "codex", "status?");
    let r = prompt_group(&f, json!({"to": "@idle", "text": "status?"}));
    assert_eq!(r["isError"], Value::Null, "{r}");
    // Neither the caller nor the idle agent of the other space.
    assert_eq!(
        column(&r, "results", "status"),
        sorted(&[(&f.sibling, "working"), (&codex, "working")]),
        "{r}"
    );
    assert_eq!(
        column(&r, "skipped", "reason"),
        sorted(&[(&copilot, "working"), (&gemini, "blocked")]),
        "{r}"
    );
    // Each prompted agent got an assignment of its own (#1347).
    let dispatches = column(&r, "results", "dispatch");
    assert!(dispatches.iter().all(|(_, d)| d.is_string()), "{r}");
    assert_ne!(dispatches[0].1, dispatches[1].1, "{r}");
    // Each write is announced for its terminal, and nobody was asked.
    let mut written = Vec::new();
    while written.len() < 2 {
        let event = next_matching(&rx, |e| {
            matches!(
                e,
                Event::AgentConfirmRequested { .. } | Event::AgentWrote { .. }
            )
        });
        let Event::AgentWrote { terminal_id, .. } = event else {
            panic!("a confirmation was asked in the own space");
        };
        written.push(terminal_id.unwrap());
    }
    written.sort();
    let mut expected = vec![f.sibling.clone(), codex];
    expected.sort();
    assert_eq!(written, expected);
}

#[test]
fn a_kind_prompts_only_that_kind_and_all_reaches_every_free_agent() {
    let f = fixture("groupkind");
    let codex = agent_of(&f, &f.own_space, "codex", AgentStatus::Idle);
    let failed = agent_of(&f, &f.own_space, "gemini", AgentStatus::Error);
    let busy = agent_of(&f, &f.own_space, "codex", AgentStatus::Working);
    agent_of(&f, &f.other_space, "codex", AgentStatus::Idle);
    work_when_typed(&f.client, &codex, "codex", "only codex");
    let r = prompt_group(&f, json!({"to": "@codex", "text": "only codex"}));
    assert_eq!(
        column(&r, "results", "agent"),
        sorted(&[(&codex, "codex")]),
        "{r}"
    );
    assert_eq!(
        column(&r, "skipped", "reason"),
        sorted(&[(&busy, "working")]),
        "{r}"
    );
    // `codex` works now; the others react so that no prompt waits to the end.
    work_when_typed(&f.client, &f.sibling, "claude", "everyone");
    work_when_typed(&f.client, &failed, "gemini", "everyone");
    let r = prompt_group(&f, json!({"to": "@all", "text": "everyone"}));
    assert_eq!(
        column(&r, "results", "status"),
        sorted(&[(&f.sibling, "working"), (&failed, "working")]),
        "{r}"
    );
    assert_eq!(
        column(&r, "skipped", "reason"),
        sorted(&[(&codex, "working"), (&busy, "working")]),
        "{r}"
    );
}

#[test]
fn a_program_status_is_no_agent_and_a_hook_agent_behind_one_keeps_its_kind() {
    let f = fixture("groupprogram");
    let rx = app(&f.client);
    // A shell whose program calls itself `codex`, and a real codex agent behind another name.
    program_of(&f, &rx, "codex", None);
    let codex = program_of(&f, &rx, "deliver", Some("codex"));
    let r = prompt_group(&f, json!({"to": "@codex", "text": "only agents"}));
    assert_eq!(
        column(&r, "results", "agent"),
        sorted(&[(&codex, "codex")]),
        "{r}"
    );
    assert_eq!(r["structuredContent"]["skipped"], json!([]), "{r}");
    // `codex` works now; neither group reaches the shell.
    work_when_typed(&f.client, &f.sibling, "claude", "everyone");
    for to in ["@all", "@idle"] {
        let r = prompt_group(&f, json!({"to": to, "text": "everyone"}));
        let mut listed = column(&r, "results", "agent");
        listed.extend(column(&r, "skipped", "agent"));
        listed.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            listed,
            sorted(&[(&f.sibling, "claude"), (&codex, "codex")]),
            "{r}"
        );
    }
}

#[test]
fn a_refused_text_fails_the_group_call_before_anyone_is_prompted() {
    let f = fixture("grouptext");
    for (refused, why) in [
        ("!ls", "starts with `!`"),
        ("a\x1b", "U+001B at position 2"),
    ] {
        // Also with nobody to prompt: the check is the group's own.
        for to in ["@all", "@codex"] {
            let r = prompt_group(&f, json!({"to": to, "text": refused}));
            assert_eq!(r["isError"], true, "{r}");
            assert!(text(&r).contains(why), "{r}");
        }
    }
    let listed = f.client.list_terminals(None).unwrap();
    assert!(listed.iter().all(|t| t.dispatch.is_none()), "{listed:?}");
}

#[test]
fn a_group_never_reaches_another_space() {
    let f = fixture("groupspace");
    let _app = app(&f.client);
    let r = prompt_group(
        &f,
        json!({"to": "@all", "space": f.other_space, "text": "hi"}),
    );
    assert_eq!(r["isError"], true);
    assert!(text(&r).contains("own space"), "{r}");
    let r = prompt_group(&f, json!({"to": "@all", "terminal": f.other, "text": "hi"}));
    assert_eq!(r["isError"], true);
    assert!(text(&r).contains("not both"), "{r}");
    let r = prompt_group(&f, json!({"to": "all", "text": "hi"}));
    assert_eq!(r["isError"], true);
    let r = call(
        &f.client,
        &env(None, None, WAIT),
        "prompt_agent",
        json!({"to": "@all", "text": "hi"}),
    );
    assert!(text(&r).contains("POIMEN_TERMINAL_ID"), "{r}");
    // A kind nobody has: an empty answer, not an error.
    let r = prompt_group(&f, json!({"to": "@codex", "text": "hi"}));
    assert_eq!(r["structuredContent"]["results"], json!([]), "{r}");
    assert_eq!(r["structuredContent"]["skipped"], json!([]), "{r}");
}
