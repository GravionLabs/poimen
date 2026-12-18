//! Registered schedules of agent scripts (#1096): `schedule.register`, `schedule.unregister`, the
//! registrations in `server.json` and `schedule.list` with kind `script` and the reasons a script
//! cannot be scheduled. The firing is in `script_runs.rs` (#1597).

use poimen_client::ClientError;
use poimen_client::protocol::{ErrorCode, ScheduleKind, ScheduleUnregistered};
use poimen_core::trust::sha256_hex;

use super::*;

pub(super) const SCRIPT: &str = "---\nformat: 1\ntools: [Read, Edit]\n\
                      triggers:\n  - schedule: \"0 9 * * *\"\n    timezone: UTC\n---\n\
                      Tidy the notes in {dir}.\n";

impl Dirs {
    /// Writes the script `name` below `.agents/scripts` of the repository; its relative path.
    pub(super) fn script(&self, name: &str, text: &str) -> String {
        let scripts = self.root.join("repo/.agents/scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join(name), text).unwrap();
        format!(".agents/scripts/{name}")
    }

    /// Writes the gh-aw workflow `name` of the repository; its relative path.
    pub(super) fn workflow(&self, name: &str, text: &str) -> String {
        let workflows = self.root.join("repo/.github/workflows");
        std::fs::create_dir_all(&workflows).unwrap();
        std::fs::write(workflows.join(name), text).unwrap();
        format!(".github/workflows/{name}")
    }

    /// Makes the repository a git checkout (the server only looks for `.git`).
    pub(super) fn git(&self) {
        std::fs::create_dir_all(self.root.join("repo/.git")).unwrap();
    }

    /// The user config with the scripts `trusted` (path and content) with the schedule consent
    /// and `triggers`.
    pub(super) fn trusting(&self, trusted: &[(&str, &str)], triggers: Value) {
        let files: serde_json::Map<String, Value> = trusted
            .iter()
            .map(|(path, text)| {
                let entry = json!({"sha256": sha256_hex(text), "schedule": true});
                ((*path).to_owned(), entry)
            })
            .collect();
        self.config(
            json!([]),
            json!({"trustedScripts": {self.repo(): files}, "triggers": triggers}),
        );
    }

    pub(super) fn state(&self) -> Value {
        let text = std::fs::read_to_string(self.root.join("state/server.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }
}

impl Env<'_> {
    pub(super) fn register(&self, path: &str, text: &str) -> Result<Value, ClientError> {
        let params = json!({"root": self.dirs.repo(), "path": path, "sha256": sha256_hex(text)});
        self.client.request("schedule.register", params)
    }

    fn unregister(&self, path: &str) -> bool {
        let params = json!({"root": self.dirs.repo(), "path": path});
        let result = self.client.request("schedule.unregister", params).unwrap();
        serde_json::from_value::<ScheduleUnregistered>(result)
            .unwrap()
            .removed
    }

    /// The reason of the only schedule.
    fn reason(&self) -> Option<String> {
        self.only().reason
    }
}

fn invalid_params(answer: Result<Value, ClientError>) -> String {
    match answer {
        Err(ClientError::Server {
            code: ErrorCode::InvalidParams,
            message,
        }) => message,
        other => panic!("expected invalid_params, got {other:?}"),
    }
}

#[test]
fn a_registered_script_is_listed_with_kind_script_and_unregistering_removes_it() {
    let dirs = Dirs::new();
    dirs.git();
    let path = dirs.script("tidy.md", SCRIPT);
    dirs.trusting(&[(&path, SCRIPT)], json!({}));
    let env = dirs.start();
    assert!(env.list().schedules.is_empty());

    env.register(&path, SCRIPT).unwrap();
    let s = env.only();
    assert_eq!(s.kind, ScheduleKind::Script);
    assert_eq!(s.root.as_deref(), Some(dirs.repo().as_str()));
    assert_eq!(s.path.as_deref(), Some(path.as_str()));
    assert_eq!((s.cron.as_str(), s.timezone.as_str()), ("0 9 * * *", "UTC"));
    assert_eq!(
        s.key,
        format!("script|{}|{path}|0 9 * * *|UTC", dirs.repo())
    );
    assert!(s.enabled);
    assert_eq!(s.reason, None);
    assert_eq!(s.next_ms, Some(NINE));
    assert!(s.runs.is_empty() && s.last.is_none());
    // A new registration counts from the time it was made.
    let stored = &dirs.state()["script_schedules"][0];
    assert_eq!(stored["handled_ms"], json!(BEFORE));
    assert_eq!(stored["sha256"], json!(sha256_hex(SCRIPT)));

    // The due time is handled; registering again with the same hash does not move the handled
    // time back to the registration, so nothing runs twice.
    env.tick(NINE + MINUTE);
    env.finished(1);
    env.register(&path, SCRIPT).unwrap();
    assert_eq!(
        dirs.state()["script_schedules"][0]["handled_ms"],
        json!(NINE)
    );
    assert_eq!(env.only().next_ms, Some(NINE + DAY));
    env.tick(NINE + 2 * MINUTE);
    assert_eq!(env.only().runs.len(), 1);

    assert!(env.unregister(&path));
    assert!(env.list().schedules.is_empty());
    assert!(dirs.state().get("script_schedules").is_none());
    assert!(!env.unregister(&path));
}

#[test]
fn registrations_survive_a_restart_without_an_open_space() {
    let dirs = Dirs::new();
    dirs.git();
    let path = dirs.script("tidy.md", SCRIPT);
    dirs.trusting(&[(&path, SCRIPT)], json!({}));
    {
        let env = dirs.start();
        env.register(&path, SCRIPT).unwrap();
        assert!(env.client.list_spaces().unwrap().is_empty());
    }
    // The registration of 08:59 is still there after the restart, so 09:00 is caught up.
    dirs.at(NINE + HOUR);
    let env = dirs.start();
    let s = env.finished(1);
    assert_eq!(s.path.as_deref(), Some(path.as_str()));
    assert_eq!(s.runs[0].due_ms, NINE);
    assert_eq!(s.next_ms, Some(NINE + DAY));
}

#[test]
fn a_script_that_cannot_be_scheduled_is_listed_with_the_reason() {
    let dirs = Dirs::new();
    dirs.git();
    let with = |extra: &str, prompt: &str| {
        SCRIPT
            .replace("tools:", &format!("{extra}tools:"))
            .replace("Tidy the notes in {dir}.", prompt)
    };
    let cases = [
        (
            with("inputs:\n  topic: {}\n", "About {topic}."),
            "the input topic is required and has no default; nobody gives it to a scheduled run",
        ),
        (
            with("", "Tidy {file}."),
            "the script uses {file}; a scheduled run has no file",
        ),
        (
            with("", "Tidy {selection}."),
            "the script uses {selection}; a scheduled run has no selection",
        ),
        (
            with("harness: copilot\n", "Tidy."),
            "the runner refuses a triggered run with the harness copilot",
        ),
    ];
    for (i, (text, reason)) in cases.iter().enumerate() {
        let path = dirs.script(&format!("s{i}.md"), text);
        dirs.trusting(&[(&path, text)], json!({}));
        let env = dirs.start();
        env.register(&path, text).unwrap();
        let s = env.only();
        assert_eq!(s.reason.as_deref(), Some(*reason), "{text}");
        assert_eq!(s.next_ms, None);
        assert_eq!(s.cron, "0 9 * * *");
        assert!(env.unregister(&path));
    }

    // A required input with a default is given.
    let text = with("inputs:\n  topic:\n    default: all\n", "About {topic}.");
    let path = dirs.script("given.md", &text);
    dirs.trusting(&[(&path, &text)], json!({}));
    let env = dirs.start();
    env.register(&path, &text).unwrap();
    assert_eq!(env.reason(), None);
}

#[test]
fn a_changed_untrusted_or_triggerless_script_and_a_user_script_wait_with_a_reason() {
    let dirs = Dirs::new();
    let path = dirs.script("tidy.md", SCRIPT);
    dirs.trusting(&[(&path, SCRIPT)], json!({}));
    let env = dirs.start();
    env.register(&path, SCRIPT).unwrap();
    // No `.git`: the scripts directory of the user, not a repository.
    assert_eq!(
        env.reason().as_deref(),
        Some("a user script has no repository; its schedule is not run in this version")
    );
    assert_eq!(env.only().key, format!("script|{}|{path}", dirs.repo()));

    dirs.git();
    assert_eq!(env.reason(), None);
    std::fs::write(
        dirs.root.join("repo").join(&path),
        format!("{SCRIPT}More.\n"),
    )
    .unwrap();
    assert_eq!(
        env.reason().as_deref(),
        Some("the script changed since it was registered; it waits for trust")
    );
    dirs.script("tidy.md", SCRIPT);
    // A plain hash is a trust for manual runs only (#1357).
    dirs.config(
        json!([]),
        json!({"trustedScripts": {dirs.repo(): {path.clone(): sha256_hex(SCRIPT)}}}),
    );
    assert_eq!(
        env.reason().as_deref(),
        Some("the script is trusted for manual runs only; its schedule waits for consent")
    );
    dirs.trusting(&[], json!({}));
    assert_eq!(
        env.reason().as_deref(),
        Some("the script is not trusted with this content; it waits for trust")
    );

    let bare = SCRIPT.replace(
        "triggers:\n  - schedule: \"0 9 * * *\"\n    timezone: UTC\n",
        "",
    );
    let other = dirs.script("bare.md", &bare);
    dirs.trusting(&[(&other, &bare)], json!({}));
    assert!(env.unregister(&path));
    env.register(&other, &bare).unwrap();
    assert_eq!(env.reason().as_deref(), Some("the script has no triggers"));

    let wrong = SCRIPT.replace("timezone: UTC", "timezone: Mars/Olympus");
    let third = dirs.script("wrong.md", &wrong);
    dirs.trusting(&[(&third, &wrong)], json!({}));
    assert!(env.unregister(&other));
    env.register(&third, &wrong).unwrap();
    assert_eq!(
        env.reason().as_deref(),
        Some("triggers[0]: unknown time zone \"Mars/Olympus\"")
    );
}

#[test]
fn a_disabled_script_lists_as_not_enabled_and_the_pause_hides_the_next_run() {
    let dirs = Dirs::new();
    dirs.git();
    let path = dirs.script("tidy.md", SCRIPT);
    dirs.trusting(
        &[(&path, SCRIPT)],
        json!({"disabledScripts": {dirs.repo(): [path.clone()]}}),
    );
    let env = dirs.start();
    env.register(&path, SCRIPT).unwrap();
    let s = env.only();
    assert!(!s.enabled);
    assert_eq!((s.next_ms, s.reason), (None, None));

    dirs.trusting(&[(&path, SCRIPT)], json!({"paused": true}));
    let list = env.list();
    assert!(list.paused);
    assert!(list.schedules[0].enabled);
    assert_eq!(list.schedules[0].next_ms, None);
}

#[test]
fn a_registration_needs_an_absolute_root_a_path_below_it_and_a_sha256() {
    let dirs = Dirs::new();
    dirs.config(json!([]), json!({}));
    let env = dirs.start();
    let hash = sha256_hex(SCRIPT);
    let register = |root: &str, path: &str, sha256: &str| {
        let params = json!({"root": root, "path": path, "sha256": sha256});
        env.client.request("schedule.register", params)
    };
    let repo = dirs.repo();
    assert_eq!(
        invalid_params(register("repo", "a.md", &hash)),
        "root must be an absolute directory"
    );
    for path in ["../a.md", "/etc/a.md", "", "a/../../b.md"] {
        assert_eq!(
            invalid_params(register(&repo, path, &hash)),
            "path must be a file below root, relative to it",
            "{path}"
        );
    }
    assert_eq!(
        invalid_params(register(&repo, "a.md", "abc")),
        "sha256 must be 64 hexadecimal digits"
    );
    let missing = env
        .client
        .request("schedule.unregister", json!({"root": repo}));
    assert!(matches!(
        missing,
        Err(ClientError::Server {
            code: ErrorCode::InvalidParams,
            ..
        })
    ));
    assert!(env.list().schedules.is_empty());
}

#[test]
fn neither_a_project_file_nor_a_script_sets_or_raises_the_limits() {
    let dirs = Dirs::new();
    dirs.git();
    // The script and the project file of the repository both try to lift the pause and the limit.
    let text = SCRIPT.replace(
        "    timezone: UTC\n",
        "    timezone: UTC\n    paused: false\n    maxRunsPerDay: 96\n",
    );
    let path = dirs.script("tidy.md", &text);
    let project = dirs.root.join("repo/.poimen");
    std::fs::create_dir_all(&project).unwrap();
    let lifted = json!({"triggers": {"paused": false, "maxRunsPerDay": 96, "disabledScripts": {}}});
    std::fs::write(project.join("config.json"), lifted.to_string()).unwrap();
    dirs.trusting(
        &[(&path, &text)],
        json!({"paused": true, "disabledScripts": {dirs.repo(): [path.clone()]}}),
    );
    let env = dirs.start();
    env.register(&path, &text).unwrap();
    let list = env.list();
    assert!(list.paused, "only the user config pauses");
    assert!(!list.schedules[0].enabled, "only the user config switches");
    assert_eq!(list.schedules[0].next_ms, None);
    assert_eq!(list.schedules[0].reason, None);

    // `triggers.*` of the user config alone counts: without its pause and switch the script runs.
    dirs.trusting(&[(&path, &text)], json!({}));
    assert!(!env.list().paused);
    assert_eq!(env.only().next_ms, Some(NINE));
}

#[test]
fn github_triggers_are_listed_with_a_reason_and_the_schedule_of_the_script_fires_as_before() {
    let dirs = Dirs::new();
    dirs.git();
    let text = SCRIPT.replace(
        "triggers:\n",
        "triggers:\n  - github: owner/repo\n    event: issue_labeled\n    label: bot\n  \
         - github: owner/repo\n    event: ci_failed\n",
    );
    let path = dirs.script("bot.md", &text);
    dirs.trusting(&[(&path, &text)], json!({}));
    let env = dirs.start();
    env.tick(BEFORE);
    env.register(&path, &text).unwrap();

    let rows = env.list().schedules;
    let shown: Vec<_> = rows
        .iter()
        .map(|s| (s.cron.as_str(), s.github.as_deref(), s.reason.as_deref()))
        .collect();
    let labeled = "when a label bot is added to an issue of owner/repo";
    let failed = "when a workflow run of owner/repo fails";
    let no_bot = Some("GitHub triggers are for bots only");
    assert_eq!(
        shown,
        [
            ("", Some(labeled), no_bot),
            ("", Some(failed), no_bot),
            ("0 9 * * *", None, None),
        ]
    );
    assert_ne!(rows[0].key, rows[1].key);
    assert_eq!((rows[0].next_ms, rows[2].next_ms), (None, Some(NINE)));

    std::fs::write(dirs.root.join("repo/SOUL.md"), "A bot.\n").unwrap();
    let reasons: Vec<_> = (env.list().schedules.into_iter())
        .map(|s| s.reason)
        .collect();
    assert_eq!(reasons, [None, None, None]);

    // Without an event only the schedule starts a run.
    env.tick(NINE);
    let deadline = Instant::now() + LONG;
    let last = loop {
        let last = env.list().schedules.remove(2).last;
        match last {
            Some(last) if last.outcome != ScheduleOutcome::Running => break last,
            last => assert!(Instant::now() < deadline, "the last result stays {last:?}"),
        }
        let _ = env.events.recv_timeout(Duration::from_millis(50));
    };
    assert_eq!((last.outcome, last.reason), (ScheduleOutcome::Ok, None));
    let runs = env.list().schedules.remove(0).runs;
    assert_eq!(runs.len(), 1, "listed once, on the first row");
}
