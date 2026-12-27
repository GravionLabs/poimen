//! Script schedules of remote machines (#1359, ADR 0020 "Remote machines"): the local server
//! holds the schedule and hands each due time to one app (`schedule.due`, `schedule.claim`),
//! which reports the start and the end (`schedule.started`, `schedule.ended`). The apps here are
//! fake subscriptions of kind `app`; no machine is involved and nothing starts locally.

use poimen_client::protocol::{ClientInfo, ClientKind, ErrorCode, Event, ScheduleClaimed};
use poimen_client::{Client, ClientError};
use poimen_core::trust::sha256_hex;

use super::scripts::SCRIPT;
use super::*;

const MACHINE: &str = "box";
const ROOT: &str = "/srv/repo";
const PATH: &str = ".agents/scripts/tidy.md";

impl Dirs {
    /// The user config trusting `SCRIPT` on the machine with the schedule consent; `triggers` goes
    /// to the user config.
    pub(super) fn trusting_remote(&self, schedule: bool, triggers: Value) {
        let entry = if schedule {
            json!({"sha256": sha256_hex(SCRIPT), "schedule": true})
        } else {
            json!(sha256_hex(SCRIPT))
        };
        let trusted = json!({format!("{MACHINE}::{ROOT}"): {PATH: entry}});
        self.config(
            json!([]),
            json!({"trustedScripts": trusted, "triggers": triggers}),
        );
    }

    fn stored_remote(&self) -> Value {
        let text = std::fs::read_to_string(self.root.join("state/server.json")).unwrap();
        let state: Value = serde_json::from_str(&text).unwrap();
        state["script_schedules"][0].clone()
    }
}

/// A fake app: a subscription of kind `app` that keeps the `schedule.due` events.
pub(super) struct App {
    client: Client,
    due: Receiver<u64>,
}

impl App {
    pub(super) fn due_ms(&self) -> u64 {
        self.due.recv_timeout(LONG).expect("a schedule.due event")
    }

    pub(super) fn no_due(&self) {
        assert_eq!(self.due.try_recv().ok(), None, "no schedule.due expected");
    }

    pub(super) fn claim(&self, due_ms: u64) -> ScheduleClaimed {
        let params = json!({"machine": MACHINE, "root": ROOT, "path": PATH, "due_ms": due_ms});
        let result = self.client.request("schedule.claim", params).unwrap();
        serde_json::from_value(result).unwrap()
    }

    pub(super) fn started(&self, claim: &str, terminal_id: &str) -> Result<Value, ClientError> {
        let params = json!({"claim": claim, "terminal_id": terminal_id});
        self.client.request("schedule.started", params)
    }

    pub(super) fn ended(&self, claim: &str, exit_code: Option<u32>) -> Result<Value, ClientError> {
        let params = json!({"claim": claim, "exit_code": exit_code});
        self.client.request("schedule.ended", params)
    }
}

impl Env<'_> {
    pub(super) fn register_remote(&self, cron: &str) -> Result<Value, ClientError> {
        let params = json!({"root": ROOT, "path": PATH, "sha256": sha256_hex(SCRIPT),
            "machine": MACHINE, "triggers": [{"schedule": cron, "timezone": "UTC"}]});
        self.client.request("schedule.register", params)
    }

    /// Subscribes a fake app; waits until the server lists it.
    pub(super) fn app(&self) -> App {
        let client = Client::new(self.dirs.root.join("run/server.sock"));
        let info = ClientInfo {
            kind: ClientKind::App,
            pid: std::process::id(),
        };
        let stream = client.subscribe_as(Some(info)).unwrap();
        let (tx, due) = mpsc::channel();
        thread::spawn(move || {
            for event in stream {
                match event {
                    Ok(Event::ScheduleDue {
                        machine,
                        root,
                        path,
                        sha256,
                        due_ms,
                    }) => {
                        assert_eq!((machine.as_str(), root.as_str()), (MACHINE, ROOT));
                        assert_eq!((path.as_str(), sha256), (PATH, sha256_hex(SCRIPT)));
                        if tx.send(due_ms).is_err() {
                            return;
                        }
                    }
                    Ok(_) => {}
                    Err(_) => return,
                }
            }
        });
        App { client, due }
    }
}

/// A server with the machine's script registered at `BEFORE` with `cron`.
fn remote<'a>(d: &'a Dirs, cron: &str) -> Env<'a> {
    let env = d.start();
    env.tick(BEFORE);
    env.register_remote(cron).unwrap();
    env
}

fn code(answer: Result<Value, ClientError>) -> ErrorCode {
    match answer {
        Err(ClientError::Server { code, .. }) => code,
        other => panic!("expected an error, got {other:?}"),
    }
}

#[test]
fn a_due_time_goes_to_the_apps_and_only_the_first_claim_wins_and_is_persisted() {
    let d = Dirs::new();
    d.trusting_remote(true, json!({}));
    let env = remote(&d, "0 9 * * *");
    let (first, second) = (env.app(), env.app());
    let info = env.only();
    assert_eq!(info.machine.as_deref(), Some(MACHINE));
    assert_eq!(
        info.key,
        format!("script|{MACHINE}::{ROOT}|{PATH}|0 9 * * *|UTC")
    );
    assert_eq!((info.reason, info.next_ms), (None, Some(NINE)));
    assert_eq!(d.stored_remote()["machine"], json!(MACHINE));

    env.tick(NINE);
    assert_eq!(first.due_ms(), NINE);
    assert_eq!(second.due_ms(), NINE);
    assert_eq!(env.only().pending_ms, Some(NINE));
    assert_eq!(d.stored_remote()["pending_ms"], json!(NINE));

    let won = first.claim(NINE);
    assert!(won.claimed, "{won:?}");
    assert_eq!(won.sha256, Some(sha256_hex(SCRIPT)));
    let claim = won.claim.unwrap();
    // On disk before the app starts anything.
    let stored = d.stored_remote();
    assert_eq!(stored["claim"]["id"], json!(claim));
    assert_eq!(stored["claim"]["due_ms"], json!(NINE));
    assert!(stored.get("pending_ms").is_none());
    let lost = second.claim(NINE);
    assert!(!lost.claimed && lost.claim.is_none());
    assert_eq!(lost.reason.as_deref(), Some("another app claimed it"));
    // Nothing is sent again or started here.
    env.tick(NINE + 2 * MINUTE);
    first.no_due();
    assert!(env.spaces().spaces.is_empty());
    assert!(env.client.list_terminals(None).unwrap().is_empty());

    first.started(&claim, "t7").unwrap();
    let info = env.only();
    assert_eq!(info.runs.len(), 1);
    assert_eq!(info.runs[0].terminal_id, "t7");
    assert_eq!(info.runs[0].due_ms, NINE);
    assert_eq!(info.runs[0].outcome, ScheduleOutcome::Running);
    assert_eq!(info.last.unwrap().outcome, ScheduleOutcome::Running);

    first.ended(&claim, Some(0)).unwrap();
    let info = env.only();
    assert_eq!(info.runs[0].outcome, ScheduleOutcome::Ok);
    assert_eq!(info.runs[0].exit_code, Some(0));
    assert_eq!(info.last.unwrap().outcome, ScheduleOutcome::Ok);
    assert!(d.stored_remote().get("claim").is_none());
    // The claim is over: a report with it is refused.
    assert_eq!(code(first.ended(&claim, Some(0))), ErrorCode::NotFound);
}

#[test]
fn a_due_time_stays_pending_without_an_app_and_is_caught_up_once_on_the_next_claim() {
    let d = Dirs::new();
    d.trusting_remote(true, json!({}));
    let env = remote(&d, "0 * * * *");
    // No app: three due times pass, the newest stays pending.
    env.tick(NINE);
    env.tick(NINE + HOUR);
    env.tick(NINE + 2 * HOUR);
    let info = env.only();
    assert_eq!(info.pending_ms, Some(NINE + 2 * HOUR));
    assert!(info.last.is_none(), "a replaced due time is not a skip");
    assert!(env.alerts().is_empty());

    // An app that subscribes gets it at the next sweep.
    let app = env.app();
    env.tick(NINE + 2 * HOUR + MINUTE);
    assert_eq!(app.due_ms(), NINE + 2 * HOUR);
    assert_eq!(
        app.claim(NINE).reason.as_deref(),
        Some("the due time is not pending")
    );
    let won = app.claim(NINE + 2 * HOUR);
    assert!(won.claimed);
    let claim = won.claim.unwrap();
    app.started(&claim, "t1").unwrap();
    app.ended(&claim, Some(3)).unwrap();
    let info = env.only();
    assert_eq!(info.runs.len(), 1, "several missed due times give one run");
    assert_eq!(info.runs[0].due_ms, NINE + 2 * HOUR);
    let last = info.last.unwrap();
    assert_eq!(last.outcome, ScheduleOutcome::Failed);
    assert_eq!(last.reason.as_deref(), Some("the run failed (exit code 3)"));
    assert_eq!(info.pending_ms, None);

    // A pending due time is sent again after a minute.
    env.tick(NINE + 3 * HOUR);
    assert_eq!(app.due_ms(), NINE + 3 * HOUR);
    env.tick(NINE + 3 * HOUR + 30_000);
    app.no_due();
    env.tick(NINE + 3 * HOUR + MINUTE);
    assert_eq!(app.due_ms(), NINE + 3 * HOUR);
}

#[test]
fn a_pending_due_time_older_than_the_grace_time_is_skipped_and_recorded() {
    let d = Dirs::new();
    d.trusting_remote(true, json!({}));
    let env = remote(&d, "0 9 * * *");
    env.tick(NINE);
    assert_eq!(env.only().pending_ms, Some(NINE));

    // A claim after the grace time does not start it.
    d.at(NINE + 12 * HOUR + MINUTE);
    let app = env.app();
    let refused = app.claim(NINE);
    assert!(!refused.claimed);
    assert_eq!(
        refused.reason.as_deref(),
        Some("no app started it within 12 hours")
    );
    assert_eq!(
        env.last_reason(),
        skipped("no app started it within 12 hours")
    );
    assert_eq!(env.only().pending_ms, None);

    // Without any claim the sweep skips it once the grace time is over.
    env.tick(NINE + DAY);
    assert_eq!(env.only().pending_ms, Some(NINE + DAY));
    env.tick(NINE + DAY + 12 * HOUR + MINUTE);
    let info = env.only();
    assert_eq!(info.pending_ms, None);
    assert_eq!(
        (info.last.unwrap().reason.as_deref()),
        Some("no app started it within 12 hours")
    );
    assert!(info.runs.is_empty());
    let alerts = env.alerts();
    assert_eq!(alerts.len(), 1, "{alerts:?}");
    assert_eq!(alerts[0].count, 2);
    assert_eq!(alerts[0].key, format!("script|{MACHINE}::{ROOT}|{PATH}"));
}

#[test]
fn overlap_runs_per_day_pause_and_the_switch_hold_for_a_machines_script() {
    let d = Dirs::new();
    d.trusting_remote(true, json!({"maxRunsPerDay": 2}));
    let env = remote(&d, "0 * * * *");
    let app = env.app();
    env.tick(NINE);
    let claim = app.claim(app.due_ms()).claim.unwrap();
    // Claimed but not started: the next due time overlaps.
    env.tick(NINE + HOUR);
    assert_eq!(env.last_reason(), skipped("the last run is still running"));
    app.started(&claim, "t1").unwrap();
    assert_eq!(code(app.started(&claim, "t2")), ErrorCode::InvalidParams);
    env.tick(NINE + 2 * HOUR);
    assert_eq!(env.last_reason(), skipped("the last run is still running"));
    app.ended(&claim, Some(0)).unwrap();

    env.tick(NINE + 3 * HOUR);
    let claim = app.claim(app.due_ms()).claim.unwrap();
    // A run the app could not start ends the claim as failed.
    let params = json!({"claim": claim, "reason": "agent-scripts is not installed on box"});
    env.client.request("schedule.ended", params).unwrap();
    assert_eq!(
        env.last_reason(),
        (
            ScheduleOutcome::Failed,
            Some("agent-scripts is not installed on box".to_owned())
        )
    );
    // A run that did not start is no start; two starts in 24 hours reach the limit.
    env.tick(NINE + 4 * HOUR);
    let claim = app.claim(app.due_ms()).claim.unwrap();
    app.started(&claim, "t4").unwrap();
    app.ended(&claim, Some(0)).unwrap();
    env.tick(NINE + 5 * HOUR);
    assert_eq!(
        env.last_reason(),
        skipped("the limit of runs per day is reached")
    );
    assert_eq!(env.only().pending_ms, None);

    // The pause skips a due time and drops a pending one.
    d.trusting_remote(true, json!({"paused": true}));
    env.tick(NINE + DAY);
    assert_eq!(env.last_reason(), skipped("paused"));
    assert_eq!(env.only().pending_ms, None);

    // Switched off by `<machine>::<root>`: nothing is due, nothing caught up when switched on.
    let off = json!({"disabledScripts": {format!("{MACHINE}::{ROOT}"): [PATH]}});
    d.trusting_remote(true, off);
    env.tick(NINE + DAY + HOUR);
    let info = env.only();
    assert!(!info.enabled);
    assert_eq!((info.next_ms, info.pending_ms), (None, None));
    d.trusting_remote(true, json!({}));
    env.tick(NINE + DAY + HOUR + 30 * MINUTE);
    assert_eq!(env.only().pending_ms, None);
    while app.due.try_recv().is_ok() {}
    env.tick(NINE + DAY + 2 * HOUR);
    assert_eq!(app.due_ms(), NINE + DAY + 2 * HOUR);
}

#[test]
fn a_machines_script_without_the_schedule_consent_is_skipped_and_never_handed_out() {
    let d = Dirs::new();
    d.trusting_remote(false, json!({}));
    let env = remote(&d, "0 9 * * *");
    let app = env.app();
    let info = env.only();
    let waits = "the script is trusted for manual runs only; its schedule waits for consent";
    assert_eq!(info.reason.as_deref(), Some(waits));
    assert_eq!(info.next_ms, None);
    env.tick(NINE);
    assert_eq!(env.last_reason(), skipped(waits));
    app.no_due();
    // A local trust of the same root does not count for the machine.
    d.config(
        json!([]),
        json!({"trustedScripts": {ROOT: {PATH: {"sha256": sha256_hex(SCRIPT), "schedule": true}}}}),
    );
    assert_eq!(
        env.only().reason.as_deref(),
        Some("the script is not trusted with this content; it waits for trust")
    );
}

#[test]
fn a_registration_and_its_claim_survive_a_restart() {
    let d = Dirs::new();
    d.trusting_remote(true, json!({}));
    let claim = {
        let env = remote(&d, "0 9 * * *");
        env.tick(NINE);
        let app = env.app();
        let won = app.claim(NINE);
        app.started(won.claim.as_ref().unwrap(), "t3").unwrap();
        won.claim.unwrap()
    };
    let env = d.start();
    env.tick(NINE + HOUR);
    let info = env.only();
    assert_eq!(info.machine.as_deref(), Some(MACHINE));
    assert_eq!(info.runs[0].outcome, ScheduleOutcome::Running);
    // The run's terminal is on the machine: the local sweep does not end it.
    let app = env.app();
    app.ended(&claim, Some(0)).unwrap();
    assert_eq!(env.only().last.unwrap().outcome, ScheduleOutcome::Ok);
}

const LOST: &str = "the earlier run did not report its end";

fn lost() -> (ScheduleOutcome, Option<String>) {
    (ScheduleOutcome::Failed, Some(LOST.to_owned()))
}

#[test]
fn a_claim_that_is_12_hours_old_is_given_up_and_the_next_due_time_can_be_claimed() {
    for started in [false, true] {
        let d = Dirs::new();
        d.trusting_remote(true, json!({}));
        let env = remote(&d, "0 * * * *");
        let app = env.app();
        env.tick(NINE);
        let claim = app.claim(app.due_ms()).claim.unwrap();
        if started {
            app.started(&claim, "t1").unwrap();
        }
        // The clock went back: a claim from the future is young.
        d.at(NINE - HOUR);
        assert!(!app.claim(NINE).claimed);
        assert!(d.stored_remote().get("claim").is_some());
        // Claimed at NINE: one millisecond before the limit it blocks as before.
        env.tick(NINE + 12 * HOUR - 1);
        assert_eq!(env.last_reason(), skipped("the last run is still running"));
        assert!(d.stored_remote().get("claim").is_some());

        env.tick(NINE + 12 * HOUR);
        let stored = d.stored_remote();
        assert!(stored.get("claim").is_none(), "{stored}");
        assert_eq!(stored["last"]["reason"], json!(LOST));
        let info = env.only();
        assert_eq!(info.pending_ms, Some(NINE + 12 * HOUR));
        if started {
            assert_eq!(info.runs[0].outcome, ScheduleOutcome::Failed);
            assert_eq!(info.runs[0].ended_ms, Some(NINE + 12 * HOUR));
        } else {
            assert!(info.runs.is_empty());
        }
        let given_up = |env: &Env| {
            let alerts = env.alerts();
            alerts
                .iter()
                .filter(|a| a.reason.as_deref() == Some(LOST))
                .count()
        };
        assert_eq!(given_up(&env), 1);
        env.tick(NINE + 12 * HOUR + MINUTE);
        assert_eq!(given_up(&env), 1, "given up once");

        // Late reports of the lost claim change neither the result nor the newer claim.
        let newer = app.claim(NINE + 12 * HOUR).claim.unwrap();
        let before = d.stored_remote();
        assert_eq!(code(app.started(&claim, "t1")), ErrorCode::NotFound);
        assert_eq!(code(app.ended(&claim, Some(0))), ErrorCode::NotFound);
        assert_eq!(d.stored_remote(), before);
        app.started(&newer, "t2").unwrap();
        app.ended(&newer, Some(0)).unwrap();
        assert_eq!(env.only().last.unwrap().outcome, ScheduleOutcome::Ok);
    }
}

#[test]
fn a_late_report_before_the_sweep_saw_the_limit_is_refused_too() {
    let d = Dirs::new();
    d.trusting_remote(true, json!({}));
    let env = remote(&d, "0 9 * * *");
    env.tick(NINE);
    let app = env.app();
    let claim = app.claim(NINE).claim.unwrap();
    app.started(&claim, "t1").unwrap();
    d.at(NINE + 12 * HOUR);
    assert_eq!(code(app.ended(&claim, Some(0))), ErrorCode::NotFound);
    let stored = d.stored_remote();
    assert!(stored.get("claim").is_none(), "{stored}");
    assert_eq!(env.last_reason(), lost());
    assert_eq!(env.only().runs[0].outcome, ScheduleOutcome::Failed);
}

#[test]
fn a_claim_is_given_up_after_a_server_downtime_and_while_off_or_paused() {
    let off = json!({"disabledScripts": {format!("{MACHINE}::{ROOT}"): [PATH]}});
    for triggers in [json!({}), off, json!({"paused": true})] {
        let d = Dirs::new();
        d.trusting_remote(true, json!({}));
        {
            let env = remote(&d, "0 9 * * *");
            env.tick(NINE);
            assert!(env.app().claim(NINE).claimed);
        }
        d.trusting_remote(true, triggers);
        let env = d.start();
        env.tick(NINE + 13 * HOUR);
        assert!(d.stored_remote().get("claim").is_none());
        assert_eq!(env.last_reason(), lost());
    }
}

#[test]
fn a_remote_registration_needs_a_machine_its_triggers_and_valid_ones() {
    let d = Dirs::new();
    d.trusting_remote(true, json!({}));
    let env = d.start();
    let sha = sha256_hex(SCRIPT);
    let trigger = json!([{"schedule": "0 9 * * *", "timezone": "UTC"}]);
    let invalid = |params: Value| code(env.client.request("schedule.register", params));
    let base = json!({"root": ROOT, "path": PATH, "sha256": sha, "machine": MACHINE});
    assert_eq!(
        invalid(base.clone()),
        ErrorCode::InvalidParams,
        "no triggers"
    );
    let mut wrong = base.clone();
    wrong["triggers"] = json!([{"schedule": "61 * * * *", "timezone": "UTC"}]);
    assert_eq!(
        invalid(wrong),
        ErrorCode::InvalidParams,
        "an invalid trigger"
    );
    let mut blank = base.clone();
    blank["machine"] = json!(" ");
    blank["triggers"] = trigger.clone();
    assert_eq!(invalid(blank), ErrorCode::InvalidParams, "an empty machine");
    let local = json!({"root": d.repo(), "path": PATH, "sha256": sha, "triggers": trigger});
    assert_eq!(
        invalid(local),
        ErrorCode::InvalidParams,
        "triggers without machine"
    );
    let mut windows = base.clone();
    windows["root"] = json!("C:\\src\\repo");
    windows["triggers"] = trigger.clone();
    env.client.request("schedule.register", windows).unwrap();
    let mut posix = base.clone();
    posix["triggers"] = trigger.clone();
    env.client.request("schedule.register", posix).unwrap();
    assert_eq!(env.list().schedules.len(), 2);

    // The same root and path on another machine or locally are other registrations.
    let unregister = |machine: Option<&str>| {
        let params = json!({"root": ROOT, "path": PATH, "machine": machine});
        let result = env.client.request("schedule.unregister", params).unwrap();
        result["removed"].as_bool().unwrap()
    };
    assert!(!unregister(None));
    assert!(!unregister(Some("other")));
    assert!(unregister(Some(MACHINE)));
    let left = env.only();
    assert_eq!(left.root.as_deref(), Some("C:\\src\\repo"));
    let claim = json!({"machine": MACHINE, "root": ROOT, "path": PATH, "due_ms": NINE});
    assert_eq!(
        code(env.client.request("schedule.claim", claim)),
        ErrorCode::NotFound
    );
}

/// The server of the machine (#1599, ADR 0020 "Remote machines"): the app starts the triggered
/// run there as a terminal with the runner's argv, and that server keeps no schedule of it and
/// has no timer for scripts; even with the script's triggers in its own repository and the
/// consent in its own user config, a later due time starts nothing.
#[test]
fn the_machines_server_keeps_no_schedule_of_a_triggered_run_it_hosts() {
    let d = Dirs::new();
    let path = d.script("tidy.md", SCRIPT);
    let repo = d.repo();
    let trusted = json!({&repo: {&path: {"sha256": sha256_hex(SCRIPT), "schedule": true}}});
    d.config(json!([]), json!({"trustedScripts": trusted}));
    let env = d.start();
    env.tick(NINE);
    let space = env.client.create_space("repo", &repo).unwrap();
    let runner = d.root.join("runner").display().to_string();
    let argv = vec![
        runner,
        "run".into(),
        format!("{repo}/{path}"),
        format!("--expect-sha256={}", sha256_hex(SCRIPT)),
        "--triggered".into(),
        format!("--dir={repo}"),
    ];
    let terminal = env
        .client
        .create_terminal(&poimen_client::protocol::TerminalCreate {
            space_id: space.id,
            cwd: Some(repo.clone()),
            command: Some(argv),
            ..Default::default()
        })
        .unwrap();
    let deadline = Instant::now() + LONG;
    while env.terminal(&terminal.id).map(|t| t.status) != Some(TerminalStatus::Exited) {
        assert!(Instant::now() < deadline, "the run did not end");
        let _ = env.events.recv_timeout(Duration::from_millis(50));
    }
    // The next due times of the script's trigger pass on the machine.
    env.tick(NINE + DAY);
    env.tick(NINE + 2 * DAY);

    let log = std::fs::read_to_string(d.root.join("runner.log")).unwrap();
    assert_eq!(log.lines().count(), 1, "started once, by the app: {log}");
    assert!(log.contains("--triggered"));
    assert!(env.list().schedules.is_empty());
    let text = std::fs::read_to_string(d.root.join("state/server.json")).unwrap();
    let state: Value = serde_json::from_str(&text).unwrap();
    for key in ["schedules", "schedule_alerts", "script_schedules"] {
        assert!(state.get(key).is_none(), "{key} in server.json: {state}");
    }
}
