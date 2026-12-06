//! `start_agent` of opencode (#1518, #1382): it reports through its plugin, so the start waits
//! for its first report like Claude Code's and answers its status, not `unknown`.

use super::*;

#[path = "../support/opencode.rs"]
mod opencode;

#[test]
fn an_opencode_start_waits_for_its_report_and_keeps_running() {
    let f = fixture("opencode");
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
    assert_eq!(answer["status"], "idle");
    assert_eq!(answer["note"], Value::Null, "{r}");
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
