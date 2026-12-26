use super::*;
use poimen_client::protocol::AgentInfo;
use poimen_client::protocol::verify::{Verify, VerifyStatus};

#[test]
fn error_progress_kind_and_title_reach_the_pane_and_its_event() {
    let event = backend_event(&Event::AgentStatusChanged {
        terminal_id: "t1".into(),
        status: AgentStatus::Error,
        agent: None,
        session_id: None,
        message: None,
        message_at: None,
        progress: Some(40),
        kind: Some("auth".into()),
        tone: None,
        title: Some("build".into()),
        silent_since: None,
    });
    assert_eq!(
        event.data,
        json!({"terminal_id": "t1", "agent_status": "error", "agent_progress": 40,
            "agent_kind": "auth", "agent_title": "build"})
    );
    let mut t = terminal("t1", "s1", "a");
    t.agent = Some(AgentInfo {
        reported_at: None,
        status_since: None,
        silent_since: None,
        seen_at: None,
        status: AgentStatus::Error,
        agent: None,
        session_id: None,
        model: None,
        message: None,
        message_at: None,
        progress: Some(40),
        kind: Some("auth".into()),
        tone: None,
        title: Some("build".into()),
        question: None,
    });
    let snapshot = snap(&[space("s1", "api")], &[t, terminal("t2", "s1", "b")]);
    let pane = &snapshot["terminals"][0];
    assert_eq!(pane["agent_status"], "error");
    assert_eq!(pane["agent_progress"], 40);
    assert_eq!(pane["agent_kind"], "auth");
    assert_eq!(pane["agent_title"], "build");
    assert_eq!(snapshot["spaces"][0]["agent_status"], "error");
    assert!(snapshot["terminals"][1].get("agent_progress").is_none());
}

#[test]
fn a_prompt_draft_is_told_to_the_server_on_the_stream_of_its_terminal() {
    let (backend, log, _dir) = backend_for("draft", vec![], false);
    let (opened, _rx) = collect(&backend, Mode::Observe, false);
    opened.unwrap();
    backend.terminal_draft("t1", true).unwrap();
    backend.terminal_draft("t1", false).unwrap();
    // Other terminals have no stream here: nothing is sent for them.
    backend.terminal_draft("t2", true).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while lock(&log)
        .iter()
        .filter(|l| l.starts_with("terminal.set_draft"))
        .count()
        < 2
    {
        assert!(
            std::time::Instant::now() < deadline,
            "the draft was never sent"
        );
        std::thread::yield_now();
    }
    let sent = lock(&log)
        .iter()
        .filter(|l| l.starts_with("terminal.set_draft"))
        .map(|l| serde_json::from_str::<Value>(&l["terminal.set_draft ".len()..]).unwrap())
        .map(|p| {
            (
                p["terminal_id"].as_str().unwrap().to_owned(),
                p["draft"].as_bool().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        sent,
        vec![("t1".to_owned(), true), ("t1".to_owned(), false)]
    );
}

#[test]
fn a_stream_opened_while_a_draft_is_held_tells_the_server_again() {
    let (backend, log, _dir) = backend_for("draft-again", vec![], false);
    backend.terminal_draft("t1", true).unwrap();
    let (opened, _rx) = collect(&backend, Mode::Observe, false);
    opened.unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !lock(&log)
        .iter()
        .any(|l| l.starts_with("terminal.set_draft"))
    {
        assert!(
            std::time::Instant::now() < deadline,
            "the draft was never sent"
        );
        std::thread::yield_now();
    }
    assert_eq!(params_of(&log, "terminal.set_draft")["draft"], true);
}

#[test]
fn a_held_controller_is_reported_as_a_closed_record_not_an_error() {
    let (backend, _, _dir) = backend_for("held", vec![], true);
    let (opened, rx) = collect(&backend, Mode::Control, false);
    assert!(opened.is_ok());
    let (_, record) = rx.recv().unwrap();
    assert!(matches!(
        record,
        StreamRecord::Closed {
            code: Some(CloseCode::ControllerHeld),
            ..
        }
    ));
}

#[test]
fn the_linked_issue_of_a_space_reaches_the_snapshot() {
    let mut linked = space("s1", "api");
    linked.issue = Some(poimen_client::protocol::SpaceIssue {
        number: 12,
        url: "https://github.com/o/r/issues/12".into(),
    });
    let snapshot = snap(&[linked, space("s2", "web")], &[]);
    assert_eq!(
        snapshot["spaces"][0]["issue"],
        json!({"number": 12, "url": "https://github.com/o/r/issues/12"})
    );
    assert!(snapshot["spaces"][1].get("issue").is_none());
}

#[test]
fn the_model_dispatch_and_report_of_a_worker_reach_the_snapshot() {
    let mut worker = terminal("t1", "s1", "a");
    worker.args = vec!["--resume".into(), "--model".into(), "opus".into()];
    worker.dispatch = Some("d1".into());
    worker.report = Some(poimen_client::protocol::report::AgentReport {
        outcome: "succeeded".into(),
        summary: "done".into(),
        files: vec!["a.rs".into()],
        at: 5,
        notified: true,
        dispatch: Some("d1".into()),
    });
    let mut inline = terminal("t2", "s1", "b");
    inline.args = vec!["--model=sonnet".into()];
    let snapshot = snap(
        &[space("s1", "api")],
        &[worker, inline, terminal("t3", "s1", "c")],
    );
    assert_eq!(snapshot["terminals"][0]["model"], "opus");
    assert_eq!(snapshot["terminals"][0]["dispatch"], "d1");
    assert_eq!(
        snapshot["terminals"][0]["report"],
        json!({"outcome": "succeeded", "summary": "done"})
    );
    assert_eq!(snapshot["terminals"][1]["model"], "sonnet");
    for key in ["model", "dispatch", "report"] {
        assert!(snapshot["terminals"][2].get(key).is_none(), "{key}");
    }
}

#[test]
fn the_verify_of_the_current_dispatch_reaches_the_snapshot() {
    let verified = |id: &str, dispatch: Option<&str>, of: Option<&str>, status, exit_code| {
        let mut t = terminal(id, "s1", id);
        t.dispatch = dispatch.map(str::to_owned);
        t.verify = Some(Verify {
            status,
            command: "make check".into(),
            exit_code,
            tail: vec![],
            terminal: None,
            started_at: 1,
            ended_at: None,
            timeout_ms: 1000,
            dispatch: of.map(str::to_owned),
            send_back: false,
            returns: 0,
            return_sent_at: None,
            on_demand: false,
        });
        t
    };
    let snapshot = snap(
        &[space("s1", "api")],
        &[
            verified("t1", Some("d2"), Some("d2"), VerifyStatus::Failed, Some(3)),
            verified("t2", Some("d2"), None, VerifyStatus::TimedOut, None),
            verified("t3", Some("d2"), Some("d1"), VerifyStatus::Passed, Some(0)),
            verified("t4", None, Some("d1"), VerifyStatus::Passed, Some(0)),
            terminal("t5", "s1", "e"),
        ],
    );
    assert_eq!(
        snapshot["terminals"][0]["verify"],
        json!({"status": "failed", "exit_code": 3})
    );
    assert_eq!(
        snapshot["terminals"][1]["verify"],
        json!({"status": "timed_out"})
    );
    for i in [2, 3, 4] {
        assert!(snapshot["terminals"][i].get("verify").is_none(), "{i}");
    }
}

#[test]
fn the_reported_model_reaches_the_snapshot_terminal() {
    let mut t = terminal("t1", "s1", "a");
    t.agent = Some(AgentInfo {
        reported_at: None,
        status_since: None,
        silent_since: None,
        seen_at: None,
        status: AgentStatus::Idle,
        agent: Some("claude".into()),
        session_id: None,
        model: Some("claude-opus-5-5".into()),
        message: None,
        message_at: None,
        progress: None,
        kind: None,
        tone: None,
        title: None,
        question: None,
    });
    t.args = vec!["--model".into(), "sonnet".into()];
    let snapshot = snap(&[space("s1", "api")], &[t, terminal("t2", "s1", "b")]);
    // The model the hooks reported wins over the command line.
    assert_eq!(snapshot["terminals"][0]["model"], "claude-opus-5-5");
    assert!(snapshot["terminals"][1].get("model").is_none());
}

#[test]
fn an_account_is_set_on_the_server_and_its_env_typed_with_the_agent() {
    let (_dir, path) = temp_socket("account");
    let log = Arc::new(Mutex::new(Vec::new()));
    serve(
        &path,
        log.clone(),
        move |method, _| match method {
            "terminal.list" => Ok(json!({"terminals": [term_json("t1", "s1")]})),
            "terminal.input" => Ok(json!({})),
            "terminal.set_account" => Ok(json!({"env": {"CLAUDE_CONFIG_DIR": "/h/c w"}})),
            _ => Err(("unknown_method", "no")),
        },
        vec![],
    );
    let backend = PoimenBackend::new(Client::new(path));
    let work = crate::backend::AccountChoice {
        agent: "claude".into(),
        name: "work".into(),
    };
    backend
        .agent_start("t1", "aider", None, &[], Some(&work), "")
        .unwrap();
    assert_eq!(
        params_of(&log, "terminal.set_account"),
        json!({"terminal_id": "t1", "agent": "claude", "account": "work"})
    );
    assert_eq!(
        params_of(&log, "terminal.input")["data"],
        "CLAUDE_CONFIG_DIR='/h/c w' aider\r"
    );
}

#[test]
fn an_account_on_a_server_without_accounts_is_refused_and_nothing_is_typed() {
    let (_dir, path) = temp_socket("account-old");
    let log = Arc::new(Mutex::new(Vec::new()));
    serve(
        &path,
        log.clone(),
        move |method, _| match method {
            "terminal.list" => Ok(json!({"terminals": [term_json("t1", "s1")]})),
            "terminal.input" => Ok(json!({})),
            _ => Err(("unknown_method", "no")),
        },
        vec![],
    );
    let backend = PoimenBackend::new(Client::new(path));
    let work = crate::backend::AccountChoice {
        agent: "claude".into(),
        name: "work".into(),
    };
    let err = backend
        .agent_start("t1", "aider", None, &[], Some(&work), "")
        .unwrap_err();
    assert!(err.contains("restart it"), "{err}");
    assert!(!lock(&log).iter().any(|l| l.starts_with("terminal.input")));
    // Without an account the older server is fine.
    backend
        .agent_start("t1", "aider", None, &[], None, "")
        .unwrap();
    assert_eq!(params_of(&log, "terminal.input")["data"], "aider\r");
}

#[test]
fn an_account_is_cleared_again_when_the_shell_cannot_take_the_start() {
    let (_dir, path) = temp_socket("account-cmd");
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut cmd = term_json("t1", "s1");
    cmd["program"] = json!("cmd.exe");
    serve(
        &path,
        log.clone(),
        move |method, _| match method {
            "terminal.list" => Ok(json!({"terminals": [cmd.clone()]})),
            "terminal.set_account" => Ok(json!({"env": {"CLAUDE_CONFIG_DIR": "/h/c"}})),
            _ => Err(("unknown_method", "no")),
        },
        vec![],
    );
    let backend = PoimenBackend::new(Client::new(path));
    let work = crate::backend::AccountChoice {
        agent: "claude".into(),
        name: "work".into(),
    };
    let err = backend
        .agent_start("t1", "claude", None, &[], Some(&work), "")
        .unwrap_err();
    assert!(err.contains("cmd.exe"), "{err}");
    let set: Vec<String> = lock(&log)
        .iter()
        .filter(|l| l.starts_with("terminal.set_account"))
        .cloned()
        .collect();
    assert_eq!(set.len(), 2, "{set:?}");
    assert!(
        set[1].ends_with(r#"{"agent":"claude","terminal_id":"t1"}"#),
        "{}",
        set[1]
    );
}

#[test]
fn the_account_of_a_terminal_reaches_the_snapshot() {
    let mut t = terminal("t1", "s1", "a");
    assert_eq!(snapshot_terminal(&t, "s1", "tab1").account, None);
    t.account = Some("work".into());
    let pane = snapshot_terminal(&t, "s1", "tab1");
    assert_eq!(serde_json::to_value(&pane).unwrap()["account"], "work");
}

#[test]
fn the_agent_session_is_the_id_and_directory_the_hooks_reported() {
    let (_dir, path) = temp_socket("session");
    let log = Arc::new(Mutex::new(Vec::new()));
    serve(
        &path,
        log,
        |method, _| match method {
            "terminal.list" => {
                let mut a = term_json("t1", "s1");
                a["agent"] = json!({"status": "idle", "agent": "claude", "session_id": "abc-1"});
                let mut b = term_json("t2", "s1");
                b["agent"] = json!({"status": "idle", "agent": "copilot", "session_id": "0b7e"});
                let mut c = term_json("t3", "s1");
                c["agent"] = json!({"status": "idle", "agent": "claude"});
                // #1896: Claude Code's own status (OSC 7501) over the hooks' session.
                let mut e = term_json("t5", "s1");
                e["agent"] =
                    json!({"status": "idle", "agent": "claude-code", "session_id": "abc-2"});
                e["agent_source"] = json!("osc7501");
                e["hook_agent"] = json!("claude");
                Ok(json!({"terminals": [a, b, c, term_json("t4", "s1"), e]}))
            }
            _ => Err(("unknown_method", "no")),
        },
        vec![],
    );
    let backend = PoimenBackend::new(Client::new(path));
    let claude = backend.agent_session("t1").unwrap().unwrap();
    assert_eq!(
        (claude.agent, claude.session.as_str()),
        (crate::agent_session::TranscriptAgent::Claude, "abc-1")
    );
    assert!(!claude.cwd.is_empty());
    let copilot = backend.agent_session("t2").unwrap().unwrap();
    assert_eq!(
        (copilot.agent, copilot.session.as_str()),
        (crate::agent_session::TranscriptAgent::Copilot, "0b7e")
    );
    assert_eq!(backend.agent_session("t3"), Ok(None));
    assert_eq!(backend.agent_session("t4"), Ok(None));
    let program = backend.agent_session("t5").unwrap().unwrap();
    assert_eq!(
        (program.agent, program.session.as_str()),
        (crate::agent_session::TranscriptAgent::Claude, "abc-2")
    );
}

/// A server that answers `agent.answer` with `answer`.
fn answering_backend(
    name: &str,
    answer: Result<Value, (&'static str, &'static str)>,
) -> (PoimenBackend, Arc<Mutex<Vec<String>>>, TestDir) {
    let (dir, path) = temp_socket(name);
    let log = Arc::new(Mutex::new(Vec::new()));
    serve(
        &path,
        log.clone(),
        move |method, _| match method {
            "agent.answer" => answer.clone(),
            _ => Err(("unknown_method", "no")),
        },
        vec![],
    );
    (PoimenBackend::new(Client::new(path)), log, dir)
}

#[test]
fn an_answer_names_the_terminal_the_question_and_the_choice() {
    let (backend, log, _dir) = answering_backend("answer", Ok(json!({"answered": true})));
    let result = backend.agent_answer("t1", "q-7", "allow once").unwrap();
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        json!({"answered": true})
    );
    assert_eq!(
        params_of(&log, "agent.answer"),
        json!({"terminal_id": "t1", "question_id": "q-7", "choice": "allow once"})
    );
}

#[test]
fn a_refused_answer_is_a_result_with_its_reason() {
    let refused = json!({"answered": false, "refused": "draft"});
    let (backend, _, _dir) = answering_backend("answer-no", Ok(refused.clone()));
    let result = backend.agent_answer("t1", "q-7", "deny").unwrap();
    assert_eq!(serde_json::to_value(&result).unwrap(), refused);
}

#[test]
fn a_server_without_agent_answer_is_told_apart_by_its_error_text() {
    let (backend, _, _dir) = answering_backend("answer-old", Err(("unknown_method", "no")));
    let err = backend.agent_answer("t1", "q-7", "deny").unwrap_err();
    assert_eq!(err, "unknown_method");
}

#[test]
fn the_open_question_of_an_agent_reaches_the_snapshot() {
    let mut asking = terminal("t1", "s1", "a");
    asking.agent = serde_json::from_value(json!({
        "status": "blocked", "agent": "claude",
        "question": {"id": "q-7", "kind": "permission", "text": "Bash: ls",
                     "choices": ["allow once", "deny"], "asked_at": 5}
    }))
    .unwrap();
    let mut silent = terminal("t2", "s1", "b");
    silent.agent = serde_json::from_value(json!({"status": "blocked", "agent": "claude"})).unwrap();
    let panes = snap(&[space("s1", "api")], &[asking, silent])["terminals"].clone();
    assert_eq!(
        panes[0]["agent_question"],
        json!({"id": "q-7", "kind": "permission", "text": "Bash: ls",
               "choices": ["allow once", "deny"], "asked_at": 5})
    );
    assert!(panes[1].get("agent_question").is_none());
}

/// The data of every `terminal.input` the fake server saw, in order.
pub(super) fn inputs(log: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    lock(log)
        .iter()
        .filter_map(|l| l.strip_prefix("terminal.input "))
        .map(|p| {
            let params: Value = serde_json::from_str(p).unwrap();
            params["data"].as_str().unwrap().to_owned()
        })
        .collect()
}

/// Codex reports with its first turn: the start does not wait, and a prompt before that report
/// is typed with Enter as a write of its own.
#[test]
fn codex_starts_at_once_and_takes_a_prompt_before_its_first_report() {
    let (backend, log, _dir) = agent_backend("codex-resume", None);
    let args = ["resume".to_owned(), "019b5c2e".to_owned()];
    backend
        .agent_start("t1", "codex", None, &args, None, "")
        .unwrap();
    assert_eq!(inputs(&log), ["codex resume 019b5c2e\r"]);
    lock(&log).clear();
    let outcome = backend.agent_prompt("t1", "hi");
    assert!(
        matches!(outcome, PromptOutcome::Started { .. }),
        "{outcome:?}"
    );
    assert_eq!(inputs(&log), ["hi", "\r"]);
}

#[test]
fn nothing_is_typed_into_the_shell_of_a_codex_that_ended() {
    let (_dir, path) = temp_socket("codex-gone");
    let log = Arc::new(Mutex::new(Vec::new()));
    let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let gone = ended.clone();
    serve(
        &path,
        log.clone(),
        move |method, _| match method {
            "terminal.list" => {
                let mut t = term_json("t1", "s1");
                if gone.load(std::sync::atomic::Ordering::SeqCst) {
                    // As the server after a `gone` report: no agent, only the history.
                    t["status_history"] = json!([
                        {"at": 1, "status": "idle", "source": "codex"},
                        {"at": 2, "status": "gone"},
                    ]);
                }
                Ok(json!({"terminals": [t]}))
            }
            "terminal.input" => Ok(json!({})),
            _ => Err(("unknown_method", "no")),
        },
        vec![],
    );
    let backend = PoimenBackend::new(Client::new(path));
    backend
        .agent_start("t1", "codex", None, &[], None, "")
        .unwrap();
    ended.store(true, std::sync::atomic::Ordering::SeqCst);
    lock(&log).clear();
    let outcome = backend.agent_prompt("t1", "rm -rf x");
    assert!(
        matches!(outcome, PromptOutcome::Failed { .. }),
        "{outcome:?}"
    );
    assert!(inputs(&log).is_empty());
}
