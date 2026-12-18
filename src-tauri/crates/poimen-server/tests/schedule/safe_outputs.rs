//! The safe outputs of a scheduled gh-aw run (#2200): the scheduler starts the real
//! `poimen-server script-run --triggered`, whose fake `claude` calls a tool of the MCP server it
//! was given. No test starts a real harness.

use poimen_client::ClientError;
use poimen_client::protocol::{ErrorCode, SafeOutputRun};
use poimen_server::safe_outputs::EXPIRE_MS;

use super::*;

const WORKFLOW: &str = "---\non:\n  schedule:\n    - cron: \"0 9 * * *\"\nengine: claude\n\
                        safe-outputs:\n  create-issue:\n---\nFile it.\n";

/// A `claude` that keeps its argv and environment, and files one issue through the server of
/// `--mcp-config`.
const CLAUDE: &str = r#"#!/bin/sh
d=$(dirname "$0")
printf '%s\n' "$@" > "$d/argv"
env > "$d/env"
while [ $# -gt 0 ]; do [ "$1" = --mcp-config ] && config=$2; shift; done
value() { printf '%s' "$config" | grep -o -- "--$1=[^\"]*"; }
server=$(printf '%s' "$config" | sed 's/.*"command":"\([^"]*\)".*/\1/')
call='{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"create_issue","arguments":{"title":"T","body":"B"}}}'
printf '%s\n' "$call" | "$server" safe-outputs "$(value run)" "$(value dir)" "$(value socket)" > "$d/answer"
while [ -e "$d/hold" ]; do sleep 0.05; done
echo '{"result":"done","is_error":false,"permission_denials":[]}'
"#;

fn executable(path: &std::path::Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

fn runs(env: &Env<'_>) -> Vec<SafeOutputRun> {
    let value = env.client.request("scripts.safe_outputs_list", json!({}));
    serde_json::from_value(value.unwrap()).unwrap()
}

/// The scheduled `WORKFLOW` of `d`, its runner the real server binary with the fake `claude`.
fn scheduled(d: &Dirs) -> String {
    d.git();
    let path = d.workflow("triage.md", WORKFLOW);
    let workflows = json!({"enabledWorkflows": {d.repo(): [&path]}});
    d.trusting(&[(&path, WORKFLOW)], workflows);
    let bin = d.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    executable(&bin.join("claude"), CLAUDE);
    // The runner of the test becomes the real server binary, with the fake `claude` and a home of
    // its own.
    executable(
        &d.root.join("runner"),
        &format!(
            "#!/bin/sh\necho \"$*\" >> '{root}/runner.log'\n\
             PATH='{root}/bin':$PATH HOME='{root}/home' XDG_CONFIG_HOME='{root}/home/.config' \
             XDG_DATA_HOME='{root}/home/.local/share' exec '{server}' \"$@\"\n",
            root = d.root.display(),
            server = env!("CARGO_BIN_EXE_poimen-server"),
        ),
    );
    path
}

#[test]
fn a_preview_starts_to_age_when_the_terminal_of_its_run_is_closed() {
    let d = Dirs::new();
    let path = scheduled(&d);
    std::fs::write(d.root.join("bin/hold"), "").unwrap();
    let env = d.start();
    env.tick(BEFORE);
    env.register(&path, WORKFLOW).unwrap();
    env.tick(NINE);
    env.until(|_| runs(&env).first().is_some_and(|r| !r.items.is_empty()));
    let terminal = runs(&env).remove(0).terminal_id.unwrap();
    env.client
        .request("terminal.close", json!({"terminal_id": terminal}))
        .unwrap();
    // The first request after the close is later than the close.
    d.at(NINE + 5000);
    assert_eq!(runs(&env).remove(0).ended_ms, Some(NINE));
}

#[test]
fn a_scheduled_workflow_collects_its_safe_outputs_until_the_preview_expires() {
    let d = Dirs::new();
    let path = scheduled(&d);
    let bin = d.root.join("bin");
    let env = d.start();
    env.tick(BEFORE);
    env.register(&path, WORKFLOW).unwrap();

    env.tick(NINE);
    let info = env.finished(1);
    assert_eq!(info.runs[0].outcome, ScheduleOutcome::Ok, "{info:?}");
    let log = d.runner_log();
    assert!(log[0].starts_with("script-run "), "{log:?}");
    assert!(log[0].contains(" --triggered "), "{log:?}");
    let argv = std::fs::read_to_string(bin.join("argv")).unwrap();
    assert!(!argv.contains("--safe-mode"), "{argv}");
    assert!(argv.contains("--restricted\n"), "{argv}");
    let environment = std::fs::read_to_string(bin.join("env")).unwrap();
    assert!(environment.contains("CLAUDE_CODE_DISABLE_CLAUDE_MDS=1"));

    let run = runs(&env).remove(0);
    assert!(run.triggered && !run.expired, "{run:?}");
    assert_eq!(run.dir.as_deref(), Some(d.repo().as_str()));
    assert_eq!(run.ended_ms, Some(NINE));
    assert_eq!(run.items.len(), 1, "{run:?}");
    assert_eq!(run.items[0].title.as_deref(), Some("T"));

    d.at(NINE + EXPIRE_MS);
    let expired = runs(&env).remove(0);
    assert!(expired.expired && expired.items.is_empty(), "{expired:?}");
    let params = json!({"run": run.run, "item": 1, "done": true});
    match env.client.request("scripts.safe_output_resolve", params) {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::Conflict),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_preview_survives_a_restart_and_a_damaged_one_is_lost() {
    let d = Dirs::new();
    let path = scheduled(&d);
    let env = d.start();
    env.tick(BEFORE);
    env.register(&path, WORKFLOW).unwrap();
    env.tick(NINE);
    env.finished(1);
    let before = runs(&env);
    assert_eq!(before[0].ended_ms, Some(NINE));
    assert_eq!(before[0].items.len(), 1);
    drop(env);

    d.at(NINE + 60_000);
    let env = d.start();
    assert_eq!(runs(&env), before);
    drop(env);

    let file = d.root.join("state/safe-outputs").join(&before[0].run);
    std::fs::write(file.with_extension("json"), "{").unwrap();
    let env = d.start();
    let lost = runs(&env).remove(0);
    assert!(lost.lost && lost.items.is_empty(), "{lost:?}");
    let params = json!({"run": lost.run, "item": 1, "done": true});
    match env.client.request("scripts.safe_output_resolve", params) {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::Conflict),
        other => panic!("{other:?}"),
    }
}
