use std::io;
use std::sync::Mutex;
use std::time::Duration;

use super::*;
use crate::github::Output;

const RUNS: &str = include_str!("../fixtures/gh-aw-runs/runs.json");
const AUDIT: &str = include_str!("../fixtures/gh-aw-runs/audit.json");
const AGENT_OUTPUT: &str = include_str!("../fixtures/gh-aw-runs/agent_output.json");

/// What `gh aw` does in a test.
#[derive(Clone, Copy, PartialEq)]
enum Aw {
    Installed,
    Staged,
    Missing,
    Broken,
}

struct Gh {
    aw: Aw,
    runs: String,
    calls: Mutex<Vec<String>>,
}

impl Gh {
    fn new(aw: Aw) -> Self {
        Self {
            aw,
            runs: RUNS.to_owned(),
            calls: Mutex::default(),
        }
    }

    fn audits(&self) -> usize {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|c| c.starts_with("aw audit")).count()
    }
}

impl Runner for &Gh {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        self.calls.lock().unwrap().push(args.join(" "));
        let ok = |stdout: String| Output {
            code: Some(0),
            stdout,
            stderr: String::new(),
        };
        let fail = |stderr: &str| Output {
            code: Some(1),
            stdout: String::new(),
            stderr: stderr.to_owned(),
        };
        if args[0] == "api" {
            return Ok(ok(format!("HTTP/2.0 200 OK\r\n\r\n{}", self.runs)));
        }
        Ok(match self.aw {
            Aw::Missing => fail("unknown command \"aw\" for \"gh\"\n"),
            Aw::Broken => fail("failed to download artifacts\n"),
            Aw::Installed | Aw::Staged => {
                let logs = Path::new(args.last().unwrap()).join("run-1");
                std::fs::create_dir_all(&logs)?;
                let staged = self.aw == Aw::Staged;
                std::fs::write(
                    logs.join("aw_info.json"),
                    format!("{{\"staged\":{staged}}}"),
                )?;
                std::fs::write(logs.join("agent_output.json"), AGENT_OUTPUT)?;
                let logs = serde_json::to_string(&logs.to_string_lossy()).unwrap();
                ok(AUDIT.replace("\"__LOGS__\"", &logs))
            }
        })
    }

    fn now(&self) -> Duration {
        Duration::from_secs(1_000_000)
    }
}

fn triage() -> Workflow {
    Workflow {
        name: "triage".into(),
        engine: Some("claude".into()),
    }
}

fn target() -> Target {
    Target {
        repo: Repo::github_com("o", "r"),
        root: "/src/r".into(),
        workflows: vec![triage()],
    }
}

fn run_poll(gh: &Gh, dir: &Path) -> CloudRuns {
    let client = Client::new(gh, dir.join("http"));
    poll(&client, &Details::new(dir.join("details")), &[target()])
}

#[test]
fn workflows_are_the_md_files_with_a_compiled_lock_file() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join(".github/workflows");
    std::fs::create_dir_all(&at).unwrap();
    for file in [
        "triage.md",
        "triage.lock.yml",
        "draft.md",
        "ci.yml",
        "old.lock.yml",
        "bad name.md",
        "bad name.lock.yml",
    ] {
        std::fs::write(at.join(file), "").unwrap();
    }
    assert_eq!(workflows(dir.path()), ["triage"]);
    assert!(workflows(&dir.path().join("none")).is_empty());
}

#[test]
fn the_run_list_maps_state_trigger_actor_start_and_duration() {
    let runs = parse_runs(RUNS, &triage()).unwrap();
    let running = &runs[0];
    assert_eq!(running.state, RunState::Running);
    assert_eq!(running.event, "issue_comment");
    assert_eq!(running.actor, "hubot");
    assert_eq!(running.engine.as_deref(), Some("claude"));
    assert_eq!(running.started_at, "2026-12-17T09:00:05Z");
    assert_eq!(running.duration_secs, None);
    assert_eq!(
        running.url,
        "https://github.com/o/r/actions/runs/50011559147"
    );
    assert_eq!(runs[1].state, RunState::Failure);
    assert_eq!(runs[1].duration_secs, Some(1012));
    assert_eq!(runs[2].state, RunState::Skipped);
}

#[test]
fn only_a_finished_run_that_ran_an_agent_is_audited() {
    let dir = tempfile::tempdir().unwrap();
    let gh = Gh::new(Aw::Installed);
    let found = run_poll(&gh, dir.path());

    let runs = &found.repos[0].runs;
    assert_eq!(found.repos[0].name, "o/r");
    assert_eq!(gh.audits(), 1);
    assert_eq!(runs[0].detail, None);
    assert_eq!(
        runs[1].detail,
        Some(RunDetail {
            tokens: Some(182_344),
            ai_credits: Some(4.25),
            created: vec![CreatedItem {
                kind: "create_issue".into(),
                url: "https://github.com/o/r/issues/7".into(),
                number: Some(7),
            }],
            staged: false,
            preview: None,
        })
    );
    assert_eq!(runs[2].detail, None);
    // The downloads of the audit are gone, its result stays.
    let downloads = dir.path().join("details/downloads");
    assert_eq!(std::fs::read_dir(downloads).unwrap().count(), 0);
}

#[test]
fn a_staged_run_carries_its_preview_text() {
    let dir = tempfile::tempdir().unwrap();
    let found = run_poll(&Gh::new(Aw::Staged), dir.path());
    let detail = found.repos[0].runs[1].detail.clone().unwrap();
    assert!(detail.staged);
    assert_eq!(
        detail.preview.as_deref(),
        Some(
            "create issue: Flaky test\nIt fails on Windows.\n\nadd comment\nLooks like a timeout."
        )
    );
}

#[test]
fn a_finished_run_is_read_once_also_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let gh = Gh::new(Aw::Installed);
    let client = Client::new(&gh, dir.path().join("http"));
    let details = Details::new(dir.path().join("details"));
    poll(&client, &details, &[target()]);
    poll(&client, &details, &[target()]);
    let restarted = Details::new(dir.path().join("details"));
    let found = poll(&client, &restarted, &[target()]);

    assert_eq!(gh.audits(), 1);
    assert!(found.repos[0].runs[1].detail.is_some());
}

#[test]
fn without_the_extension_the_runs_are_listed_and_it_is_said_once() {
    let dir = tempfile::tempdir().unwrap();
    let found = run_poll(&Gh::new(Aw::Missing), dir.path());
    assert!(found.extension_missing);
    assert_eq!(found.repos[0].error, None);
    assert_eq!(found.repos[0].runs.len(), 3);
    assert_eq!(found.repos[0].runs[1].detail, None);
}

#[test]
fn a_failing_audit_is_given_up_after_three_polls() {
    let dir = tempfile::tempdir().unwrap();
    let gh = Gh::new(Aw::Broken);
    let client = Client::new(&gh, dir.path().join("http"));
    let details = Details::new(dir.path().join("details"));
    for _ in 0..5 {
        let found = poll(&client, &details, &[target()]);
        assert!(!found.extension_missing);
    }
    assert_eq!(gh.audits(), 3);
}

#[test]
fn one_poll_audits_only_a_few_runs_the_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    let runs: Vec<String> = (1..=5)
        .map(|n| {
            format!(
                r#"{{"id":{n},"status":"completed","conclusion":"success","run_started_at":"2026-12-0{n}T00:00:00Z","html_url":"https://github.com/o/r/actions/runs/{n}"}}"#
            )
        })
        .collect();
    let mut gh = Gh::new(Aw::Installed);
    gh.runs = format!(r#"{{"workflow_runs":[{}]}}"#, runs.join(","));
    let found = run_poll(&gh, dir.path());

    let audited: Vec<u64> = found.repos[0]
        .runs
        .iter()
        .filter(|r| r.detail.is_some())
        .map(|r| r.id)
        .collect();
    assert_eq!(audited, [5, 4, 3]);
}

#[test]
fn a_file_outside_the_download_directory_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("aw_info.json"), "{\"staged\":true}").unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let logs = serde_json::to_string(&outside.to_string_lossy()).unwrap();
    let detail = parse_audit(&AUDIT.replace("\"__LOGS__\"", &logs), &out).unwrap();
    assert!(!detail.staged);
}
