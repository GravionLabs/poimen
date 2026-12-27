//! The event triggers of gh-aw workflows (#2193) with the fake `gh` of `github.rs`.

use poimen_core::trust::sha256_hex;

use super::github::FakeGh;
use super::*;

const WORKFLOW: &str = "---\non:\n  slash_command: triage\nengine: claude\nsafe-outputs:\n  \
                        add-comment:\n---\nTriage: ${{ needs.activation.outputs.text }}\n";
const POLL: u64 = 5 * MINUTE;
const AT: &str = "2026-01-10T09:00:00Z";

impl FakeGh {
    /// The paths of the event polls of `o/r`; `boss` can write to it, everyone else only read.
    pub(super) fn other(&self, path: &str) -> Option<Value> {
        if let Some(pull) = self.pulls.lock().unwrap().get(path) {
            return Some(pull.clone());
        }
        // A pull request of `pr_watch.rs` without review comments or reviews of its own, and the
        // login of `gh`.
        if path.starts_with("repos/o/r/pulls/")
            && (path.contains("/comments?") || path.contains("/reviews?"))
        {
            return Some(json!([]));
        }
        if path == "user" {
            return Some(json!({"login": "me"}));
        }
        // A commit of `pr_watch.rs` without checks of its own.
        if path.starts_with("repos/o/r/commits/") {
            if path.ends_with("/check-runs?per_page=100") {
                return Some(json!({"total_count": 0, "check_runs": []}));
            }
            if path.ends_with("/status?per_page=100") {
                return Some(json!({"state": "pending", "statuses": []}));
            }
        }
        if path.starts_with("repos/o/r/issues?state=all&sort=created&direction=desc&") {
            return Some(json!(*self.issues.lock().unwrap()));
        }
        if path.starts_with("repos/o/r/issues/comments?sort=created&direction=desc&") {
            return Some(json!(*self.comments.lock().unwrap()));
        }
        if path == "repos/o/r/issues/7" {
            return Some(issue());
        }
        let login = path
            .strip_prefix("repos/o/r/collaborators/")?
            .strip_suffix("/permission")?;
        let role = if login == "boss" { "write" } else { "read" };
        Some(json!({"role_name": role, "permission": role}))
    }
}

fn issue() -> Value {
    json!({
        "number": 7, "title": "It breaks", "body": "details",
        "html_url": "https://github.com/o/r/issues/7", "created_at": AT,
        "user": {"login": "someone", "type": "User"},
    })
}

fn comment(id: u64, login: &str, body: &str) -> Value {
    json!({
        "id": id, "body": body, "created_at": AT, "user": {"login": login, "type": "User"},
        "issue_url": "https://api.github.com/repos/o/r/issues/7",
    })
}

impl Dirs {
    /// The repository with its GitHub remote and the consented workflow, switched on or not.
    fn workflow_on_github(&self, on: bool, text: &str) -> String {
        std::fs::create_dir_all(self.root.join("repo")).unwrap();
        for args in [
            &["init", "-q"][..],
            &["remote", "add", "origin", "https://github.com/o/r.git"][..],
        ] {
            let status = crate::test_env::command("git", &self.root)
                .args(args)
                .current_dir(self.root.join("repo"))
                .status()
                .unwrap();
            assert!(status.success());
        }
        let path = self.workflow("triage.md", text);
        let enabled = if on {
            json!({"enabledWorkflows": {self.repo(): [path]}})
        } else {
            json!({})
        };
        self.trusting(&[(&path, text)], enabled);
        path
    }
}

#[test]
fn a_command_of_a_writer_starts_one_triggered_run_with_the_event() {
    let d = Dirs::new();
    let path = d.workflow_on_github(true, WORKFLOW);
    d.gh.comments
        .lock()
        .unwrap()
        .push(comment(1, "boss", "/triage old"));
    d.at(NINE);
    let env = d.start();
    env.register(&path, WORKFLOW).unwrap();
    env.poll(NINE);
    env.poll(NINE + POLL);
    let info = env.bot();
    assert!(
        info.runs.is_empty(),
        "the first poll starts nothing: {info:?}"
    );
    assert_eq!(
        info.github.as_deref(),
        Some("when /triage is written on an issue or pull request")
    );
    assert_eq!(info.reason, None);

    // Someone without write access starts nothing.
    d.gh.comments
        .lock()
        .unwrap()
        .insert(0, comment(2, "guest", "/triage"));
    env.poll(NINE + 2 * POLL);
    let info = env.bot();
    assert!(info.runs.is_empty());
    assert_eq!(
        info.triggered_by.as_deref(),
        Some("/triage on issue #7 by guest: not run, guest has no write access")
    );

    d.gh.comments
        .lock()
        .unwrap()
        .insert(0, comment(3, "boss", "/triage now"));
    // The run stays while its event file is read.
    std::fs::write(d.root.join("hold"), "").unwrap();
    env.poll(NINE + 3 * POLL);
    env.until(|_| d.runner_log().len() == 1);
    let info = env.bot();
    assert_eq!(
        info.triggered_by.as_deref(),
        Some("/triage on issue #7 by boss")
    );
    let log = d.runner_log();
    assert_eq!(log.len(), 1);
    let start = format!(
        "script-run {}/{path} --expect-sha256={} --triggered --dir={} --event-file=",
        d.repo(),
        sha256_hex(WORKFLOW),
        d.repo()
    );
    let rest = log[0].strip_prefix(&start).expect(&log[0]);
    // The workflow has `safe-outputs`, so the run collects them under its own id (#2200).
    let (file, run) = rest.split_once(" --run=").expect(rest);
    assert!(!run.is_empty(), "{rest}");
    let event: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!(
        event,
        json!({"kind": "issue", "number": 7, "title": "", "body": "/triage now",
               "url": "https://github.com/o/r/issues/7", "repository": "o/r", "actor": "boss"})
    );

    // Nothing is left of the event once the run ended, whoever could remove it in between.
    std::fs::remove_file(d.root.join("hold")).unwrap();
    env.until(|_| env.bot().runs[0].outcome != ScheduleOutcome::Running);
    assert!(!Path::new(file).exists());

    // The same comment again is handled.
    env.poll(NINE + 4 * POLL);
    assert_eq!(env.bot().runs.len(), 1);
}

#[test]
fn a_workflow_that_is_off_is_not_polled() {
    let d = Dirs::new();
    let path = d.workflow_on_github(false, WORKFLOW);
    d.at(NINE);
    let env = d.start();
    env.register(&path, WORKFLOW).unwrap();
    env.poll(NINE);
    env.poll(NINE + POLL);
    assert!(d.gh.calls().is_empty());
    assert!(!env.bot().enabled);
}

const ON_ISSUES: &str = "---\non:\n  issues:\nengine: claude\n---\n\
                         Look at ${{ github.event.issue.number }}\n";

/// `assigner` assigned the writer `boss`; GitHub names the assignee as the `actor`.
fn assigned(id: u64, assigner: &str, kind: &str) -> Value {
    let boss = json!({"login": "boss", "type": "User"});
    json!({
        "id": id, "event": "assigned", "created_at": AT, "issue": issue(),
        "actor": boss, "assignee": boss, "assigner": {"login": assigner, "type": kind},
    })
}

#[test]
fn an_assignment_needs_the_write_access_of_who_assigned() {
    let d = Dirs::new();
    let path = d.workflow_on_github(true, ON_ISSUES);
    d.at(NINE);
    let env = d.start();
    env.register(&path, ON_ISSUES).unwrap();
    env.poll(NINE);

    d.gh.event(assigned(1, "guest", "User"));
    d.gh.event(assigned(2, "robot", "Bot"));
    env.poll(NINE + POLL);
    let info = env.bot();
    assert!(info.runs.is_empty(), "{info:?}");
    assert_eq!(
        info.triggered_by.as_deref(),
        Some("issue #7 assigned by guest: not run, guest has no write access")
    );

    d.gh.event(assigned(3, "boss", "User"));
    env.poll(NINE + 2 * POLL);
    assert_eq!(
        env.bot_ran(1).triggered_by.as_deref(),
        Some("issue #7 assigned by boss")
    );
}

#[test]
fn a_failed_access_check_starts_nothing_and_the_event_stays() {
    let d = Dirs::new();
    let path = d.workflow_on_github(true, WORKFLOW);
    d.at(NINE);
    let env = d.start();
    env.register(&path, WORKFLOW).unwrap();
    env.poll(NINE);
    d.gh.comments
        .lock()
        .unwrap()
        .push(comment(1, "boss", "/triage"));
    d.gh.break_path(Some("/permission"));
    env.poll(NINE + POLL);
    assert!(env.bot().runs.is_empty());

    d.gh.break_path(None);
    // Past the longer wait after a failure.
    env.poll(NINE + 6 * POLL);
    env.bot_ran(1);
    drop(env);

    // The handled position is kept over a restart.
    let env = d.start();
    env.poll(NINE + 12 * POLL);
    assert_eq!(env.bot().runs.len(), 1);
}

#[test]
fn a_command_behind_more_actors_than_one_poll_checks_waits_for_the_next() {
    let d = Dirs::new();
    let path = d.workflow_on_github(true, WORKFLOW);
    d.at(NINE);
    let env = d.start();
    env.register(&path, WORKFLOW).unwrap();
    env.poll(NINE);
    for id in 1..=10 {
        let guest = comment(id, &format!("guest{id}"), "/triage");
        d.gh.comments.lock().unwrap().insert(0, guest);
    }
    d.gh.comments
        .lock()
        .unwrap()
        .insert(0, comment(11, "boss", "/triage"));
    env.poll(NINE + POLL);
    assert!(env.bot().runs.is_empty());
    env.poll(NINE + 2 * POLL);
    env.bot_ran(1);
}

#[test]
fn an_unchanged_event_poll_is_conditional_and_a_new_issue_after_it_is_found() {
    let d = Dirs::new();
    let path = d.workflow_on_github(true, ON_ISSUES);
    d.gh.issues.lock().unwrap().push(issue());
    d.gh.event(assigned(1, "boss", "User"));
    d.at(NINE);
    let env = d.start();
    env.register(&path, ON_ISSUES).unwrap();
    env.poll(NINE);
    let first = d.gh.calls().len();

    env.poll(NINE + POLL);
    assert_eq!(d.gh.conditional_since(first).len(), first);
    assert!(env.bot().runs.is_empty());

    let mut new = issue();
    new["number"] = json!(8);
    new["user"]["login"] = json!("boss");
    d.gh.issues.lock().unwrap().insert(0, new);
    env.poll(NINE + 2 * POLL);
    env.bot_ran(1);
}
