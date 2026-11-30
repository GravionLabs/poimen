//! `start_agent` of a harness without hooks (#1518): opencode never reports, so the start must
//! not wait for a report and close the terminal.

use super::*;

#[path = "../support/opencode.rs"]
mod opencode;

#[test]
fn a_harness_without_hooks_starts_without_a_report_and_keeps_running() {
    let f = fixture("hookless");
    let (home, seen) = opencode::home(&f.dir.join("."));
    let r = call(
        &f.client,
        &env(Some(&f.caller), Some(home), WAIT),
        "start_agent",
        json!({"harness": "opencode", "model": "a/b", "prompt": "fix it"}),
    );
    assert_eq!(r["isError"], Value::Null, "{r}");
    let answer = &r["structuredContent"];
    assert_eq!(answer["agent"], "opencode");
    assert_eq!(answer["status"], "unknown");
    assert!(answer["note"].as_str().unwrap().contains("read_terminal"));
    assert!(answer["dispatch"].is_string(), "{r}");
    let args = opencode::arguments(&seen);
    assert!(
        args.starts_with("--model\na/b\n--prompt\nfix it\n"),
        "{args}"
    );
    let terminals = f.client.list_terminals(None).unwrap();
    let started = terminals
        .iter()
        .find(|t| t.id == answer["terminal"].as_str().unwrap())
        .expect("the terminal is left open");
    assert_eq!(started.status, TerminalStatus::Running);
}
