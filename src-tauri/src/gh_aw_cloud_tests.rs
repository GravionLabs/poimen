use std::collections::VecDeque;
use std::io;
use std::sync::Mutex;
use std::time::Duration;

use poimen_core::github::Output;

use super::*;
use crate::backend_fake::FakeBackend;

/// Records each `gh` call (with its `GH_HOST`) and answers the queued outputs in order.
#[derive(Default)]
struct Gh {
    calls: Mutex<Vec<String>>,
    answers: Mutex<VecDeque<(i32, String, String)>>,
}

impl Gh {
    fn answering(answers: &[(i32, &str, &str)]) -> Self {
        Gh {
            calls: Mutex::default(),
            answers: Mutex::new(
                answers
                    .iter()
                    .map(|(c, o, e)| (*c, (*o).to_owned(), (*e).to_owned()))
                    .collect(),
            ),
        }
    }

    fn record(&self, host: &str, args: &[String]) -> io::Result<Output> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{host} {}", args.join(" ")));
        let (code, stdout, stderr) = self.answers.lock().unwrap().pop_front().unwrap();
        Ok(Output {
            code: Some(code),
            stdout,
            stderr,
        })
    }
}

impl Runner for &Gh {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        self.record("-", args)
    }
    fn gh_on(&self, host: &str, args: &[String]) -> io::Result<Output> {
        self.record(host, args)
    }
    fn now(&self) -> Duration {
        Duration::ZERO
    }
}

const MISSING: &str = "gh aw is available as an official extension.\nTo install it, run:\n";

struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new(compiled: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let workflows = dir.path().join(".github/workflows");
        std::fs::create_dir_all(&workflows).unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(workflows.join("triage.md"), "---\n---\n").unwrap();
        if compiled {
            std::fs::write(workflows.join("triage.lock.yml"), "").unwrap();
        }
        Fixture { dir }
    }

    fn path(&self) -> String {
        self.dir.path().to_string_lossy().into_owned()
    }
}

fn client(gh: &Gh) -> Client<&Gh> {
    // A path that cannot be created: these calls cache nothing.
    Client::new(gh, PathBuf::from("/dev/null/no-cache"))
}

fn ghe() -> Repo {
    Repo {
        host: "ghe.example.com".into(),
        owner: "o".into(),
        name: "app".into(),
    }
}

#[test]
fn a_run_goes_to_the_host_of_the_repository_and_answers_the_run_url() {
    let json =
        r#"[{"run_identity":"known","run_url":"https://ghe.example.com/o/app/actions/runs/7"}]"#;
    let gh = Gh::answering(&[(0, json, "")]);
    let fixture = Fixture::new(true);
    let inputs = BTreeMap::from([("topic".into(), "x".into()), ("empty".into(), "".into())]);

    let outcome = run(&client(&gh), &ghe(), &fixture.path(), "triage.md", &inputs);

    assert_eq!(
        outcome,
        Ok(Outcome::Started {
            url: Some("https://ghe.example.com/o/app/actions/runs/7".into())
        })
    );
    assert_eq!(
        *gh.calls.lock().unwrap(),
        ["ghe.example.com aw run triage --repo o/app --json --raw-field topic=x"]
    );
}

#[test]
fn a_workflow_without_its_lock_file_starts_nothing() {
    let gh = Gh::default();
    let fixture = Fixture::new(false);
    let outcome = run(
        &client(&gh),
        &ghe(),
        &fixture.path(),
        "triage.md",
        &BTreeMap::new(),
    );
    assert_eq!(
        outcome,
        Err("not compiled: run `gh aw compile` and push".into())
    );
    assert!(gh.calls.lock().unwrap().is_empty());
}

#[test]
fn a_missing_extension_is_no_error_and_other_gh_failures_are_the_message_of_gh() {
    let fixture = Fixture::new(true);
    let gh = Gh::answering(&[(1, "", MISSING), (1, "", "failed: no workflow_dispatch")]);
    let go = || {
        run(
            &client(&gh),
            &ghe(),
            &fixture.path(),
            "triage.md",
            &BTreeMap::new(),
        )
    };
    assert_eq!(go(), Ok(Outcome::ExtensionMissing));
    assert_eq!(go(), Err("failed: no workflow_dispatch".into()));
}

#[test]
fn only_a_workflow_file_name_becomes_an_argument() {
    let gh = Gh::default();
    for file in ["--push.md", "../x.md", "triage.lock.yml", ".md"] {
        assert!(run(&client(&gh), &ghe(), "/", file, &BTreeMap::new()).is_err());
    }
    assert!(gh.calls.lock().unwrap().is_empty());
}

fn try_it(
    gh: &Gh,
    backend: &FakeBackend,
    fixture: &Fixture,
    root: &Path,
    space_id: &str,
) -> Result<Outcome, String> {
    trial(
        &client(gh),
        backend,
        &ghe(),
        &Trial {
            space_id,
            dir: &fixture.path(),
            file: "triage.md",
            trigger_context: Some("https://ghe.example.com/o/app/issues/3"),
            gh: "/usr/bin/gh",
            trials_root: root,
        },
    )
}

#[test]
fn a_trial_runs_in_a_pane_below_the_state_directory_not_in_the_repository() {
    let gh = Gh::answering(&[(0, "gh aw version 1", "")]);
    let fixture = Fixture::new(false);
    let state = tempfile::tempdir().unwrap();
    let backend = FakeBackend::default();

    let outcome = try_it(&gh, &backend, &fixture, state.path(), "w1").unwrap();

    let Outcome::Trial { result_dir, .. } = outcome else {
        panic!("no pane: {outcome:?}");
    };
    assert_eq!(Path::new(&result_dir).parent(), Some(state.path()));
    let workflow = workflows_dir(&fixture.path()).join("triage.md");
    assert_eq!(
        backend.calls(),
        [format!(
            "create_program_terminal_env w1 {result_dir} trial triage /usr/bin/gh aw trial {} \
             --logical-repo o/app --trigger-context https://ghe.example.com/o/app/issues/3 \
             GH_HOST=ghe.example.com",
            workflow.display()
        )]
    );
}

#[test]
fn a_trial_without_the_extension_or_on_a_machine_opens_no_pane() {
    let fixture = Fixture::new(false);
    let state = tempfile::tempdir().unwrap();
    let backend = FakeBackend::default();
    let gh = Gh::answering(&[(1, "", MISSING)]);

    assert_eq!(
        try_it(&gh, &backend, &fixture, state.path(), "w1"),
        Ok(Outcome::ExtensionMissing)
    );
    assert!(try_it(&gh, &backend, &fixture, state.path(), "box::w1").is_err());
    assert!(backend.calls().is_empty());
}

#[test]
fn the_result_is_the_json_file_of_the_trial_and_only_of_a_trial_directory() {
    let state = tempfile::tempdir().unwrap();
    let one = state.path().join("1");
    std::fs::create_dir_all(one.join("trials")).unwrap();
    let dir = one.to_string_lossy().into_owned();
    assert_eq!(result_file(state.path(), &dir), Ok(None));

    let file = one.join("trials/triage-o-app.20261217-1.json");
    std::fs::write(&file, "{}").unwrap();
    std::fs::write(one.join("trials/notes.txt"), "").unwrap();
    assert_eq!(
        result_file(state.path(), &dir),
        Ok(Some(file.to_string_lossy().into_owned()))
    );

    let elsewhere = tempfile::tempdir().unwrap();
    assert!(result_file(state.path(), &elsewhere.path().to_string_lossy()).is_err());
}

#[test]
fn a_cancel_and_the_trial_repository_ask_the_host_of_the_repository() {
    let gh = Gh::answering(&[(0, "", ""), (0, "octocat\n", "")]);
    assert_eq!(cancel(&client(&gh), &ghe(), 9), Ok(()));
    assert_eq!(
        info(&client(&gh), &ghe(), true),
        Ok(Info {
            repo: "o/app".into(),
            trial_repo: Some("octocat/gh-aw-trial".into())
        })
    );
    assert_eq!(
        *gh.calls.lock().unwrap(),
        [
            "ghe.example.com run cancel 9 --repo o/app",
            "ghe.example.com api user --jq .login",
        ]
    );
}
