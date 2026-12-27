use super::*;
use crate::test_dir::TestDir;
use poimen_client::protocol::ScriptInfo;
use std::cell::RefCell;
use std::collections::BTreeMap;

const HASH: &str = "abc123";
const PATH: &str = ".agents/scripts/nightly.md";

/// The local server: answers claims as told and records every request.
#[derive(Default)]
struct Local {
    claim: RefCell<Option<ScheduleClaimed>>,
    /// The local server cannot be reached for `ended`.
    down: RefCell<bool>,
    /// The claim is not known any more.
    forgotten: RefCell<bool>,
    registered: Vec<(String, String)>,
    log: RefCell<Vec<String>>,
}

impl Local {
    fn claiming() -> Self {
        let local = Self::default();
        *local.claim.borrow_mut() = Some(ScheduleClaimed {
            claimed: true,
            claim: Some("c1".into()),
            sha256: Some(HASH.into()),
            reason: None,
        });
        local
    }

    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }

    fn known(&self) -> Result<(), ClientError> {
        if *self.forgotten.borrow() {
            return Err(ClientError::Server {
                code: ErrorCode::NotFound,
                message: "no such claim".into(),
            });
        }
        Ok(())
    }
}

fn unreachable() -> ClientError {
    ClientError::Connect(std::io::Error::from(std::io::ErrorKind::NotFound))
}

impl LocalServer for Local {
    fn claim(&self, c: &ScheduleClaim) -> Result<ScheduleClaimed, ClientError> {
        let log = format!("claim {} {} {} {}", c.machine, c.root, c.path, c.due_ms);
        self.log.borrow_mut().push(log);
        Ok(self.claim.borrow().clone().unwrap_or(ScheduleClaimed {
            reason: Some("another app claimed it".into()),
            ..ScheduleClaimed::default()
        }))
    }

    fn started(&self, s: &ScheduleStarted) -> Result<(), ClientError> {
        let log = format!("started {} {}", s.claim, s.terminal_id);
        self.log.borrow_mut().push(log);
        self.known()
    }

    fn ended(&self, e: &ScheduleEnded) -> Result<(), ClientError> {
        if *self.down.borrow() {
            return Err(unreachable());
        }
        let log = format!("ended {} {:?} {:?}", e.claim, e.exit_code, e.reason);
        self.log.borrow_mut().push(log);
        self.known()
    }

    fn registered(&self, _machine: &str) -> Result<Vec<(String, String)>, ClientError> {
        Ok(self.registered.clone())
    }

    fn register(&self, r: &ScheduleRegister) -> Result<(), ClientError> {
        let triggers: Vec<String> = (r.triggers.iter())
            .map(|t| format!("{} {}", t.schedule, t.timezone))
            .collect();
        let log = format!(
            "register {:?} {} {} {} {triggers:?}",
            r.machine, r.root, r.path, r.sha256
        );
        self.log.borrow_mut().push(log);
        Ok(())
    }

    fn unregister(&self, u: &ScheduleUnregister) -> Result<(), ClientError> {
        let log = format!("unregister {:?} {} {}", u.machine, u.root, u.path);
        self.log.borrow_mut().push(log);
        Ok(())
    }
}

/// The server of a machine: one script, terminals by id.
struct Machine {
    read: Result<ScriptReadResult, String>,
    terminals: RefCell<BTreeMap<String, RunState>>,
    started: RefCell<Vec<(String, String, Vec<String>)>>,
    /// `false`: the terminal cannot be created.
    can_start: bool,
}

fn script_read(sha256: &str, triggers: &str) -> ScriptReadResult {
    ScriptReadResult {
        root: "/srv/app".into(),
        frontmatter: format!("name: nightly\nharness: claude\n{triggers}"),
        prompt: "Check it.\n".into(),
        script: ScriptInfo {
            path: PATH.into(),
            file_name: "nightly.md".into(),
            name: "nightly".into(),
            description: None,
            harness: Some("claude".into()),
            triggers: if triggers.is_empty() {
                Vec::new()
            } else {
                vec!["schedule 0 3 * * * (UTC)".into()]
            },
            sha256: sha256.into(),
            errors: Vec::new(),
            inputs: Vec::new(),
            uses_file: false,
            uses_selection: false,
            gh_aw: false,
            notices: Vec::new(),
            needs_event: false,
        },
        runner: Some("/home/u/.local/bin/agent-scripts".into()),
    }
}

const TRIGGERS: &str = "triggers:\n  - schedule: \"0 3 * * *\"\n    timezone: UTC\n";

impl Machine {
    fn new() -> Self {
        Self {
            read: Ok(script_read(HASH, TRIGGERS)),
            terminals: RefCell::default(),
            started: RefCell::default(),
            can_start: true,
        }
    }

    fn set(&self, id: &str, state: RunState) {
        self.terminals.borrow_mut().insert(id.into(), state);
    }
}

impl MachineSide for Machine {
    fn space(&self, root: &str) -> Result<String, String> {
        Ok(format!("space of {root}"))
    }

    fn read(&self, _root: &str, _path: &str) -> Result<ScriptReadResult, String> {
        self.read.clone()
    }

    fn start(
        &self,
        space: &str,
        cwd: &str,
        _name: &str,
        argv: &[String],
    ) -> Result<String, String> {
        if !self.can_start {
            return Err("the machine refused the terminal".into());
        }
        let id = format!("t{}", self.started.borrow().len() + 1);
        let started = (space.to_owned(), cwd.to_owned(), argv.to_vec());
        self.started.borrow_mut().push(started);
        self.set(&id, RunState::Running);
        Ok(id)
    }

    fn state(&self, terminal_id: &str) -> Result<RunState, String> {
        Ok(*self
            .terminals
            .borrow()
            .get(terminal_id)
            .unwrap_or(&RunState::Gone))
    }
}

fn due() -> Due {
    Due {
        machine: "box".into(),
        root: "/srv/app".into(),
        path: PATH.into(),
        sha256: HASH.into(),
        due_ms: 1000,
    }
}

#[test]
fn a_due_time_is_claimed_started_on_the_machine_and_its_end_reported() {
    let (local, machine, runs) = (
        Local::claiming(),
        Machine::new(),
        RemoteSchedules::default(),
    );

    let outcome = runs.on_due(&local, Some(&machine), &due());

    assert_eq!(outcome, DueOutcome::Started("t1".into()));
    let started = machine.started.borrow().clone();
    assert_eq!(
        started,
        [(
            "space of /srv/app".to_owned(),
            "/srv/app".to_owned(),
            vec![
                "/home/u/.local/bin/agent-scripts".to_owned(),
                "run".into(),
                "/srv/app/.agents/scripts/nightly.md".into(),
                format!("--expect-sha256={HASH}"),
                "--triggered".into(),
                "--dir=/srv/app".into(),
            ]
        )]
    );
    // Another due time of the script is not claimed while this app follows a run of it.
    assert_eq!(
        runs.on_due(&local, Some(&machine), &due()),
        DueOutcome::Busy
    );
    // An exit of another terminal of the machine, or of the same id on another machine, is none.
    runs.on_exit(&local, "box", "t9", Some(0));
    runs.on_exit(&local, "other", "t1", Some(0));
    runs.on_exit(&local, "box", "t1", Some(3));

    assert_eq!(
        local.log(),
        [
            "claim box /srv/app .agents/scripts/nightly.md 1000",
            "started c1 t1",
            // Looked at again at the next due time.
            "started c1 t1",
            "ended c1 Some(3) None",
        ]
    );
    assert!(runs.runs().is_empty());
}

#[test]
fn nothing_is_claimed_for_a_machine_that_is_not_connected_or_a_refused_claim() {
    let local = Local::default();
    let runs = RemoteSchedules::default();
    assert_eq!(runs.on_due(&local, None, &due()), DueOutcome::NotConnected);
    assert!(local.log().is_empty());

    let machine = Machine::new();
    let outcome = runs.on_due(&local, Some(&machine), &due());
    assert_eq!(
        outcome,
        DueOutcome::NotClaimed("another app claimed it".into())
    );
    assert!(machine.started.borrow().is_empty());
}

#[test]
fn a_claimed_run_that_cannot_start_is_reported_as_ended_with_the_reason() {
    type Setup = fn(&mut Machine);
    let cases: [(Setup, &str); 3] = [
        (|m| m.can_start = false, "the machine refused the terminal"),
        (
            |m| m.read = Ok(script_read("other", TRIGGERS)),
            "the script on the machine is not the content that was trusted",
        ),
        (
            |m| {
                let mut read = script_read(HASH, TRIGGERS);
                read.runner = None;
                m.read = Ok(read);
            },
            "agent-scripts was not found on box",
        ),
    ];
    for (setup, reason) in cases {
        let (local, mut machine) = (Local::claiming(), Machine::new());
        setup(&mut machine);
        let runs = RemoteSchedules::default();

        let outcome = runs.on_due(&local, Some(&machine), &due());

        assert_eq!(outcome, DueOutcome::NotStarted(reason.into()));
        assert_eq!(local.log()[1], format!("ended c1 None Some({reason:?})"));
        assert!(runs.runs().is_empty());
    }
}

#[test]
fn a_failed_start_that_did_not_arrive_is_reported_again_also_after_a_restart() {
    let dir = TestDir::new("remote-schedules-failed");
    let file = dir.join("runs.json");
    let ended = "ended c1 None Some(\"the machine refused the terminal\")";
    let (local, mut machine) = (Local::claiming(), Machine::new());
    machine.can_start = false;
    *local.down.borrow_mut() = true;
    let runs = RemoteSchedules::with_file(file.clone());
    runs.on_due(&local, Some(&machine), &due());
    assert_eq!(runs.runs().len(), 1);
    // Still not reachable at the next due time: nothing new is claimed.
    assert_eq!(
        runs.on_due(&local, Some(&machine), &due()),
        DueOutcome::Busy
    );
    assert_eq!(local.log().len(), 1, "{:?}", local.log());

    // After a restart and the next connection of the machine.
    *local.down.borrow_mut() = false;
    let again = RemoteSchedules::with_file(file.clone());
    again.recover(&local, "box", &machine);
    assert_eq!(local.log()[1..], [ended]);
    assert!(RemoteSchedules::with_file(file).runs().is_empty());

    // At the next due time, also while the machine is not connected.
    *local.down.borrow_mut() = true;
    let runs = RemoteSchedules::default();
    runs.on_due(&local, Some(&machine), &due());
    *local.down.borrow_mut() = false;
    assert_eq!(runs.on_due(&local, None, &due()), DueOutcome::NotConnected);
    assert_eq!(local.log().last().unwrap(), ended);
    assert!(runs.runs().is_empty());

    // Delivered at the next due time: that one is claimed at once.
    *local.down.borrow_mut() = true;
    runs.on_due(&local, Some(&machine), &due());
    *local.down.borrow_mut() = false;
    machine.can_start = true;
    let outcome = runs.on_due(&local, Some(&machine), &due());
    assert_eq!(outcome, DueOutcome::Started("t1".into()));
}

#[test]
fn a_failed_start_is_reported_again_while_the_server_holds_its_claim() {
    let (local, mut machine) = (Local::claiming(), Machine::new());
    let runs = RemoteSchedules::default();
    runs.on_due(&local, Some(&machine), &due());
    machine.can_start = false;
    let other = Due {
        path: ".agents/scripts/weekly.md".into(),
        ..due()
    };
    *local.claim.borrow_mut() = Some(ScheduleClaimed {
        claimed: true,
        claim: Some("c2".into()),
        sha256: Some(HASH.into()),
        reason: None,
    });
    *local.down.borrow_mut() = true;
    runs.on_due(&local, Some(&machine), &other);
    *local.down.borrow_mut() = false;
    let before = local.log().len();

    // The server skips the due times of a claimed script without an event: no `on_due` follows.
    runs.retry_failed(&local);

    assert_eq!(
        local.log()[before..],
        ["ended c2 None Some(\"the machine refused the terminal\")"]
    );
    // The running run is left to its exit event and the next connection.
    assert_eq!(runs.runs().len(), 1);
    assert_eq!(runs.runs()[0].claim, "c1");
}

#[test]
fn a_run_whose_claim_was_given_up_is_not_followed_any_more() {
    let (local, machine) = (Local::claiming(), Machine::new());
    let runs = RemoteSchedules::default();
    runs.on_due(&local, Some(&machine), &due());
    *local.forgotten.borrow_mut() = true;

    // Still running on the machine: the report of its start says the claim is gone.
    runs.recover(&local, "box", &machine);

    assert!(runs.runs().is_empty());
}

#[test]
fn after_a_lost_connection_the_end_is_read_again_from_the_machine() {
    let (local, machine, runs) = (
        Local::claiming(),
        Machine::new(),
        RemoteSchedules::default(),
    );
    runs.on_due(&local, Some(&machine), &due());
    // The connection dropped: the exit event never came. Still running at the reconnect.
    runs.recover(&local, "box", &machine);
    assert_eq!(runs.runs().len(), 1);
    // A recovery of another machine reads nothing of this one.
    machine.set("t1", RunState::Exited(Some(0)));
    runs.recover(&local, "other", &machine);
    assert_eq!(runs.runs().len(), 1);

    runs.recover(&local, "box", &machine);

    assert_eq!(local.log().last().unwrap(), "ended c1 Some(0) None");
    assert!(runs.runs().is_empty());
}

#[test]
fn a_run_whose_terminal_is_gone_ends_without_an_exit_code() {
    let (local, machine, runs) = (
        Local::claiming(),
        Machine::new(),
        RemoteSchedules::default(),
    );
    runs.on_due(&local, Some(&machine), &due());
    machine.terminals.borrow_mut().clear();

    runs.recover(&local, "box", &machine);

    let reason = "the run's terminal is gone on the machine; its end is not known";
    assert_eq!(
        local.log().last().unwrap(),
        &format!("ended c1 None Some({reason:?})")
    );
    assert!(runs.runs().is_empty());
}

#[test]
fn an_end_the_local_server_did_not_take_is_kept_and_a_forgotten_claim_is_dropped() {
    let (local, machine, runs) = (
        Local::claiming(),
        Machine::new(),
        RemoteSchedules::default(),
    );
    runs.on_due(&local, Some(&machine), &due());
    *local.down.borrow_mut() = true;
    runs.on_exit(&local, "box", "t1", Some(1));
    assert_eq!(runs.runs().len(), 1, "kept for the next check");

    *local.down.borrow_mut() = false;
    machine.set("t1", RunState::Exited(Some(1)));
    runs.recover(&local, "box", &machine);
    assert!(runs.runs().is_empty());

    let forgetting = Local::claiming();
    let runs = RemoteSchedules::default();
    runs.on_due(&forgetting, Some(&machine), &due());
    *forgetting.forgotten.borrow_mut() = true;
    runs.on_exit(&forgetting, "box", "t2", None);
    assert!(runs.runs().is_empty());
}

#[test]
fn the_followed_runs_survive_a_restart_of_the_app_in_a_private_file() {
    let dir = TestDir::new("remote-schedules");
    let file = dir.join("cache").join("runs.json");
    let (local, machine) = (Local::claiming(), Machine::new());
    RemoteSchedules::with_file(file.clone()).on_due(&local, Some(&machine), &due());

    let again = RemoteSchedules::with_file(file.clone());
    assert_eq!(again.runs().len(), 1);
    assert_eq!(again.runs()[0].terminal_id, "t1");
    assert!(again.runs()[0].reported);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    machine.set("t1", RunState::Exited(Some(0)));
    again.recover(&local, "box", &machine);
    assert!(RemoteSchedules::with_file(file).runs().is_empty());
}

fn store(entry: serde_json::Value) -> TrustedScripts {
    poimen_core::script_trust::parse_trusted_scripts(
        &serde_json::json!({ "box::/srv/app": { PATH: entry } }),
    )
}

#[test]
fn a_consented_script_is_registered_with_the_machine_and_its_triggers() {
    let local = Local::default();
    let consented = store(serde_json::json!({"sha256": HASH, "schedule": true}));

    sync(&local, &consented, "box", &script_read(HASH, TRIGGERS)).unwrap();

    assert_eq!(
        local.log(),
        [format!(
            "register Some(\"box\") /srv/app {PATH} {HASH} [\"0 3 * * * UTC\"]"
        )]
    );
}

#[test]
fn a_github_trigger_of_a_machine_is_named_with_the_reason_and_never_registered() {
    let github = "  - github: o/r\n    event: ci_failed\n";
    let consented = store(serde_json::json!({"sha256": HASH, "schedule": true}));

    // Beside a schedule: only the schedule is registered.
    let both = script_read(HASH, &format!("{TRIGGERS}{github}"));
    let local = Local::default();
    sync(&local, &consented, "box", &both).unwrap();
    assert_eq!(
        local.log(),
        [format!(
            "register Some(\"box\") /srv/app {PATH} {HASH} [\"0 3 * * * UTC\"]"
        )]
    );
    let ask = schedule_ask_of(&both).unwrap();
    assert_eq!(
        ask.triggers[1].github.as_deref(),
        Some("when a workflow run of o/r fails")
    );
    assert_eq!(
        ask.triggers[1].error.as_deref(),
        Some("GitHub triggers do not run for a script on another machine")
    );

    // Alone: nothing is.
    let only = script_read(HASH, &format!("triggers:\n{github}"));
    let local = Local::default();
    sync(&local, &consented, "box", &only).unwrap();
    assert_eq!(
        local.log(),
        [format!("unregister Some(\"box\") /srv/app {PATH}")]
    );
}

#[test]
fn untrust_a_manual_trust_another_machine_or_a_changed_file_unregisters() {
    let unregister = format!("unregister Some(\"box\") /srv/app {PATH}");
    let cases = [
        // Untrusted.
        (store(serde_json::json!(null)), script_read(HASH, TRIGGERS)),
        // Trusted for manual runs only.
        (store(serde_json::json!(HASH)), script_read(HASH, TRIGGERS)),
        // The file changed on the machine.
        (
            store(serde_json::json!({"sha256": HASH, "schedule": true})),
            script_read("changed", TRIGGERS),
        ),
        // No triggers left.
        (
            store(serde_json::json!({"sha256": HASH, "schedule": true})),
            script_read(HASH, ""),
        ),
        // The consent of another machine.
        (
            poimen_core::script_trust::parse_trusted_scripts(&serde_json::json!(
                { "other::/srv/app": { PATH: {"sha256": HASH, "schedule": true} } }
            )),
            script_read(HASH, TRIGGERS),
        ),
    ];
    for (trusted, read) in cases {
        let local = Local::default();
        sync(&local, &trusted, "box", &read).unwrap();
        assert_eq!(local.log(), std::slice::from_ref(&unregister));
    }
}

#[test]
fn reconcile_reads_the_consented_and_the_registered_scripts_of_the_machine() {
    let local = Local {
        registered: vec![("/srv/app".into(), PATH.into())],
        ..Local::default()
    };
    let mut machine = Machine::new();
    machine.read = Ok(script_read("changed", TRIGGERS));
    let trusted = store(serde_json::json!({"sha256": HASH, "schedule": true}));

    reconcile(&local, &trusted, "box", &machine).unwrap();

    // Consented and registered: one read, and the changed file loses its registration.
    assert_eq!(
        local.log(),
        [format!("unregister Some(\"box\") /srv/app {PATH}")]
    );

    // A script that cannot be read keeps its registration and is reported.
    machine.read = Err("not a space".into());
    let local = Local::default();
    let error = reconcile(&local, &trusted, "box", &machine).unwrap_err();
    assert!(error.contains("not a space"), "{error}");
    assert!(local.log().is_empty());
}

#[test]
fn the_schedule_of_a_remote_script_is_shown_for_the_consent() {
    let ask = schedule_ask_of(&script_read(HASH, TRIGGERS)).expect("a schedule");
    assert_eq!(ask.triggers.len(), 1);
    assert_eq!(ask.triggers[0].cron, "0 3 * * *");
    assert!(schedule_ask_of(&script_read(HASH, "")).is_none());
}

#[test]
fn an_exit_event_gives_the_terminal_and_its_code() {
    let data = serde_json::json!({"terminal_id": "t1", "exit_code": 2});
    assert_eq!(exit_of(&data), Some(("t1".into(), Some(2))));
    let killed = serde_json::json!({"terminal_id": "t1", "exit_code": null});
    assert_eq!(exit_of(&killed), Some(("t1".into(), None)));
    assert_eq!(exit_of(&serde_json::json!({})), None);
}

#[test]
fn only_the_scripts_of_the_asked_machine_are_registered_ones() {
    let list: ScheduleList = serde_json::from_value(serde_json::json!({"schedules": [
        {"key":"a","kind":"script","cron":"0 3 * * *","timezone":"UTC","dir":"/r","mode":"p",
         "root":"/r","path":"a.md","enabled":true},
        {"key":"b","kind":"script","cron":"0 3 * * *","timezone":"UTC","dir":"/r","mode":"p",
         "root":"/r","path":"b.md","machine":"box","enabled":true},
        {"key":"c","kind":"script","cron":"0 4 * * *","timezone":"UTC","dir":"/r","mode":"p",
         "root":"/r","path":"b.md","machine":"box","enabled":true},
        {"key":"d","cron":"0 3 * * *","timezone":"UTC","dir":"/r","mode":"m","enabled":true}
    ]}))
    .unwrap();
    use crate::scripts::schedule::registered_scripts;
    assert_eq!(
        registered_scripts(list.clone(), None),
        [("/r".to_owned(), "a.md".to_owned())]
    );
    assert_eq!(
        registered_scripts(list, Some("box")),
        [("/r".to_owned(), "b.md".to_owned())]
    );
}

#[test]
fn a_scheduled_run_of_a_sandboxed_script_starts_under_its_profile() {
    let machine = Machine {
        read: Ok(script_read(HASH, &format!("{TRIGGERS}sandbox: worktree\n"))),
        ..Machine::new()
    };
    start(&machine, &due(), HASH).unwrap();
    let argv = machine.started.borrow()[0].2.join(" ");
    assert!(
        argv.contains("sandbox-run") && argv.contains("--triggered"),
        "{argv}"
    );
}
