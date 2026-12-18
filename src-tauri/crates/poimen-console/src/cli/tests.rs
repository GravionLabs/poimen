use super::*;

fn p(args: &[&str]) -> Result<Command, String> {
    parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

#[test]
fn sandbox_setup_is_the_only_sandbox_command_and_stays_local() {
    assert_eq!(p(&["sandbox", "setup"]), Ok(Command::SandboxSetup));
    for bad in [
        &["sandbox"][..],
        &["sandbox", "remove"],
        &["sandbox", "setup", "x"],
    ] {
        assert!(p(bad).is_err(), "{bad:?}");
    }
    let args = ["--machine", "box", "sandbox", "setup"].map(String::from);
    assert!(parse_invocation(&args).is_err());
}

#[test]
fn doctor_options() {
    let d = |json, bundle: Option<&str>| {
        Ok(Command::Doctor {
            json,
            bundle: bundle.map(String::from),
        })
    };
    assert_eq!(p(&["doctor"]), d(false, None));
    assert_eq!(p(&["doctor", "--json"]), d(true, None));
    assert_eq!(
        p(&["doctor", "--bundle", "out.json"]),
        d(false, Some("out.json"))
    );
    assert_eq!(
        p(&["doctor", "--json", "--bundle", "o"]),
        d(true, Some("o"))
    );
    assert!(p(&["doctor", "--bundle"]).is_err());
    assert!(p(&["doctor", "--x"]).is_err());
    assert!(p(&["doctor", "extra"]).is_err());
    assert_eq!(p(&["doctor", "--help"]), Ok(Command::Help));
}

fn session(args: &[&str]) -> Result<SessionRunArgs, String> {
    let mut all = vec!["session", "run"];
    all.extend(args);
    match p(&all)? {
        Command::SessionRun(a) => Ok(a),
        other => Err(format!("{other:?}")),
    }
}

#[test]
fn session_run_options() {
    let a = session(&[
        "--harness",
        "claude",
        "--prompt",
        "fix it's \"$(x); y\nnow",
        "--model",
        "opus",
        "--cwd",
        "/w",
        "--space",
        "s1",
        "--run",
        "r1",
        "--task",
        "t1",
        "--env",
        "A=1",
        "--env",
        "B=x=y",
        "--name",
        "tab",
        "--placement",
        "panel",
        "--close-on-end",
    ])
    .unwrap();
    assert_eq!(a.harness, "claude");
    assert_eq!(a.prompt, "fix it's \"$(x); y\nnow");
    assert_eq!(a.model.as_deref(), Some("opus"));
    assert_eq!(a.cwd.as_deref(), Some("/w"));
    assert_eq!(a.space.as_deref(), Some("s1"));
    assert_eq!(a.run.as_deref(), Some("r1"));
    assert_eq!(a.task.as_deref(), Some("t1"));
    assert_eq!(
        a.env,
        vec![("A".into(), "1".into()), ("B".into(), "x=y".into())]
    );
    assert_eq!(a.name.as_deref(), Some("tab"));
    assert_eq!(a.placement, Some(Placement::Panel));
    assert!(a.close_on_end);
    let min = session(&["--harness", "claude", "--prompt", "go"]).unwrap();
    assert_eq!((min.model, min.space, min.placement), (None, None, None));
    assert!(!min.close_on_end);
}

#[test]
fn session_run_rejects_bad_arguments() {
    for bad in [
        &["--prompt", "go"][..],
        &["--harness", "claude"],
        &["--harness", "claude", "--prompt"],
        &["--harness", "claude", "--prompt", "go", "--env", "NOEQ"],
        &["--harness", "claude", "--prompt", "go", "--env", "=v"],
        &["--harness", "claude", "--prompt", "go", "--placement", "x"],
        &["--harness", "claude", "--prompt", "go", "--bogus"],
        &["--harness", "claude", "--prompt", "go", "extra"],
    ] {
        assert!(session(bad).is_err(), "{bad:?}");
    }
    assert!(p(&["session"]).is_err());
    assert!(p(&["session", "stop"]).is_err());
}

#[test]
fn session_run_prompt_may_be_a_help_flag() {
    assert!(session(&["--harness", "claude", "--prompt", "--help"]).is_ok());
    assert_eq!(p(&["session", "run", "--help"]), Ok(Command::Help));
    assert_eq!(p(&["session", "--help"]), Ok(Command::Help));
}

#[test]
fn mcp_takes_no_arguments() {
    assert_eq!(p(&["mcp"]), Ok(Command::Mcp));
    assert!(p(&["mcp", "x"]).is_err());
    assert_eq!(p(&["mcp", "--help"]), Ok(Command::Help));
}

#[test]
fn help_after_dashdash_is_the_command() {
    let Ok(Command::Request(Request::New { command, .. })) =
        p(&["new", "work", "--", "grep", "--help"])
    else {
        panic!()
    };
    assert_eq!(
        command,
        Some(vec!["grep".to_string(), "--help".to_string()])
    );
    assert_eq!(p(&["new", "work", "-h"]), Ok(Command::Help));
}

#[test]
fn help_inside_text_is_text() {
    assert_eq!(
        p(&["send", "t1", "-h"]),
        Ok(Command::Request(Request::Send {
            terminal: "t1".into(),
            text: "-h".into(),
            enter: false
        }))
    );
    assert_eq!(
        p(&["prompt", "t1", "explain", "--help"]),
        Ok(Command::Request(Request::Prompt {
            terminal: "t1".into(),
            text: "explain --help".into()
        }))
    );
    assert_eq!(p(&["send", "--help"]), Ok(Command::Help));
    assert_eq!(p(&["prompt", "-h", "t1"]), Ok(Command::Help));
}

#[test]
fn dashdash_ends_options_for_send_and_prompt() {
    assert_eq!(
        p(&["send", "--enter", "t1", "--", "--version"]),
        Ok(Command::Request(Request::Send {
            terminal: "t1".into(),
            text: "--version".into(),
            enter: true
        }))
    );
    assert_eq!(
        p(&["prompt", "t1", "--", "--help", "me"]),
        Ok(Command::Request(Request::Prompt {
            terminal: "t1".into(),
            text: "--help me".into()
        }))
    );
}

#[test]
fn observes_by_default() {
    assert_eq!(
        p(&["attach", "t1"]),
        Ok(Command::Attach(AttachArgs {
            terminal_id: "t1".into(),
            mode: AttachMode::Observe,
            take_over: false
        }))
    );
}

#[test]
fn control_and_takeover() {
    let Ok(Command::Attach(a)) = p(&["attach", "--control", "--takeover", "t1"]) else {
        panic!()
    };
    assert_eq!(a.mode, AttachMode::Control);
    assert!(a.take_over);
}

#[test]
fn takeover_alone_is_refused() {
    assert!(p(&["attach", "--takeover", "t1"]).is_err());
}

#[test]
fn usage_keeps_the_column_indentation() {
    let line = |start: &str| {
        USAGE
            .lines()
            .find(|l| l.trim_start().starts_with(start))
            .unwrap_or_else(|| panic!("no usage line for {start}"))
            .to_owned()
    };
    assert!(line("ls [--json]").starts_with("  ls"));
    assert!(line("prompt_agent,").starts_with(&" ".repeat(38)));
    assert!(!line("mcp ").contains("read-only"));
}

#[test]
fn version_flags() {
    assert_eq!(p(&["--version"]), Ok(Command::Version));
    assert_eq!(p(&["-V"]), Ok(Command::Version));
}

#[test]
fn errors() {
    assert!(p(&["attach"]).is_err());
    assert!(p(&["attach", "a", "b"]).is_err());
    assert!(p(&["attach", "--nope", "a"]).is_err());
    assert!(p(&["bogus"]).is_err());
    assert_eq!(p(&[]), Ok(Command::Tui));
}

fn req(args: &[&str]) -> Request {
    match p(args) {
        Ok(Command::Request(r)) => r,
        other => panic!("{other:?}"),
    }
}

#[test]
fn ls_and_status_take_json() {
    assert_eq!(req(&["ls"]), Request::Ls { json: false });
    assert_eq!(req(&["ls", "--json"]), Request::Ls { json: true });
    assert_eq!(
        req(&["status", "--json", "t1"]),
        Request::Status {
            terminal: "t1".into(),
            json: true
        }
    );
    assert!(p(&["ls", "x"]).is_err());
    assert!(p(&["status"]).is_err());
    assert!(p(&["status", "a", "b"]).is_err());
    assert!(p(&["status", "--nope", "a"]).is_err());
}

#[test]
fn new_takes_the_command_after_the_dashes() {
    assert_eq!(
        req(&["new", "work", "--name", "build", "--", "make", "-j", "4"]),
        Request::New {
            space: "work".into(),
            name: Some("build".into()),
            command: Some(vec!["make".into(), "-j".into(), "4".into()]),
        }
    );
    assert_eq!(
        req(&["new", "s1"]),
        Request::New {
            space: "s1".into(),
            name: None,
            command: None
        }
    );
    assert!(p(&["new"]).is_err());
    assert!(p(&["new", "s1", "--"]).is_err());
    assert!(p(&["new", "a", "b"]).is_err());
    assert!(p(&["new", "a", "--name"]).is_err());
}

#[test]
fn send_and_prompt_join_the_words() {
    assert_eq!(
        req(&["send", "t1", "--enter", "ls", "-la"]),
        Request::Send {
            terminal: "t1".into(),
            text: "ls -la".into(),
            enter: true
        }
    );
    assert_eq!(
        req(&["prompt", "t1", "fix", "the bug"]),
        Request::Prompt {
            terminal: "t1".into(),
            text: "fix the bug".into()
        }
    );
    assert!(p(&["send", "t1"]).is_err());
    assert!(p(&["prompt"]).is_err());
    assert_eq!(p(&["send", "--help"]), Ok(Command::Help));
}

#[test]
fn limits_takes_json_and_no_machine() {
    assert_eq!(p(&["limits"]), Ok(Command::Limits { json: false }));
    assert_eq!(p(&["limits", "--json"]), Ok(Command::Limits { json: true }));
    assert!(p(&["limits", "work"]).is_err());
    assert!(p(&["limits", "--nope"]).is_err());
    let args = ["--machine", "m", "limits"].map(String::from);
    assert!(parse_invocation(&args).is_err());
}
