use super::*;
use crate::project::{OUTPUT_CAP, PROJECT_FILE, RunResult, TEARDOWN_TIMEOUT};
use crate::sandbox_roots::NONE;
use crate::snapshot::{Snapshot, Space, Terminal};
use crate::trust::sha256_hex;
use crate::worktree::git;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;
use tempfile::TempDir;

const BRANCH: &str = "feat/1-x";

fn run(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com"];
    all.extend(args);
    git(dir, &all).unwrap()
}

fn commit(dir: &Path, file: &str) {
    std::fs::write(dir.join(file), file).unwrap();
    run(dir, &["add", file]);
    run(dir, &["commit", "-q", "-m", file]);
}

fn branch_exists(clone: &Path) -> bool {
    crate::worktree::git_ok(
        clone,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{BRANCH}"),
        ],
    )
}

/// `path` without the verbatim prefix `\\?\` that `canonicalize` adds on Windows: git cannot
/// create a worktree below such a path.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}

/// Spaces of a fake backend: the snapshot and the closed ones.
#[derive(Default)]
struct FakeSpaces {
    snapshot: Snapshot,
    closed: Mutex<Vec<String>>,
    fail: bool,
}

impl Spaces for FakeSpaces {
    fn view(&self) -> Result<Snapshot, String> {
        Ok(self.snapshot.clone())
    }
    fn close_space(&self, id: &str) -> Result<(), String> {
        if self.fail {
            return Err("boom".into());
        }
        self.closed.lock().unwrap().push(id.to_owned());
        Ok(())
    }
}

/// A teardown runner: records the directory of each run; `fail` fails the run in that directory,
/// `dirty` writes a file into each one.
#[derive(Default)]
struct Runner {
    ran: RefCell<Vec<PathBuf>>,
    fail: Option<PathBuf>,
    dirty: bool,
}

impl ProcessRunner for Runner {
    fn run(
        &self,
        _argv: &[String],
        cwd: &Path,
        _env: &BTreeMap<String, String>,
        timeout: Duration,
        cap: usize,
    ) -> Result<RunResult, String> {
        assert_eq!((timeout, cap), (TEARDOWN_TIMEOUT, OUTPUT_CAP));
        self.ran.borrow_mut().push(cwd.to_path_buf());
        if self.dirty {
            std::fs::write(cwd.join("left.log"), "x").unwrap();
        }
        let failed = self.fail.as_deref() == Some(cwd);
        Ok(RunResult {
            exit_code: Some(if failed { 2 } else { 0 }),
            timed_out: false,
            output: if failed {
                "down failed".into()
            } else {
                String::new()
            },
            truncated: false,
        })
    }
}

/// Two repositories `app` and `lib` (each a clone of a bare origin) and a task folder with a
/// worktree of each on `feat/1-x`, one commit ahead and pushed.
struct Task {
    _tmp: TempDir,
    clones: Vec<PathBuf>,
    folder: PathBuf,
    repos: Vec<TaskRepo>,
}

impl Task {
    fn new(project: Option<&str>) -> Self {
        let tmp = TempDir::new().unwrap();
        let base = plain(&canonical(tmp.path()));
        let folder = base.join("tasks").join("t");
        std::fs::create_dir_all(&folder).unwrap();
        let mut clones = Vec::new();
        let mut repos = Vec::new();
        for name in ["app", "lib"] {
            let bare = format!("{name}.git");
            run(&base, &["init", "-q", "--bare", "-b", "main", &bare]);
            run(&base, &["clone", "-q", &bare, name]);
            let clone = base.join(name);
            run(&clone, &["checkout", "-q", "-b", "main"]);
            commit(&clone, "a.txt");
            if let Some(text) = project {
                std::fs::create_dir_all(clone.join(".poimen")).unwrap();
                std::fs::write(clone.join(PROJECT_FILE), text).unwrap();
                run(&clone, &["add", "."]);
                run(&clone, &["commit", "-q", "-m", "project"]);
            }
            run(&clone, &["push", "-q", "origin", "main"]);
            run(&clone, &["remote", "set-head", "origin", "main"]);
            let wt = folder.join(name);
            let wt_str = wt.to_string_lossy().into_owned();
            run(
                &clone,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "-b",
                    BRANCH,
                    &wt_str,
                    "origin/main",
                ],
            );
            commit(&wt, "work.txt");
            run(&wt, &["push", "-q", "origin", BRANCH]);
            repos.push(TaskRepo {
                owner: "o".into(),
                repo: name.into(),
                path: wt_str,
                branch: BRANCH.into(),
                base: "origin/main".into(),
            });
            clones.push(clone);
        }
        std::fs::write(folder.join(TASK_FILE), "{}\n").unwrap();
        Self {
            _tmp: tmp,
            clones,
            folder,
            repos,
        }
    }

    fn wt(&self, i: usize) -> PathBuf {
        PathBuf::from(&self.repos[i].path)
    }

    /// The trusted projects that trust the project file `text` at each clone.
    fn trust(&self, text: &str) -> BTreeMap<String, String> {
        self.clones
            .iter()
            .map(|c| (c.to_string_lossy().into_owned(), sha256_hex(text)))
            .collect()
    }

    /// A space with one terminal in the folder.
    fn space(&self) -> FakeSpaces {
        FakeSpaces {
            snapshot: Snapshot {
                spaces: vec![Space {
                    space_id: "w1".into(),
                    cwd: Some(self.folder.to_string_lossy().into_owned()),
                    ..Space::default()
                }],
                terminals: vec![Terminal {
                    space_id: "w1".into(),
                    cwd: Some(self.wt(0).to_string_lossy().into_owned()),
                    ..Terminal::default()
                }],
                ..Snapshot::default()
            },
            ..FakeSpaces::default()
        }
    }

    fn cleanup_with(
        &self,
        merged: &MergedOf<'_>,
        projects: &BTreeMap<String, String>,
        spaces: &FakeSpaces,
        confirmed: Confirmed,
        runner: &Runner,
    ) -> Report {
        let trust = Trust {
            projects,
            records: &NONE,
        };
        self.cleanup_trusting(merged, trust, spaces, confirmed, runner)
    }

    fn cleanup_trusting(
        &self,
        merged: &MergedOf<'_>,
        trust: Trust<'_>,
        spaces: &FakeSpaces,
        confirmed: Confirmed,
        runner: &Runner,
    ) -> Report {
        cleanup(
            &self.folder,
            &self.repos,
            merged,
            trust,
            spaces,
            confirmed,
            runner,
        )
        .unwrap()
    }

    fn cleanup(&self, spaces: &FakeSpaces, confirmed: Confirmed) -> Report {
        self.cleanup_with(
            &all_merged,
            &BTreeMap::new(),
            spaces,
            confirmed,
            &Runner::default(),
        )
    }

    /// Nothing of the task was touched.
    fn assert_intact(&self) {
        assert!(self.folder.join(TASK_FILE).is_file());
        for (i, clone) in self.clones.iter().enumerate() {
            assert!(self.wt(i).is_dir());
            assert!(branch_exists(clone));
        }
    }
}

fn all_merged(r: &TaskRepo) -> Result<Option<u64>, String> {
    Ok(Some(if r.repo == "app" { 11 } else { 12 }))
}

#[test]
fn a_merged_clean_task_is_removed_with_its_branches_folder_and_space() {
    let task = Task::new(None);
    let spaces = task.space();
    let report = task.cleanup(&spaces, Confirmed::default());
    assert!(report.removed, "{report:?}");
    assert_eq!(report.reason, None);
    assert!(report.repos.iter().all(|r| r.removed && r.note.is_none()));
    assert!(!task.folder.exists());
    for clone in &task.clones {
        assert!(!branch_exists(clone));
    }
    assert_eq!(*spaces.closed.lock().unwrap(), ["w1"]);
}

#[test]
fn the_plan_lists_the_state_of_each_repository_and_touches_nothing() {
    let task = Task::new(None);
    commit(&task.wt(1), "local.txt");
    let merged = |r: &TaskRepo| -> Result<Option<u64>, String> {
        match r.repo.as_str() {
            "app" => Ok(Some(11)),
            _ => Err("gh is not installed".into()),
        }
    };
    let plan = plan(
        &task.folder,
        &task.repos,
        &merged,
        Trust {
            projects: &BTreeMap::new(),
            records: &NONE,
        },
        &task.space(),
    )
    .unwrap();
    let states: Vec<_> = plan
        .repos
        .iter()
        .map(|r| {
            (
                r.repo.as_str(),
                r.merged,
                r.merge_error.as_deref(),
                r.unpushed,
            )
        })
        .collect();
    assert_eq!(
        states,
        [
            ("app", Some(11), None, 0),
            ("lib", None, Some("gh is not installed"), 1),
        ]
    );
    assert_eq!(plan.blocked, None);
    assert_eq!(plan.spaces, ["w1"]);
    assert!(plan.refusal(Confirmed::default()).is_some());
    let all = Confirmed {
        unmerged: true,
        unpushed: true,
        skip_teardown: false,
    };
    assert_eq!(plan.refusal(all), None);
    task.assert_intact();
}

#[test]
fn a_dirty_repository_keeps_the_whole_task() {
    let task = Task::new(None);
    std::fs::write(task.wt(1).join("new.txt"), "x").unwrap();
    let spaces = task.space();
    let all = Confirmed {
        unmerged: true,
        unpushed: true,
        skip_teardown: true,
    };
    let report = task.cleanup(&spaces, all);
    assert!(!report.removed);
    assert_eq!(
        report.reason.as_deref(),
        Some("o/lib: it has uncommitted or untracked changes")
    );
    assert!(report.repos.iter().all(|r| !r.removed));
    assert_eq!(
        report.repos[1].note.as_deref(),
        Some("it has uncommitted or untracked changes")
    );
    assert!(spaces.closed.lock().unwrap().is_empty());
    task.assert_intact();
}

#[test]
fn another_branch_checked_out_keeps_the_task() {
    let task = Task::new(None);
    run(&task.wt(0), &["checkout", "-q", "-b", "other"]);
    let report = task.cleanup(&task.space(), Confirmed::default());
    assert!(!report.removed);
    assert_eq!(
        report.reason.as_deref(),
        Some("o/app: it has another branch checked out: other")
    );
    assert!(task.folder.join(TASK_FILE).is_file());
    assert!(task.wt(0).is_dir() && task.wt(1).is_dir());
}

#[test]
fn an_unmerged_branch_needs_a_confirmation() {
    let task = Task::new(None);
    let spaces = task.space();
    let merged = |r: &TaskRepo| Ok((r.repo == "app").then_some(11));
    let runner = Runner::default();
    let trusted = BTreeMap::new();
    let report = task.cleanup_with(&merged, &trusted, &spaces, Confirmed::default(), &runner);
    assert_eq!(
        report.reason.as_deref(),
        Some("the branch is not merged in every repository")
    );
    task.assert_intact();
    let confirmed = Confirmed {
        unmerged: true,
        ..Confirmed::default()
    };
    let report = task.cleanup_with(&merged, &trusted, &spaces, confirmed, &runner);
    assert!(report.removed, "{report:?}");
    assert!(!task.folder.exists());
}

#[test]
fn unpushed_commits_need_a_confirmation_and_keep_their_branch() {
    let task = Task::new(None);
    commit(&task.wt(0), "local.txt");
    let spaces = task.space();
    let report = task.cleanup(&spaces, Confirmed::default());
    assert_eq!(
        report.reason.as_deref(),
        Some("a repository has commits on no remote branch")
    );
    task.assert_intact();
    let confirmed = Confirmed {
        unpushed: true,
        ..Confirmed::default()
    };
    let report = task.cleanup(&spaces, confirmed);
    assert!(report.removed, "{report:?}");
    assert_eq!(
        report.repos[0].note.as_deref(),
        Some("branch feat/1-x kept: 1 commit(s) on no remote branch")
    );
    assert!(branch_exists(&task.clones[0]));
    assert!(!branch_exists(&task.clones[1]));
    assert!(!task.wt(0).exists());
}

#[test]
fn the_teardown_of_each_trusted_repository_runs_before_the_removal() {
    let text = r#"{"teardown":"make down"}"#;
    let task = Task::new(Some(text));
    let runner = Runner::default();
    let spaces = task.space();
    let trusted = task.trust(text);
    let report = task.cleanup_with(
        &all_merged,
        &trusted,
        &spaces,
        Confirmed::default(),
        &runner,
    );
    assert!(report.removed, "{report:?}");
    assert_eq!(*runner.ran.borrow(), [task.wt(0), task.wt(1)]);
}

#[test]
fn a_failing_teardown_keeps_every_worktree() {
    let text = r#"{"teardown":"make down"}"#;
    let task = Task::new(Some(text));
    let runner = Runner {
        fail: Some(task.wt(1)),
        ..Runner::default()
    };
    let spaces = task.space();
    let trusted = task.trust(text);
    let report = task.cleanup_with(
        &all_merged,
        &trusted,
        &spaces,
        Confirmed::default(),
        &runner,
    );
    assert!(!report.removed);
    assert_eq!(report.reason.as_deref(), Some("o/lib: the teardown failed"));
    assert!(
        report.repos[1]
            .note
            .as_deref()
            .unwrap()
            .contains("down failed")
    );
    assert!(spaces.closed.lock().unwrap().is_empty());
    task.assert_intact();
}

#[test]
fn a_teardown_that_leaves_files_keeps_the_task() {
    let text = r#"{"teardown":"make down"}"#;
    let task = Task::new(Some(text));
    let runner = Runner {
        dirty: true,
        ..Runner::default()
    };
    let spaces = task.space();
    let trusted = task.trust(text);
    let report = task.cleanup_with(
        &all_merged,
        &trusted,
        &spaces,
        Confirmed::default(),
        &runner,
    );
    assert!(!report.removed);
    assert_eq!(
        report.reason.as_deref(),
        Some("o/app: it has uncommitted or untracked changes")
    );
    task.assert_intact();
}

#[test]
fn an_untrusted_teardown_runs_nothing_unless_skipped() {
    let text = r#"{"teardown":"make down"}"#;
    let task = Task::new(Some(text));
    let runner = Runner::default();
    let spaces = task.space();
    let trusted = BTreeMap::new();
    let report = task.cleanup_with(
        &all_merged,
        &trusted,
        &spaces,
        Confirmed::default(),
        &runner,
    );
    assert_eq!(report.plan.repos[0].teardown, "untrusted");
    assert_eq!(
        report.reason.as_deref(),
        Some("a teardown cannot run: its project file is not trusted")
    );
    task.assert_intact();
    let skip = Confirmed {
        skip_teardown: true,
        ..Confirmed::default()
    };
    let report = task.cleanup_with(&all_merged, &trusted, &spaces, skip, &runner);
    assert!(report.removed, "{report:?}");
    assert!(runner.ran.borrow().is_empty());
}

#[test]
fn a_space_with_terminals_outside_the_folder_keeps_the_task() {
    let task = Task::new(None);
    let mut spaces = task.space();
    spaces.snapshot.terminals.push(Terminal {
        space_id: "w1".into(),
        cwd: Some(task.clones[0].to_string_lossy().into_owned()),
        ..Terminal::default()
    });
    let report = task.cleanup(&spaces, Confirmed::default());
    assert_eq!(
        report.reason.as_deref(),
        Some("space w1 also has terminals outside the task folder")
    );
    task.assert_intact();
}

#[test]
fn a_failed_space_close_keeps_the_task() {
    let task = Task::new(None);
    let spaces = FakeSpaces {
        fail: true,
        ..task.space()
    };
    let report = task.cleanup(&spaces, Confirmed::default());
    assert_eq!(
        report.reason.as_deref(),
        Some("space w1 could not be closed: boom")
    );
    task.assert_intact();
}

#[test]
fn another_file_in_the_task_folder_keeps_the_task() {
    let task = Task::new(None);
    std::fs::write(task.folder.join("notes.md"), "x").unwrap();
    let report = task.cleanup(&task.space(), Confirmed::default());
    assert_eq!(
        report.reason.as_deref(),
        Some("the task folder has another entry: notes.md; it is not removed")
    );
    task.assert_intact();
    assert!(task.folder.join("notes.md").is_file());
}

#[test]
fn a_worktree_outside_the_folder_is_never_removed() {
    let mut task = Task::new(None);
    task.repos[1].path = task.clones[1].to_string_lossy().into_owned();
    let report = task.cleanup(&task.space(), Confirmed::default());
    assert!(!report.removed);
    assert_eq!(
        report.plan.repos[1].blocked.as_deref(),
        Some("its worktree is not inside the task folder")
    );
    assert!(task.clones[1].is_dir() && task.wt(0).is_dir());
}

#[test]
fn a_worktree_removed_by_hand_does_not_keep_the_task() {
    let task = Task::new(None);
    let wt = task.repos[1].path.clone();
    run(&task.clones[1], &["worktree", "remove", &wt]);
    let report = task.cleanup(&task.space(), Confirmed::default());
    assert!(report.removed, "{report:?}");
    assert!(report.plan.repos[1].gone);
    assert_eq!(
        report.repos[1].note.as_deref(),
        Some("its worktree was gone already")
    );
    assert!(!task.folder.exists());
}

/// The trusted clone path differs from the path git prints for it (on Windows forward slashes;
/// here a symlink git resolves): the trust at that path still runs the teardown.
#[cfg(unix)]
#[test]
fn trust_at_another_spelling_of_the_clone_path_runs_the_teardown() {
    let text = r#"{"teardown":"make down"}"#;
    let task = Task::new(Some(text));
    let trusted: BTreeMap<String, String> = task
        .clones
        .iter()
        .map(|c| {
            let link =
                c.with_file_name(format!("link-{}", c.file_name().unwrap().to_string_lossy()));
            std::os::unix::fs::symlink(c, &link).unwrap();
            (link.to_string_lossy().into_owned(), sha256_hex(text))
        })
        .collect();
    let runner = Runner::default();
    let report = task.cleanup_with(
        &all_merged,
        &trusted,
        &task.space(),
        Confirmed::default(),
        &runner,
    );
    assert!(report.removed, "{report:?}");
    assert_eq!(*runner.ran.borrow(), [task.wt(0), task.wt(1)]);
}

/// Native Windows has no sandbox, so no such record.
#[cfg(unix)]
#[test]
fn the_teardown_where_a_sandboxed_agent_wrote_is_skipped_after_a_confirmation() {
    use crate::sandbox_roots::{Roots, load_from, record};
    let text = r#"{"teardown":"make down"}"#;
    let task = Task::new(Some(text));
    let settings = task.folder.with_file_name("settings");
    let roots = Roots {
        common: Vec::new(),
        write: vec![task.wt(0)],
    };
    record(&settings, &task.wt(0), roots, Vec::new()).unwrap();
    let (runner, spaces, trusted) = (Runner::default(), task.space(), task.trust(text));
    let clean = |skip_teardown| {
        let confirmed = Confirmed {
            skip_teardown,
            ..Confirmed::default()
        };
        let trust = Trust {
            projects: &trusted,
            records: &load_from(&settings),
        };
        task.cleanup_trusting(&all_merged, trust, &spaces, confirmed, &runner)
    };
    let report = clean(false);
    let states: Vec<_> = report.plan.repos.iter().map(|r| r.teardown).collect();
    assert_eq!(states, ["sandboxed", "run"]);
    let reason = report.reason.unwrap();
    assert!(reason.contains("a sandboxed agent"), "{reason}");
    task.assert_intact();
    assert!(runner.ran.borrow().is_empty());
    let report = clean(true);
    assert!(report.removed, "{report:?}");
    assert_eq!(runner.ran.borrow().len(), 1);
}
