use super::*;
use crate::test_dir::TestDir;
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

/// A repository with a project script directory, and a user script directory.
struct Fixture {
    _dir: TestDir,
    repo: PathBuf,
    user: PathBuf,
}

fn fixture(name: &str) -> Fixture {
    let dir = TestDir::new(&format!("poimen-scripts-{name}-"));
    let repo = dir.join("repo");
    let user = dir.join("user/scripts");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join(".agents/scripts")).unwrap();
    std::fs::create_dir_all(&user).unwrap();
    Fixture {
        _dir: dir,
        repo,
        user,
    }
}

impl Fixture {
    fn project(&self, file: &str, text: &str) {
        std::fs::write(self.repo.join(".agents/scripts").join(file), text).unwrap();
    }

    fn user(&self, file: &str, text: &str) {
        std::fs::write(self.user.join(file), text).unwrap();
    }

    fn list(&self, trusted: &TrustedScripts) -> ScriptList {
        list_scripts(Some(&self.repo), Some(&self.user), trusted)
    }
}

const PLAIN: &str = "---\ndescription: Does it\n---\nPrompt.\n";
/// SHA-256 of [`PLAIN`], computed outside the code under test (`sha256sum`).
const PLAIN_SHA: &str = "0351d2555d09c4b5ee814cec42c151625ee3c988683a6512b8928ee5443d5f87";

#[test]
fn a_valid_script_shows_its_name_description_harness_and_triggers() {
    let f = fixture("valid");
    f.project(
        "review.md",
        "---\nname: review\ndescription: Reviews\nharness: copilot\ntriggers:\n  - schedule: \"0 9 * * 1\"\n    timezone: Europe/Berlin\n  - on: push\n  - github: o/r\n    event: ci_failed\n---\nPrompt.\n",
    );
    f.user("plain.md", PLAIN);
    let list = f.list(&TrustedScripts::new());
    assert!(list.errors.is_empty() && list.project_dir_exists);
    assert_eq!(
        list.project_dir,
        Some(text(&f.repo.join(".agents/scripts")))
    );
    assert_eq!(list.user_dir, Some(text(&f.user)));
    let review = &list.project[0];
    assert_eq!(review.name, "review");
    assert_eq!(review.file_name, "review.md");
    assert_eq!(review.description.as_deref(), Some("Reviews"));
    assert_eq!(review.harness.as_deref(), Some("copilot"));
    assert_eq!(
        review.triggers,
        [
            "schedule 0 9 * * 1 (Europe/Berlin)",
            "unknown trigger",
            "github when a workflow run of o/r fails"
        ]
    );
    let plain = &list.user[0];
    assert_eq!(plain.name, "plain");
    assert_eq!(plain.harness.as_deref(), Some("claude"));
    assert!(plain.triggers.is_empty() && plain.hidden.is_none() && plain.trust.is_none());
}

#[test]
fn an_invalid_file_is_listed_with_its_reasons_and_the_others_load() {
    let f = fixture("invalid");
    f.project("bad.md", "---\ntimeout: 3h\n---\nPrompt.\n");
    f.project("good.md", PLAIN);
    f.user("broken.md", "no frontmatter");
    let list = f.list(&TrustedScripts::new());
    let names: Vec<_> = list.project.iter().map(|s| s.file_name.as_str()).collect();
    assert_eq!(names, ["bad.md", "good.md"]);
    assert_eq!(
        list.project[0].errors,
        ["timeout: \"3h\" is longer than 2h"]
    );
    assert!(list.project[1].errors.is_empty());
    assert_eq!(list.user[0].file_name, "broken.md");
    assert!(list.user[0].errors[0].starts_with("frontmatter: "));
}

#[test]
fn a_user_script_is_hidden_by_a_project_script_of_its_name_even_an_invalid_one() {
    let f = fixture("hidden");
    f.project("a.md", PLAIN);
    f.project(
        "other-file.md",
        "---\nname: b\ntimeout: never\n---\nPrompt.\n",
    );
    for file in ["a.md", "b.md", "c.md"] {
        f.user(file, PLAIN);
    }
    let list = f.list(&TrustedScripts::new());
    let hidden: BTreeMap<_, _> = list
        .user
        .iter()
        .map(|s| (s.name.as_str(), s.hidden.as_deref()))
        .collect();
    assert_eq!(
        hidden["a"],
        Some("Hidden: the project script a.md has the same name and replaces it")
    );
    assert_eq!(
        hidden["b"],
        Some("Hidden: the project script other-file.md has the same name and replaces it")
    );
    assert_eq!(hidden["c"], None);
}

#[test]
fn a_project_script_is_trusted_untrusted_or_changed_by_the_stored_hash() {
    let f = fixture("trust");
    for file in ["changed.md", "new.md", "trusted.md"] {
        f.project(file, PLAIN);
    }
    f.user("mine.md", PLAIN);
    let store = poimen_core::script_trust::parse_trusted_scripts(&serde_json::json!({
        text(&f.repo): {
            ".agents/scripts/trusted.md": PLAIN_SHA,
            ".agents/scripts/changed.md": "0".repeat(64),
        }
    }));
    let list = f.list(&store);
    let trust: Vec<_> = list.project.iter().map(|s| s.trust).collect();
    assert_eq!(
        trust,
        [
            Some(ScriptTrust::Changed),
            Some(ScriptTrust::Untrusted),
            Some(ScriptTrust::Trusted),
        ]
    );
    assert_eq!(list.user[0].trust, None);
}

#[test]
fn a_trusted_script_with_triggers_needs_the_schedule_consent_until_it_has_it() {
    let f = fixture("consent");
    let timed = "---\ntriggers:\n  - schedule: \"0 9 * * *\"\n    timezone: UTC\n---\nTidy.\n";
    for file in ["consented.md", "manual.md", "new.md"] {
        f.project(file, timed);
    }
    f.project("plain.md", PLAIN);
    let hash = poimen_core::trust::sha256_hex(timed.as_bytes());
    let store = poimen_core::script_trust::parse_trusted_scripts(&serde_json::json!({
        text(&f.repo): {
            ".agents/scripts/consented.md": { "sha256": hash, "schedule": true },
            ".agents/scripts/manual.md": hash,
            ".agents/scripts/plain.md": PLAIN_SHA,
        }
    }));
    let list = f.list(&store);
    let needs: BTreeMap<_, _> = list
        .project
        .iter()
        .map(|s| (s.file_name.as_str(), s.needs_schedule_consent))
        .collect();
    assert_eq!(
        needs,
        BTreeMap::from([
            ("consented.md", false),
            ("manual.md", true),
            // Not trusted at all: the trust asks first, with the schedule.
            ("new.md", false),
            ("plain.md", false),
        ])
    );
    let json = serde_json::to_value(&list).unwrap();
    assert!(json["project"][0].get("needsScheduleConsent").is_some());
}

#[test]
fn a_subdirectory_of_the_space_lists_the_scripts_of_the_repository_root() {
    let f = fixture("root");
    f.project("a.md", PLAIN);
    let sub = f.repo.join("src/deep");
    std::fs::create_dir_all(&sub).unwrap();
    let list = list_scripts(Some(&sub), None, &TrustedScripts::new());
    assert_eq!(list.project.len(), 1);
}

#[test]
fn without_a_space_or_a_script_directory_only_the_user_scripts_are_listed() {
    let f = fixture("none");
    f.user("mine.md", PLAIN);
    let none = list_scripts(None, Some(&f.user), &TrustedScripts::new());
    assert_eq!(none.project_dir, None);
    assert!(none.project.is_empty() && none.user.len() == 1);
    std::fs::remove_dir_all(f.repo.join(".agents")).unwrap();
    let empty = f.list(&TrustedScripts::new());
    assert!(!empty.project_dir_exists && empty.project.is_empty() && empty.errors.is_empty());
    assert_eq!(
        empty.project_dir,
        Some(text(&f.repo.join(".agents/scripts")))
    );
}

#[test]
fn a_directory_that_cannot_be_read_is_reported_and_the_other_one_loads() {
    let f = fixture("unreadable");
    f.project("a.md", PLAIN);
    let file = f.user.join("not-a-directory");
    std::fs::write(&file, "").unwrap();
    let list = list_scripts(Some(&f.repo), Some(&file), &TrustedScripts::new());
    assert_eq!(list.project.len(), 1);
    assert_eq!(list.errors.len(), 1);
}

#[test]
fn the_wire_shape_is_camel_case_with_a_lowercase_trust() {
    let f = fixture("wire");
    f.project("a.md", PLAIN);
    let json = serde_json::to_value(f.list(&TrustedScripts::new())).unwrap();
    assert_eq!(json["projectDirExists"], serde_json::json!(true));
    assert_eq!(json["project"][0]["fileName"], serde_json::json!("a.md"));
    assert_eq!(json["project"][0]["trust"], serde_json::json!("untrusted"));
}

/// Waits for a change after which `done` holds; fails after a generous limit.
fn until(rx: &Receiver<()>, done: impl Fn() -> bool) {
    loop {
        rx.recv_timeout(Duration::from_secs(10))
            .expect("a change is reported");
        if done() {
            return;
        }
    }
}

fn watching(targets: &[PathBuf]) -> (Handle, Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    let handle = watch(targets, move || {
        let _ = tx.send(());
    })
    .expect("the directories can be watched");
    (handle, rx)
}

#[test]
fn an_added_changed_and_removed_file_is_reported_for_either_directory() {
    let f = fixture("watch");
    let project = f.repo.join(".agents/scripts");
    let (_handle, rx) = watching(&[project.clone(), f.user.clone()]);
    for dir in [&project, &f.user] {
        let file = dir.join("a.md");
        std::fs::write(&file, "one").unwrap();
        until(&rx, || true);
        while rx.recv_timeout(Duration::from_millis(300)).is_ok() {}
        std::fs::write(&file, "two").unwrap();
        until(&rx, || true);
        while rx.recv_timeout(Duration::from_millis(300)).is_ok() {}
        std::fs::remove_file(&file).unwrap();
        until(&rx, || true);
        while rx.recv_timeout(Duration::from_millis(300)).is_ok() {}
    }
}

#[test]
fn a_directory_created_removed_and_created_again_is_followed() {
    let f = fixture("create");
    let agents = f.repo.join(".agents");
    std::fs::remove_dir_all(&agents).unwrap();
    let project = agents.join("scripts");
    let (_handle, rx) = watching(std::slice::from_ref(&project));
    for _ in 0..2 {
        std::fs::create_dir(&agents).unwrap();
        until(&rx, || true);
        std::fs::create_dir(&project).unwrap();
        until(&rx, || true);
        while rx.recv_timeout(Duration::from_millis(300)).is_ok() {}
        std::fs::write(project.join("a.md"), "one").unwrap();
        until(&rx, || true);
        std::fs::remove_dir_all(&agents).unwrap();
        until(&rx, || !agents.exists());
        while rx.recv_timeout(Duration::from_millis(300)).is_ok() {}
    }
}

#[test]
fn reading_the_scripts_reports_no_change() {
    let f = fixture("quiet");
    f.project("a.md", PLAIN);
    let (_handle, rx) = watching(&[f.repo.join(".agents/scripts")]);
    f.list(&TrustedScripts::new());
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
}

#[test]
fn a_row_lists_the_inputs_and_whether_the_prompt_needs_a_file_or_a_selection() {
    let f = fixture("needs");
    f.user(
        "ask.md",
        "---\ninputs:\n  topic:\n    description: What to write about\n  tone:\n    default: calm\n---\nWrite about {topic} in {tone}: {selection}\n",
    );
    f.user("plain.md", PLAIN);
    let list = f.list(&TrustedScripts::new());
    let ask = list.user.iter().find(|r| r.name == "ask").unwrap();
    assert_eq!(
        ask.inputs,
        [
            ScriptInput {
                name: "tone".into(),
                description: None,
                default: Some("calm".into()),
                required: false,
            },
            ScriptInput {
                name: "topic".into(),
                description: Some("What to write about".into()),
                default: None,
                required: true,
            },
        ]
    );
    assert!(ask.uses_selection && !ask.uses_file);
    let plain = list.user.iter().find(|r| r.name == "plain").unwrap();
    assert!(plain.inputs.is_empty() && !plain.uses_selection && !plain.uses_file);
}

#[test]
fn the_tools_a_triggered_run_drops_are_named_for_a_script_with_triggers() {
    let f = fixture("dropped");
    let timed = "triggers:\n  - schedule: \"0 9 * * *\"\n    timezone: UTC\n";
    f.project(
        "timed.md",
        &format!("---\ntools: [Read, Edit, Bash, WebFetch]\n{timed}---\nTidy.\n"),
    );
    f.project("manual.md", "---\ntools: [Read, Bash]\n---\nTidy.\n");
    let list = f.list(&TrustedScripts::new());
    let dropped: BTreeMap<_, _> = list
        .project
        .iter()
        .map(|s| (s.file_name.as_str(), s.dropped_tools.clone()))
        .collect();
    assert_eq!(
        dropped,
        BTreeMap::from([
            ("manual.md", Vec::<String>::new()),
            ("timed.md", vec!["Bash".to_owned(), "WebFetch".to_owned()]),
        ])
    );
}

#[test]
fn the_project_list_has_the_gh_aw_workflows_with_their_trust_and_notices() {
    let f = fixture("workflows");
    f.project("review.md", "---\ndescription: Review\n---\nReview it.\n");
    let dir = f.repo.join(".github/workflows");
    std::fs::create_dir_all(&dir).unwrap();
    let triage = "---\non:\n  issues:\nengine: claude\nsafe-outputs:\n  add-comment:\n---\nTriage #${{ github.event.issue.number }}.\n";
    std::fs::write(dir.join("triage.md"), triage).unwrap();
    std::fs::write(dir.join("README.md"), "# Workflows\n").unwrap();
    // Trusted by its path below the root and the hash of its content (`sha256sum`).
    let mut store = TrustedScripts::new();
    store.entry(text(&f.repo)).or_default().insert(
        ".github/workflows/triage.md".into(),
        poimen_core::script_trust::TrustedScript {
            sha256: "60a911285faa6ec602c350d6f2e7110593d92c411194940c74e0c6aae99b249a".into(),
            schedule: false,
        },
    );
    let list = f.list(&store);
    let names: Vec<(&str, bool)> = list
        .project
        .iter()
        .map(|r| (r.file_name.as_str(), r.gh_aw))
        .collect();
    assert_eq!(names, [("review.md", false), ("triage.md", true)]);
    let row = &list.project[1];
    assert!(row.needs_event && row.errors.is_empty(), "{row:?}");
    assert_eq!(row.trust, Some(ScriptTrust::Trusted));
    assert_eq!(
        row.notices,
        [
            "Runs locally: no network firewall and no threat detection of GitHub Agentic Workflows",
            "safe-outputs: collected as items of the run for review; nothing is written to GitHub",
            "safe-outputs: a triggered run collects none; only a run you start does",
        ]
    );
    // `on.issues` is an event trigger (#2193), so the schedule waits for the consent.
    assert_eq!(
        row.triggers,
        [
            "github when an issue is opened, closed, reopened, labeled, unlabeled, assigned, unassigned"
        ]
    );
    assert!(row.needs_schedule_consent);
    assert!(list.project[0].notices.is_empty());
}
