//! Firing the schedules of agent scripts (#1597): at a due time the server reads the script again
//! and starts the fake `agent-scripts` runner (`Dirs::new`) as the process of a new terminal. No
//! test starts a real harness.

use poimen_core::trust::sha256_hex;

use super::scripts::SCRIPT;
use super::*;

/// Every hour on the hour, for the overlap and the limit.
const HOURLY: &str = "---\nformat: 1\ntools: [Read, Edit]\n\
                      triggers:\n  - schedule: \"0 * * * *\"\n    timezone: UTC\n---\n\
                      Tidy the notes in {dir}.\n";

impl Dirs {
    /// A git repository with the script `tidy.md` of `text`, trusted with the schedule consent;
    /// `triggers` goes to the user config. Its relative path.
    pub(super) fn tidy(&self, text: &str, triggers: Value) -> String {
        self.git();
        let path = self.script("tidy.md", text);
        self.trusting(&[(&path, text)], triggers);
        path
    }

    /// The argument lines of the runner's starts.
    pub(super) fn runner_log(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("runner.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub(super) fn hold(&self, on: bool) {
        let hold = self.root.join("hold");
        if on {
            std::fs::write(hold, "").unwrap();
        } else {
            std::fs::remove_file(hold).unwrap();
        }
    }

    fn exit_code(&self, code: u32) {
        std::fs::write(self.root.join("code"), code.to_string()).unwrap();
    }
}

/// A server with the script `path` of `text` registered at `BEFORE`.
fn registered<'a>(d: &'a Dirs, path: &str, text: &str) -> Env<'a> {
    let env = d.start();
    env.tick(BEFORE);
    env.register(path, text).unwrap();
    env
}

#[test]
fn a_due_script_runs_the_runner_triggered_in_a_new_space_with_only_its_terminal() {
    let d = Dirs::new();
    let path = d.tidy(SCRIPT, json!({}));
    let env = registered(&d, &path, SCRIPT);
    assert!(env.spaces().spaces.is_empty(), "nothing is due yet");

    env.tick(NINE);
    let info = env.finished(1);
    assert_eq!(info.runs[0].due_ms, NINE);
    assert_eq!(info.runs[0].exit_code, Some(0));
    assert_eq!(info.runs[0].outcome, ScheduleOutcome::Ok);
    assert_eq!(info.last.unwrap().outcome, ScheduleOutcome::Ok);
    assert_eq!(info.next_ms, Some(NINE + DAY));
    let file = format!("{}/{path}", d.repo());
    assert_eq!(
        d.runner_log(),
        [format!(
            "run {file} --expect-sha256={} --triggered --dir={}",
            sha256_hex(SCRIPT),
            d.repo()
        )]
    );
    // Only the run's terminal, named after the script, in a space of the root: no layout pane.
    let spaces = env.spaces();
    assert_eq!(spaces.spaces.len(), 1);
    assert_eq!(spaces.spaces[0].cwd, d.repo());
    assert_eq!(names(&spaces), ["tidy"]);
    let terminals = env.client.list_terminals(None).unwrap();
    assert_eq!(terminals.len(), 1, "{terminals:?}");
    assert_eq!(terminals[0].name, "tidy");
    // The ended terminal stays in its tab (#1305).
    assert!(env.has_tab(&info.runs[0].terminal_id));

    // Handled: neither the same time again nor a clock that went backwards starts it.
    env.tick(NINE);
    env.tick(NINE - MINUTE);
    env.tick(NINE);
    assert_eq!(env.only().runs.len(), 1);

    // The next day runs in the same space.
    env.tick(NINE + DAY);
    env.finished(2);
    assert_eq!(env.spaces().spaces.len(), 1);
    assert_eq!(d.runner_log().len(), 2);
}

#[test]
fn the_runners_exit_code_is_the_result_and_a_failure_is_an_alert() {
    let d = Dirs::new();
    let path = d.tidy(SCRIPT, json!({}));
    let env = registered(&d, &path, SCRIPT);
    d.exit_code(4);
    env.tick(NINE);
    let info = env.finished(1);
    assert_eq!(info.runs[0].exit_code, Some(4));
    assert_eq!(info.runs[0].outcome, ScheduleOutcome::Failed);
    let reason = "the run ended with an error or needs a decision (exit code 4)";
    assert_eq!(
        env.last_reason(),
        (ScheduleOutcome::Failed, Some(reason.to_owned()))
    );
    let alerts = env.alerts();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].key, format!("script|{}|{path}", d.repo()));
    assert_eq!(
        (alerts[0].dir.as_str(), alerts[0].mode.as_str()),
        (d.repo().as_str(), path.as_str())
    );
    assert_eq!(alerts[0].reason.as_deref(), Some(reason));
}

#[test]
fn a_changed_or_removed_script_is_read_again_at_the_due_time_and_skipped() {
    let d = Dirs::new();
    let path = d.tidy(SCRIPT, json!({}));
    let env = registered(&d, &path, SCRIPT);
    // The sweep before the due time reads the triggers of the trusted content.
    env.tick(NINE - MINUTE);
    std::fs::write(d.root.join("repo").join(&path), format!("{SCRIPT}More.\n")).unwrap();
    env.tick(NINE);
    assert_eq!(
        env.last_reason(),
        skipped("the script changed since it was registered; it waits for trust")
    );
    assert!(env.only().runs.is_empty());

    std::fs::remove_file(d.root.join("repo").join(&path)).unwrap();
    env.tick(NINE + DAY);
    assert_eq!(env.last_reason(), skipped("the script was removed"));

    // The trusted content again: it runs at the next due time.
    d.script("tidy.md", SCRIPT);
    env.tick(NINE + 2 * DAY);
    env.finished(1);
    assert_eq!(d.runner_log().len(), 1);
    let alerts = env.alerts();
    assert_eq!(alerts.len(), 2, "{alerts:?}");
}

#[test]
fn a_script_whose_trust_or_triggers_no_longer_hold_is_skipped() {
    let d = Dirs::new();
    let path = d.tidy(SCRIPT, json!({}));
    let env = registered(&d, &path, SCRIPT);
    env.tick(NINE - MINUTE);
    // Trusted for manual runs only now.
    d.config(
        json!([]),
        json!({"trustedScripts": {d.repo(): {path.clone(): sha256_hex(SCRIPT)}}}),
    );
    env.tick(NINE);
    assert_eq!(
        env.last_reason(),
        skipped("the script is trusted for manual runs only; its schedule waits for consent")
    );
    assert!(d.runner_log().is_empty());
}

#[test]
fn a_missed_due_time_runs_once_within_the_grace_time_and_is_skipped_beyond_it() {
    let d = Dirs::new();
    let path = d.tidy(SCRIPT, json!({}));
    {
        let env = registered(&d, &path, SCRIPT);
        // Not yet due: `BEFORE + MINUTE` is the due time itself, which would run it here.
        env.tick(NINE - 1);
    }
    // Three due times passed; only the newest, exactly 12 hours old, runs.
    d.at(NINE + 2 * DAY + 12 * HOUR);
    let env = d.start();
    let info = env.finished(1);
    assert_eq!(info.runs[0].due_ms, NINE + 2 * DAY);
    env.tick(NINE + 2 * DAY + 12 * HOUR + MINUTE);
    assert_eq!(env.only().runs.len(), 1);
    assert_eq!(d.runner_log().len(), 1);
    drop(env);

    d.at(NINE + 3 * DAY + 12 * HOUR + MINUTE);
    let env = d.start();
    env.tick(NINE + 3 * DAY + 12 * HOUR + MINUTE);
    assert_eq!(env.last_reason(), skipped("missed by more than 12 hours"));
    assert_eq!(env.only().runs.len(), 1);
    assert_eq!(d.runner_log().len(), 1);
}

#[test]
fn a_due_time_while_the_last_run_runs_is_skipped() {
    let d = Dirs::new();
    let path = d.tidy(HOURLY, json!({}));
    let env = registered(&d, &path, HOURLY);
    d.hold(true);
    env.tick(NINE);
    env.until(|s| s.runs.len() == 1);
    env.tick(NINE + HOUR);
    assert_eq!(env.last_reason(), skipped("the last run is still running"));
    d.hold(false);
    env.finished(1);
    env.tick(NINE + 2 * HOUR);
    env.finished(2);
    assert_eq!(d.runner_log().len(), 2);
}

#[test]
fn the_runs_per_day_limit_counts_triggered_starts() {
    let d = Dirs::new();
    let path = d.tidy(HOURLY, json!({"maxRunsPerDay": 1}));
    let env = registered(&d, &path, HOURLY);
    env.tick(NINE);
    env.finished(1);
    env.tick(NINE + HOUR);
    assert_eq!(
        env.last_reason(),
        skipped("the limit of runs per day is reached")
    );
    // A day after the first start the limit has room again.
    env.tick(NINE + DAY + HOUR);
    env.finished(2);
}

#[test]
fn due_times_in_a_pause_are_skipped_and_not_caught_up() {
    let d = Dirs::new();
    let path = d.tidy(SCRIPT, json!({"paused": true}));
    let env = registered(&d, &path, SCRIPT);
    env.tick(NINE);
    assert_eq!(env.last_reason(), skipped("paused"));
    d.trusting(&[(&path, SCRIPT)], json!({}));
    env.tick(NINE + HOUR);
    assert!(env.only().runs.is_empty());
    assert!(d.runner_log().is_empty());
    env.tick(NINE + DAY);
    env.finished(1);
}

#[test]
fn a_switched_off_script_does_not_run_and_catches_nothing_up_when_switched_on() {
    let d = Dirs::new();
    let off = json!({"disabledScripts": {d.repo(): [".agents/scripts/tidy.md"]}});
    let path = d.tidy(SCRIPT, off);
    let env = registered(&d, &path, SCRIPT);
    env.tick(NINE);
    let info = env.only();
    assert!(!info.enabled && info.last.is_none() && info.runs.is_empty());
    d.trusting(&[(&path, SCRIPT)], json!({}));
    env.tick(NINE + HOUR);
    let info = env.only();
    assert!(info.enabled && info.last.is_none() && info.runs.is_empty());
    assert!(d.runner_log().is_empty());
    env.tick(NINE + DAY);
    env.finished(1);
}

#[test]
fn a_run_starts_in_the_existing_space_of_the_root() {
    let d = Dirs::new();
    let path = d.tidy(SCRIPT, json!({}));
    let env = registered(&d, &path, SCRIPT);
    let created = env
        .client
        .request("space.create", json!({"name": "mine", "cwd": d.repo()}))
        .unwrap();
    let space_id = created["space"]["id"].as_str().unwrap().to_owned();
    env.tick(NINE);
    let info = env.finished(1);
    let spaces = env.spaces();
    assert_eq!(spaces.spaces.len(), 1);
    let terminal = env.terminal(&info.runs[0].terminal_id).unwrap();
    assert_eq!(terminal.space_id, space_id);
}

#[test]
fn a_gh_aw_schedule_runs_only_once_the_workflow_is_switched_on() {
    let d = Dirs::new();
    d.git();
    let text = "---\non:\n  schedule:\n    - cron: \"0 9 * * *\"\nengine: claude\n---\nTidy.\n";
    let path = d.workflow("triage.md", text);
    d.trusting(&[(&path, text)], json!({}));
    let env = registered(&d, &path, text);
    env.tick(NINE);
    let info = env.only();
    assert!(!info.enabled);
    assert_eq!((info.cron.as_str(), info.next_ms), ("0 9 * * *", None));
    assert!(info.runs.is_empty());

    d.trusting(
        &[(&path, text)],
        json!({"enabledWorkflows": {d.repo(): [path.clone()]}}),
    );
    env.tick(NINE + MINUTE);
    assert!(env.only().runs.is_empty(), "nothing is caught up");
    env.tick(NINE + DAY);
    env.finished(1);
    let file = format!("{}/{path}", d.repo());
    assert!(d.runner_log()[0].starts_with(&format!("run {file} ")));
    assert!(d.runner_log()[0].contains("--triggered"));
}

#[test]
fn a_gh_aw_schedule_that_reads_the_event_or_is_unknown_says_why() {
    let d = Dirs::new();
    d.git();
    let event =
        "---\non:\n  schedule: daily\nengine: claude\n---\nRead ${{ github.repository }}.\n";
    let unknown = "---\non:\n  schedule: every 5h\nengine: claude\n---\nTidy.\n";
    let event_path = d.workflow("event.md", event);
    let unknown_path = d.workflow("unknown.md", unknown);
    d.trusting(&[(&event_path, event), (&unknown_path, unknown)], json!({}));
    let env = registered(&d, &event_path, event);
    env.register(&unknown_path, unknown).unwrap();
    let reasons: Vec<String> = env
        .list()
        .schedules
        .into_iter()
        .filter_map(|s| s.reason)
        .collect();
    assert_eq!(reasons.len(), 2, "{reasons:?}");
    assert!(reasons[0].contains("github.*"), "{reasons:?}");
    assert!(reasons[1].contains("every 5h"), "{reasons:?}");
}
