//! The line `poimen session run` types under a sandbox profile (ADR 0044), against a fake server
//! that records it and has the agent running right after.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::{SessionContext, SessionRequest, run_session};
use crate::Client;
use crate::test_socket::temp_socket;
use crate::transport::Listener;

/// The caller `t1` runs under `caller`; `t2` is the new terminal, whose agent is done as soon as
/// its line is typed. Returns the typed input.
fn fake_server(path: &Path, caller: Option<&'static str>) -> Arc<Mutex<Vec<String>>> {
    let listener = Listener::bind(path).unwrap();
    let typed = Arc::new(Mutex::new(Vec::new()));
    let seen = typed.clone();
    thread::spawn(move || {
        while let Ok(conn) = listener.accept() {
            let seen = seen.clone();
            thread::spawn(move || {
                let mut out = conn.clone();
                for line in BufReader::new(conn).lines() {
                    let Ok(line) = line else { return };
                    let req: Value = serde_json::from_str(&line).unwrap();
                    let terminal = |id: &str| {
                        json!({"id": id, "space_id": "s1", "name": id, "cwd": "/w",
                            "cols": 80, "rows": 24, "status": "running"})
                    };
                    let result = match req["method"].as_str().unwrap() {
                        "terminal.list" => {
                            let mut lead = terminal("t1");
                            lead["sandbox"] = json!(caller);
                            let mut new = terminal("t2");
                            if !seen.lock().unwrap().is_empty() {
                                new["agent"] = json!({"agent": "claude", "status": "done",
                                    "updated_at_ms": 0});
                            }
                            json!({"terminals": [lead, new]})
                        }
                        "space.list" => json!({"spaces": [{"id": "s1", "name": "w",
                            "cwd": "/w"}]}),
                        "terminal.create" => json!({"terminal": terminal("t2")}),
                        "terminal.input" => {
                            seen.lock().unwrap().push(req["params"].to_string());
                            Value::Null
                        }
                        _ => Value::Null,
                    };
                    let answer = json!({"id": req["id"], "result": result});
                    if writeln!(out, "{answer}").is_err() {
                        return;
                    }
                }
            });
        }
    });
    typed
}

/// The input typed for a session of `t1` whose settings name `default`.
fn typed_line(default: Option<&str>, caller: Option<&'static str>) -> String {
    let home = tempfile::tempdir().unwrap();
    if let Some(profile) = default {
        let config = poimen_core::settings::config_path(home.path());
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(config, json!({"sandbox": {"profile": profile}}).to_string()).unwrap();
    }
    let (_dir, path) = temp_socket("session-sandbox");
    let typed = fake_server(&path, caller);
    let ctx = SessionContext {
        caller: Some("t1"),
        home: Some(home.path()),
        confirm_wait: Duration::from_secs(2),
    };
    let req = SessionRequest {
        harness: "claude".into(),
        prompt: "hi".into(),
        ..Default::default()
    };
    // The fake server streams no events, so the wait after the start may fail.
    let _ = run_session(&Client::new(&path), &ctx, &req, |_| {});
    let typed = typed.lock().unwrap();
    typed.first().expect("a typed line").clone()
}

#[test]
fn a_session_types_the_sandbox_line_of_the_default_profile() {
    let line = typed_line(Some("worktree"), None);
    assert!(
        line.contains("sandbox-run --profile=worktree --harness=claude -- "),
        "{line}"
    );
    assert!(!typed_line(None, None).contains("sandbox-run"));
}

#[test]
fn a_sandboxed_caller_cannot_start_a_looser_session() {
    for default in [None, Some("none"), Some("worktree")] {
        let line = typed_line(default, Some("offline"));
        assert!(line.contains("--profile=offline "), "{default:?}: {line}");
    }
}

#[test]
fn the_harnesses_of_a_commented_config_file_are_read() {
    let home = tempfile::TempDir::new().unwrap();
    let config = poimen_core::settings::config_path(home.path());
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(
        &config,
        "// mine\n{ \"harnesses\": { /* h */ \"mine\": { \"command\": [\"mine\"] } } }",
    )
    .unwrap();
    let found = super::harnesses_of(Some(home.path()));
    assert!(found.iter().any(|h| h.id == "mine"));
}
