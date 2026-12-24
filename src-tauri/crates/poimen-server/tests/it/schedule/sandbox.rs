//! The sandbox profile of triggered gh-aw runs (ADR 0044) with a fake engine.

use std::sync::Mutex;

use poimen_server::sandbox::{Profile, SandboxEngine, SandboxStart, Wrapped};
use serde_json::json;

use super::*;

/// Records the starts and leaves the command as it is, or refuses with `missing`.
#[derive(Default)]
pub(super) struct FakeSandbox {
    starts: Mutex<Vec<(Profile, Vec<String>)>>,
    missing: Mutex<Option<String>>,
}

impl SandboxEngine for FakeSandbox {
    fn wrap(&self, start: &SandboxStart<'_>) -> Result<Wrapped, String> {
        let mut starts = self.starts.lock().unwrap();
        starts.push((start.profile, start.argv.to_vec()));
        // What the entry of poimen's `srt` appends while the agent runs.
        let denials = start.denials.expect("a file for the refused hosts");
        std::fs::create_dir_all(denials.parent().unwrap()).unwrap();
        std::fs::write(denials, "{\"denied\":\"evil.test\",\"port\":443}\n").unwrap();
        match self.missing.lock().unwrap().clone() {
            Some(why) => Err(why),
            None => Ok(Wrapped {
                argv: start.argv.to_vec(),
                ..Wrapped::default()
            }),
        }
    }
}

const WORKFLOW: &str = "---\non:\n  schedule: daily\nengine: claude\n---\nLook around.\n";

/// The trusted, switched-on workflow with `profile` in `triggers.workflowSandbox`.
fn workflow(d: &Dirs, profile: Option<&str>) -> String {
    for args in [
        &["init", "-q"][..],
        &["remote", "add", "origin", "https://github.com/o/r.git"][..],
    ] {
        let status = crate::test_env::command("git", d.repo())
            .args(args)
            .current_dir(d.repo())
            .status();
        assert!(status.unwrap().success());
    }
    let path = d.workflow("daily.md", WORKFLOW);
    let mut triggers = json!({"enabledWorkflows": {d.repo(): [path]}});
    if let Some(profile) = profile {
        triggers["workflowSandbox"] = json!({d.repo(): {path.as_str(): profile}});
    }
    d.trusting(&[(&path, WORKFLOW)], triggers);
    path
}

/// Runs the workflow at its first due time.
fn run_once<'a>(d: &'a Dirs, path: &str) -> (Env<'a>, ScheduleInfo) {
    d.at(BEFORE);
    let env = d.start();
    env.register(path, WORKFLOW).unwrap();
    env.tick(BEFORE);
    let due = env.only().next_ms.expect("a next due time");
    env.tick(due);
    let info = env.finished(1);
    (env, info)
}

#[test]
fn a_triggered_workflow_runs_under_worktree_unless_the_user_lowers_it() {
    for (profile, asked) in [
        (None, Some(Profile::Worktree)),
        (Some("offline"), Some(Profile::Offline)),
        (Some("none"), None),
    ] {
        let d = Dirs::new();
        let path = workflow(&d, profile);
        let (_env, info) = run_once(&d, &path);
        assert_eq!(info.runs[0].outcome, ScheduleOutcome::Ok, "{profile:?}");
        let starts = d.sandbox.starts.lock().unwrap();
        let profiles: Vec<Profile> = starts.iter().map(|s| s.0).collect();
        assert_eq!(profiles, asked.into_iter().collect::<Vec<_>>());
        assert_eq!(d.runner_log().len(), 1);
    }
}

#[test]
fn a_workflow_whose_sandbox_is_not_available_says_so_and_does_not_run() {
    let d = Dirs::new();
    *d.sandbox.missing.lock().unwrap() = Some("srt: not found".into());
    let path = workflow(&d, None);
    let (env, info) = run_once(&d, &path);
    let run = &info.runs[0];
    assert_eq!(run.outcome, ScheduleOutcome::Failed);
    assert_eq!(run.exit_code, Some(126));
    // The terminal is 80 columns wide.
    let screen = env.screen(&run.terminal_id).replace(['\r', '\n'], "");
    let line = "poimen: not started: sandbox profile worktree: srt: not found";
    assert!(screen.contains(line), "{screen:?}");
    assert!(d.runner_log().is_empty(), "the agent did not start");
}

#[test]
fn the_stored_terminal_of_a_sandboxed_run_says_so() {
    let d = Dirs::new();
    d.hold(true);
    let path = workflow(&d, None);
    d.at(BEFORE);
    let env = d.start();
    env.register(&path, WORKFLOW).unwrap();
    env.tick(BEFORE);
    env.tick(env.only().next_ms.expect("a next due time"));
    env.until(|info| !info.runs.is_empty());
    let text = std::fs::read_to_string(d.root.join("state/server.json")).unwrap();
    let state: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(state["terminals"][0]["sandboxed"], true);
    d.hold(false);
    env.finished(1);
}

#[test]
fn a_refused_host_of_a_run_is_an_event_of_a_sandbox_run_that_ends_with_it() {
    let d = Dirs::new();
    let events = d.root.join("events");
    let path = workflow(&d, None);
    d.at(BEFORE);
    let env = d.start();
    env.register(&path, WORKFLOW).unwrap();
    env.tick(BEFORE);
    env.tick(env.only().next_ms.expect("a next due time"));
    env.finished(1);
    let text = std::iter::repeat_with(|| {
        std::thread::yield_now();
        (std::fs::read_dir(&events).into_iter().flatten().flatten())
            .filter(|f| f.file_name().to_string_lossy().starts_with("sandbox-"))
            .filter_map(|f| std::fs::read_to_string(f.path()).ok())
            .find(|text| text.contains("run.finished"))
    })
    .find_map(|text| text);
    let text = text.unwrap();
    assert!(
        text.contains("sandbox.denied") && text.contains("evil.test"),
        "{text}"
    );
}
