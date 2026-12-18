use super::*;
use crate::test_dir::TestDir;
use poimen_core::script_trust::parse_trusted_scripts;
use std::cell::RefCell;
use std::path::PathBuf;

const TIMED: &str = "---\ntools: [Read, Edit(docs/**), Bash, WebFetch]\n\
                     triggers:\n  - schedule: \"0 9 * * *\"\n    timezone: UTC\n---\nTidy.\n";
const PLAIN: &str = "---\ndescription: Does it\n---\nPrompt.\n";
/// 2026-01-01T00:00:00Z and 09:00 of that day.
const NEW_YEAR: u64 = 1_767_225_600_000;
const NINE: u64 = NEW_YEAR + 9 * 60 * 60 * 1000;

/// A server that records what it was asked and holds `registered`.
#[derive(Default)]
struct Fake {
    registered: RefCell<Vec<(String, String)>>,
    calls: RefCell<Vec<String>>,
    /// `schedule.register` answers with this error.
    refuse: Option<String>,
}

impl ScheduleServer for Fake {
    fn registered(&self) -> Result<Vec<(String, String)>, String> {
        Ok(self.registered.borrow().clone())
    }

    fn register(&self, root: &str, path: &str, sha256: &str) -> Result<(), String> {
        self.calls
            .borrow_mut()
            .push(format!("register {root} {path} {}", &sha256[..8]));
        match &self.refuse {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }

    fn unregister(&self, root: &str, path: &str) -> Result<(), String> {
        self.calls
            .borrow_mut()
            .push(format!("unregister {root} {path}"));
        Ok(())
    }
}

struct Fixture {
    _dir: TestDir,
    repo: PathBuf,
    home: PathBuf,
}

fn fixture(name: &str) -> Fixture {
    let dir = TestDir::new(&format!("poimen-scripts-schedule-{name}-"));
    let repo = dir.join("repo");
    let home = dir.join("home");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join(".agents/scripts")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    Fixture {
        _dir: dir,
        repo,
        home,
    }
}

impl Fixture {
    fn root(&self) -> String {
        super::super::text(&self.repo)
    }

    fn project(&self, file: &str, text: &str) -> String {
        std::fs::write(self.repo.join(".agents/scripts").join(file), text).unwrap();
        format!(".agents/scripts/{file}")
    }

    fn places(&self) -> Places {
        Places::new(Some(&self.repo), None)
    }

    fn hash(text: &str) -> String {
        sha256_hex(text.as_bytes())
    }
}

fn script(text: &str) -> format::Script {
    format::parse(std::path::Path::new("/r/.agents/scripts/a.md"), text).unwrap()
}

#[test]
fn the_dialog_shows_each_trigger_with_its_next_run_and_the_tools_a_trigger_keeps() {
    let claude = harness::builtins().remove(0);
    let ask = schedule_ask(&script(TIMED), Ok(claude), NEW_YEAR, None).unwrap();
    assert_eq!(
        ask.triggers,
        [TriggerAsk {
            cron: "0 9 * * *".into(),
            timezone: "UTC".into(),
            github: None,
            next_ms: Some(NINE),
            error: None,
        }]
    );
    assert_eq!(ask.tools, ["Read", "Edit(docs/**)"]);
    assert_eq!(ask.dropped, ["Bash", "WebFetch"]);
    assert_eq!(ask.refused, None);

    assert_eq!(
        schedule_ask(&script(PLAIN), Ok(harness::builtins().remove(0)), 0, None),
        None
    );
}

#[test]
fn a_harness_without_triggered_limits_drops_every_tool_and_says_so() {
    let copilot = harness::builtins().remove(1);
    let ask = schedule_ask(&script(TIMED), Ok(copilot), NEW_YEAR, None).unwrap();
    assert!(ask.tools.is_empty());
    assert_eq!(ask.dropped.len(), 4);
    assert_eq!(
        ask.refused.as_deref(),
        Some("the runner refuses a triggered run with the harness copilot")
    );
    let missing = schedule_ask(
        &script(TIMED),
        Err("no such harness".into()),
        NEW_YEAR,
        None,
    )
    .unwrap();
    assert_eq!(
        missing.refused.as_deref(),
        Some("the harness cannot be used: no such harness")
    );
}

#[test]
fn a_trigger_that_cannot_be_read_says_why() {
    let text = TIMED.replace("timezone: UTC", "timezone: Mars/Olympus");
    let ask = schedule_ask(
        &script(&text),
        Ok(harness::builtins().remove(0)),
        NEW_YEAR,
        None,
    )
    .unwrap();
    assert_eq!(ask.triggers[0].next_ms, None);
    assert_eq!(
        ask.triggers[0].error.as_deref(),
        Some("unknown time zone \"Mars/Olympus\"")
    );
}

#[test]
fn the_dialog_names_a_github_trigger_and_says_when_the_repository_is_no_bot() {
    let f = fixture("github");
    let text = TIMED.replace(
        "triggers:\n",
        "triggers:\n  - github: owner/repo\n    event: issue_labeled\n    label: bot\n  \
         - github: owner\n    event: ci_failed\n",
    );
    f.project("bot.md", &text);
    let triggers = || {
        let ask = ask_trust(
            &f.places(),
            &trusted_scripts(&f.home),
            Place::Project,
            "bot.md",
        )
        .unwrap();
        ask.schedule.unwrap().triggers
    };
    let labeled = |error: Option<&str>| TriggerAsk {
        cron: String::new(),
        timezone: String::new(),
        github: Some("when a label bot is added to an issue of owner/repo".into()),
        next_ms: None,
        error: error.map(str::to_owned),
    };
    let found = triggers();
    assert_eq!(found[0], labeled(Some("GitHub triggers are for bots only")));
    assert_eq!(
        (found[1].github.as_deref(), found[1].error.as_deref()),
        (None, Some("triggers[1]: github must be \"owner/repo\""))
    );
    assert_eq!(
        (found[2].cron.as_str(), found[2].github.as_deref()),
        ("0 9 * * *", None)
    );

    std::fs::write(f.repo.join("SOUL.md"), "A bot.\n").unwrap();
    assert_eq!(triggers()[0], labeled(None));
}

#[test]
fn reconcile_registers_consented_scripts_and_removes_registrations_without_a_consent() {
    let f = fixture("reconcile");
    let root = f.root();
    let consented = f.project("consented.md", TIMED);
    let manual = f.project("manual.md", TIMED);
    let changed = f.project("changed.md", TIMED);
    let store = parse_trusted_scripts(&json!({
        root.clone(): {
            consented.clone(): { "sha256": Fixture::hash(TIMED), "schedule": true },
            manual.clone(): Fixture::hash(TIMED),
            changed.clone(): { "sha256": Fixture::hash(PLAIN), "schedule": true },
            ".agents/scripts/gone.md": { "sha256": Fixture::hash(TIMED), "schedule": true },
        }
    }));
    let server = Fake::default();
    *server.registered.borrow_mut() = vec![
        (root.clone(), consented.clone()),
        (root.clone(), manual.clone()),
        (root.clone(), changed.clone()),
        ("/elsewhere".into(), ".agents/scripts/x.md".into()),
    ];
    reconcile(&server, &store, std::slice::from_ref(&root)).unwrap();
    let hash = &Fixture::hash(TIMED)[..8];
    assert_eq!(
        *server.calls.borrow(),
        [
            format!("register {root} {consented} {hash}"),
            format!("unregister {root} {manual}"),
            format!("unregister {root} {changed}"),
            "unregister /elsewhere .agents/scripts/x.md".to_owned(),
        ]
    );
}

#[test]
fn reconcile_registers_nothing_for_a_root_it_was_not_given_and_reports_errors() {
    let f = fixture("roots");
    let root = f.root();
    let path = f.project("a.md", TIMED);
    let store = parse_trusted_scripts(&json!({
        root.clone(): { path.clone(): { "sha256": Fixture::hash(TIMED), "schedule": true } }
    }));
    // A remote space is never passed, so its scripts register nothing; a registration that is
    // still consented stays.
    let server = Fake::default();
    *server.registered.borrow_mut() = vec![(root.clone(), path.clone())];
    reconcile(&server, &store, &[]).unwrap();
    assert!(server.calls.borrow().is_empty());

    let refusing = Fake {
        refuse: Some("unknown method schedule.register".into()),
        ..Fake::default()
    };
    let err = reconcile(&refusing, &store, &[root]).unwrap_err();
    assert!(err.contains("unknown method schedule.register"), "{err}");
}

#[test]
fn sync_follows_the_consent_of_one_file() {
    let f = fixture("sync");
    let root = f.root();
    let path = f.project("a.md", TIMED);
    let consent = json!({ root.clone(): { path.clone(): { "sha256": Fixture::hash(TIMED), "schedule": true } } });
    let server = Fake::default();
    sync(&server, &parse_trusted_scripts(&consent), &root, &path).unwrap();
    // Changed, then deleted: the registration goes.
    f.project("a.md", PLAIN);
    sync(&server, &parse_trusted_scripts(&consent), &root, &path).unwrap();
    std::fs::remove_file(f.repo.join(&path)).unwrap();
    sync(&server, &parse_trusted_scripts(&consent), &root, &path).unwrap();
    let calls = server.calls.borrow();
    assert!(calls[0].starts_with("register "), "{calls:?}");
    assert_eq!(calls[1], format!("unregister {root} {path}"));
    assert_eq!(calls[2], format!("unregister {root} {path}"));
}

#[test]
fn the_trust_of_the_tab_stores_the_consent_only_when_asked_and_only_for_that_content() {
    let f = fixture("tab");
    let root = f.root();
    let path = f.project("a.md", TIMED);
    let ask = ask_trust(
        &f.places(),
        &trusted_scripts(&f.home),
        Place::Project,
        "a.md",
    )
    .unwrap();
    assert!(!ask.trusted && !ask.changed);
    assert!(ask.schedule.is_some());

    // Trust for manual runs only: a plain hash, no consent.
    let stored = answer_trust(
        &f.places(),
        &f.home,
        Place::Project,
        "a.md",
        &ask.hash,
        false,
    )
    .unwrap();
    assert_eq!(stored, Ok((root.clone(), path.clone())));
    let store = trusted_scripts(&f.home);
    assert!(!store[&root][&path].schedule);
    let again = ask_trust(&f.places(), &store, Place::Project, "a.md").unwrap();
    assert!(again.trusted);

    // With the consent.
    answer_trust(
        &f.places(),
        &f.home,
        Place::Project,
        "a.md",
        &ask.hash,
        true,
    )
    .unwrap()
    .unwrap();
    assert!(trusted_scripts(&f.home)[&root][&path].schedule);

    // The file changed after the dialog: nothing is stored, the new read is asked.
    f.project("a.md", &TIMED.replace("Tidy.", "Tidy more."));
    let Ok(Err(ask)) = answer_trust(
        &f.places(),
        &f.home,
        Place::Project,
        "a.md",
        &ask.hash,
        true,
    ) else {
        panic!("expected a question");
    };
    assert!(ask.changed && ask.text.contains("Tidy more."));
    assert_eq!(
        trusted_scripts(&f.home)[&root][&path].sha256,
        Fixture::hash(TIMED)
    );
}

#[test]
fn a_script_without_triggers_gets_no_consent() {
    let f = fixture("plain");
    let root = f.root();
    let path = f.project("p.md", PLAIN);
    answer_trust(
        &f.places(),
        &f.home,
        Place::Project,
        "p.md",
        &Fixture::hash(PLAIN),
        true,
    )
    .unwrap()
    .unwrap();
    assert!(!trusted_scripts(&f.home)[&root][&path].schedule);
}

#[test]
fn the_roots_of_the_space_directories_are_their_repositories() {
    let f = fixture("roots-of");
    let sub = f.repo.join("src");
    std::fs::create_dir_all(&sub).unwrap();
    let dirs = [super::super::text(&sub), f.root(), String::new()];
    assert_eq!(roots_of(&dirs), [f.root()]);
}

const WORKFLOW: &str = "---\non:\n  schedule: daily\nengine: claude\n---\nTidy.\n";

#[test]
fn a_workflow_with_a_schedule_asks_for_the_consent_and_records_the_worktree_profile() {
    let f = fixture("workflow");
    let workflows = f.repo.join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    std::fs::write(workflows.join("w.md"), WORKFLOW).unwrap();
    let places = f.places();
    let store = trusted_scripts(&f.home);
    let ask = ask_trust(&places, &store, Place::Workflows, "w.md").unwrap();
    let triggers = ask.schedule.unwrap().triggers;
    assert_eq!(triggers.len(), 1);
    assert_eq!(triggers[0].error, None);
    assert!(triggers[0].next_ms.is_some());
    answer_trust(&places, &f.home, Place::Workflows, "w.md", &ask.hash, true)
        .unwrap()
        .unwrap();
    assert!(trusted_scripts(&f.home)[&f.root()][".github/workflows/w.md"].schedule);

    let mut list = super::super::list_scripts(Some(&f.repo), None, &trusted_scripts(&f.home));
    super::super::record_sandboxes(&mut list, &f.home);
    let row = &list.project[0];
    assert!(!row.needs_schedule_consent);
    assert_eq!(
        row.triggers,
        [format!("schedule {} (UTC)", triggers[0].cron)]
    );
    assert_eq!(row.sandbox.as_deref(), Some("worktree"));
}

#[test]
fn a_workflow_with_safe_outputs_says_its_triggered_run_collects_none() {
    let text = "---\non:\n  schedule: daily\nengine: claude\nsafe-outputs:\n  create-issue: {}\n---\nTidy.\n";
    let mut workflow =
        agent_scripts::gh_aw::parse(std::path::Path::new("/r/.github/workflows/w.md"), text)
            .unwrap();
    with_gh_aw_triggers(&mut workflow);
    let claude = harness::builtins().remove(0);
    let ask = schedule_ask(&workflow, Ok(claude), NEW_YEAR, None).unwrap();
    assert!(ask.safe_outputs);

    let plain = schedule_ask(
        &script(TIMED),
        Ok(harness::builtins().remove(0)),
        NEW_YEAR,
        None,
    );
    assert!(!plain.unwrap().safe_outputs);
}
