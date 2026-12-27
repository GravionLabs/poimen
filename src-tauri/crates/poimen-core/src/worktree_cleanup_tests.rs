//! "Clean up merged tasks" (`cleanup`) and the merged pull requests it takes.

use super::tests::{Fixture, run};
use super::*;
use crate::snapshot::{Snapshot, Space, Terminal};
use crate::worktree_cleanup::default_branch;
use std::sync::Mutex;

/// Records `close_space` calls; `fail` makes them fail with `boom`.
#[derive(Default)]
pub(super) struct FakeBackend {
    snapshot: Mutex<Snapshot>,
    calls: Mutex<Vec<String>>,
    fail: Mutex<bool>,
}

impl FakeBackend {
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn fail_on(&self, _prefix: &str) {
        *self.fail.lock().unwrap() = true;
    }
}

impl Spaces for FakeBackend {
    fn view(&self) -> Result<Snapshot, String> {
        Ok(self.snapshot.lock().unwrap().clone())
    }
    fn close_space(&self, id: &str) -> Result<(), String> {
        if *self.fail.lock().unwrap() {
            return Err("boom".into());
        }
        self.calls.lock().unwrap().push(format!("close_space {id}"));
        Ok(())
    }
}

impl Fixture {
    /// A task worktree `../app-<nr>` on `feat/<nr>-x`, pushed to origin.
    pub(super) fn task(&self, nr: u64) -> PathBuf {
        let path = self.base.join(format!("app-{nr}"));
        let branch = format!("feat/{nr}-x");
        run(
            &self.repo,
            &[
                "worktree",
                "add",
                "-b",
                &branch,
                path.to_str().unwrap(),
                "main",
            ],
        );
        run(&path, &["push", "-u", "origin", &branch]);
        path
    }

    pub(super) fn merged(nrs: &[u64]) -> Vec<MergedPr> {
        nrs.iter()
            .map(|n| MergedPr {
                branch: format!("feat/{n}-x"),
                number: 100 + n,
                head: None,
            })
            .collect()
    }

    pub(super) fn branches(&self) -> String {
        run(&self.repo, &["branch", "--format=%(refname:short)"])
    }

    pub(super) fn clean(
        &self,
        merged: &[MergedPr],
        backend: &FakeBackend,
        focused: Option<&str>,
    ) -> CleanupReport {
        cleanup(
            &self.repo,
            merged,
            &CleanupMode::Builtin,
            backend,
            focused,
            None,
        )
        .unwrap()
    }
}

fn panes_in(backend: &FakeBackend, panes: &[(&str, &Path)]) {
    let list: Vec<_> = panes
        .iter()
        .map(|(space, dir)| Terminal {
            space_id: (*space).to_owned(),
            cwd: Some(dir.to_str().unwrap().to_owned()),
            ..Terminal::default()
        })
        .collect();
    backend.snapshot.lock().unwrap().terminals = list;
}

#[test]
fn a_merged_clean_worktree_is_removed_with_its_branch() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let report = f.clean(&Fixture::merged(&[7]), &FakeBackend::default(), None);
    assert_eq!(report.left, vec![]);
    assert_eq!(report.removed.len(), 1);
    assert_eq!(report.removed[0].pr, 107);
    assert!(report.removed[0].branch_deleted);
    assert!(!wt.exists());
    assert!(!f.branches().contains("feat/7-x"));
}

#[test]
fn a_worktree_whose_pull_request_is_not_merged_is_untouched() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let other = f.task(8);
    let report = f.clean(&Fixture::merged(&[8]), &FakeBackend::default(), None);
    assert_eq!(report.removed.len(), 1);
    assert!(wt.exists() && !other.exists());
    assert!(f.branches().contains("feat/7-x"));
}

#[test]
fn a_detached_worktree_is_left_with_the_reason_and_not_removed() {
    let f = Fixture::new(true);
    let merged_wt = f.task(7);
    let detached = f.base.join("review");
    run(
        &f.repo,
        &[
            "worktree",
            "add",
            "--detach",
            detached.to_str().unwrap(),
            "feat/7-x",
        ],
    );
    // A detached main worktree is not a candidate and is not listed.
    run(&f.repo, &["checkout", "--detach"]);
    let report = f.clean(&Fixture::merged(&[7]), &FakeBackend::default(), None);
    assert_eq!(
        report.left,
        vec![Left {
            path: detached.to_string_lossy().into_owned(),
            branch: String::new(),
            pr: 0,
            reason: "kept: no branch, so no merged pull request can be matched".into(),
            command: String::new(),
        }]
    );
    assert_eq!(report.removed.len(), 1);
    assert!(detached.exists() && !merged_wt.exists());
}

#[test]
fn uncommitted_changes_leave_the_worktree_with_reason_and_command() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    std::fs::write(wt.join("a.txt"), "changed").unwrap();
    let report = f.clean(&Fixture::merged(&[7]), &FakeBackend::default(), None);
    assert!(report.removed.is_empty());
    assert_eq!(report.left.len(), 1);
    assert!(report.left[0].reason.contains("uncommitted"));
    assert!(report.left[0].command.contains("git worktree remove"));
    assert!(report.left[0].command.contains("feat/7-x"));
    assert_eq!(
        std::fs::read_to_string(wt.join("a.txt")).unwrap(),
        "changed"
    );
    assert!(f.branches().contains("feat/7-x"));
}

#[test]
fn untracked_files_leave_the_worktree() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    std::fs::write(wt.join("new.txt"), "n").unwrap();
    let report = f.clean(&Fixture::merged(&[7]), &FakeBackend::default(), None);
    assert_eq!(report.left.len(), 1);
    assert!(wt.join("new.txt").exists());
}

#[test]
fn untracked_files_hidden_by_the_git_config_leave_the_worktree() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    run(&f.repo, &["config", "status.showUntrackedFiles", "no"]);
    std::fs::write(wt.join("new.txt"), "n").unwrap();
    let report = f.clean(&Fixture::merged(&[7]), &FakeBackend::default(), None);
    assert!(report.removed.is_empty(), "{report:?}");
    assert_eq!(
        report.left[0].reason,
        "it has uncommitted or untracked changes"
    );
    assert!(wt.join("new.txt").exists());
}

#[test]
fn a_file_made_after_the_check_keeps_the_worktree_whatever_the_git_config_hides() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    run(&f.repo, &["config", "status.showUntrackedFiles", "no"]);
    // The teardown runs between the status check and the removal.
    let teardown = |dir: &Path| -> Result<(), String> {
        std::fs::write(dir.join("new.txt"), "n").map_err(|e| e.to_string())
    };
    let report = cleanup(
        &f.repo,
        &Fixture::merged(&[7]),
        &CleanupMode::Builtin,
        &FakeBackend::default(),
        None,
        Some(&teardown),
    )
    .unwrap();
    assert!(report.removed.is_empty(), "{report:?}");
    assert!(
        report.left[0].reason.contains("untracked"),
        "{:?}",
        report.left
    );
    assert!(wt.join("new.txt").exists());
}

#[test]
fn an_unpushed_commit_removes_the_worktree_but_keeps_the_branch() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    std::fs::write(wt.join("c.txt"), "c").unwrap();
    run(&wt, &["add", "."]);
    run(&wt, &["commit", "-m", "local only"]);
    let report = f.clean(&Fixture::merged(&[7]), &FakeBackend::default(), None);
    assert_eq!(report.removed.len(), 1);
    assert!(!report.removed[0].branch_deleted);
    let note = report.removed[0].note.as_deref().unwrap();
    assert!(
        note.contains("the head of pull request #107 could not be fetched"),
        "{note}"
    );
    assert!(!wt.exists());
    assert!(f.branches().contains("feat/7-x"), "commits are kept");
}

#[test]
fn protected_branches_are_never_removed_or_deleted() {
    let f = Fixture::new(true);
    for branch in ["release/next", "master"] {
        let dir = f.base.join(branch.replace('/', "-"));
        run(
            &f.repo,
            &[
                "worktree",
                "add",
                "-b",
                branch,
                dir.to_str().unwrap(),
                "origin/main",
            ],
        );
        // Local-only branches: protection must not depend on the remote state.
    }
    let merged: Vec<_> = ["release/next", "master", "main"]
        .iter()
        .enumerate()
        .map(|(i, b)| MergedPr {
            branch: (*b).into(),
            number: i as u64 + 1,
            head: None,
        })
        .collect();
    let report = f.clean(&merged, &FakeBackend::default(), None);
    assert!(report.removed.is_empty(), "{report:?}");
    assert_eq!(report.left.len(), 2, "the main worktree is not listed");
    assert!(report.left.iter().all(|l| l.reason.contains("protected")));
    let branches = f.branches();
    assert!(branches.contains("release/next") && branches.contains("master"));
    assert!(f.base.join("release-next").exists());
}

#[test]
fn the_default_branch_of_origin_is_protected() {
    let f = Fixture::new(true);
    run(&f.repo, &["checkout", "-q", "-b", "develop"]);
    run(&f.repo, &["push", "origin", "develop"]);
    run(&f.repo, &["checkout", "-q", "main"]);
    run(
        &f.repo,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/develop",
        ],
    );
    assert_eq!(default_branch(&f.repo), Some("develop".into()));
    let dir = f.base.join("dev");
    run(
        &f.repo,
        &["worktree", "add", dir.to_str().unwrap(), "develop"],
    );
    let merged = vec![MergedPr {
        branch: "develop".into(),
        number: 1,
        head: None,
    }];
    let report = f.clean(&merged, &FakeBackend::default(), None);
    assert!(dir.exists());
    assert_eq!(report.left.len(), 1);
    assert!(is_protected("develop", Some("develop")));
    assert!(!is_protected("feat/1-x", Some("develop")));
}

#[test]
fn the_focused_space_keeps_its_worktree() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let backend = FakeBackend::default();
    panes_in(&backend, &[("w3", &wt)]);
    let report = f.clean(&Fixture::merged(&[7]), &backend, Some("w3"));
    assert!(wt.exists());
    assert!(report.left[0].reason.contains("focused"));
    assert!(!backend.calls().iter().any(|c| c.starts_with("close_space")));
}

#[test]
fn the_space_of_a_removed_worktree_is_closed_before_the_removal() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let nested = wt.join("src");
    std::fs::create_dir_all(&nested).unwrap();
    let main_space = f.repo.clone();
    let backend = FakeBackend::default();
    panes_in(
        &backend,
        &[("w2", &wt), ("w2", &nested), ("w1", &main_space)],
    );
    let report = f.clean(&Fixture::merged(&[7]), &backend, Some("w1"));
    assert_eq!(report.removed.len(), 1);
    let closes: Vec<_> = backend
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("close_space"))
        .collect();
    assert_eq!(closes, vec!["close_space w2".to_owned()]);
}

#[test]
fn a_space_with_terminals_outside_the_worktree_is_not_closed() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let backend = FakeBackend::default();
    panes_in(&backend, &[("w2", &wt), ("w2", &f.repo)]);
    let report = f.clean(&Fixture::merged(&[7]), &backend, None);
    assert!(wt.exists());
    assert!(report.left[0].reason.contains("outside"));
    assert!(!backend.calls().iter().any(|c| c.starts_with("close_space")));
}

/// A snapshot of the poimen backend: spaces in `(id, dir)` without any terminal.
fn empty_spaces_in(backend: &FakeBackend, spaces: &[(&str, &Path)]) {
    let list: Vec<_> = spaces
        .iter()
        .map(|(id, dir)| Space {
            space_id: (*id).to_owned(),
            cwd: Some(dir.to_str().unwrap().to_owned()),
            ..Space::default()
        })
        .collect();
    backend.snapshot.lock().unwrap().spaces = list;
}

#[test]
fn a_space_without_terminals_in_the_worktree_is_closed() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let backend = FakeBackend::default();
    empty_spaces_in(&backend, &[("s2", &wt), ("s1", &f.repo)]);
    let report = f.clean(&Fixture::merged(&[7]), &backend, None);
    assert_eq!(report.removed.len(), 1, "{report:?}");
    let closes: Vec<_> = backend
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("close_space"))
        .collect();
    assert_eq!(closes, vec!["close_space s2".to_owned()]);
}

#[test]
fn a_space_in_the_worktree_with_terminals_outside_is_not_closed() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let backend = FakeBackend::default();
    empty_spaces_in(&backend, &[("s2", &wt)]);
    panes_in(&backend, &[("s2", &f.repo)]);
    f.clean(&Fixture::merged(&[7]), &backend, None);
    assert!(!backend.calls().iter().any(|c| c.starts_with("close_space")));
}

#[test]
fn a_focused_space_without_terminals_keeps_its_worktree() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let backend = FakeBackend::default();
    empty_spaces_in(&backend, &[("s2", &wt)]);
    let report = f.clean(&Fixture::merged(&[7]), &backend, Some("s2"));
    assert!(wt.exists());
    assert!(report.left[0].reason.contains("focused"));
    assert!(!backend.calls().iter().any(|c| c.starts_with("close_space")));
}

#[test]
fn a_dirty_worktree_keeps_its_space_open() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    std::fs::write(wt.join("new.txt"), "n").unwrap();
    let backend = FakeBackend::default();
    panes_in(&backend, &[("w2", &wt)]);
    f.clean(&Fixture::merged(&[7]), &backend, None);
    assert!(!backend.calls().iter().any(|c| c.starts_with("close_space")));
}

#[test]
fn a_failed_space_close_leaves_the_worktree() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let backend = FakeBackend::default();
    panes_in(&backend, &[("w2", &wt)]);
    backend.fail_on("close_space");
    let report = f.clean(&Fixture::merged(&[7]), &backend, None);
    assert!(wt.exists());
    assert!(report.left[0].reason.contains("could not be closed"));
}

#[test]
fn teardown_runs_in_the_worktree_before_the_removal() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let seen = std::cell::RefCell::new(vec![]);
    let teardown = |dir: &Path| -> Result<(), String> {
        seen.borrow_mut().push((canonical(dir), dir.exists()));
        Ok(())
    };
    let report = cleanup(
        &f.repo,
        &Fixture::merged(&[7]),
        &CleanupMode::Builtin,
        &FakeBackend::default(),
        None,
        Some(&teardown),
    )
    .unwrap();
    assert_eq!(report.removed.len(), 1, "{report:?}");
    assert_eq!(*seen.borrow(), vec![(canonical(&wt), true)]);
    assert!(!wt.exists());
}

#[test]
fn a_failing_teardown_stops_the_removal_and_shows_its_output() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let backend = FakeBackend::default();
    panes_in(&backend, &[("w2", &wt)]);
    let teardown = |_: &Path| -> Result<(), String> {
        Err("the teardown command failed (exit 1)\nboom".into())
    };
    let report = cleanup(
        &f.repo,
        &Fixture::merged(&[7]),
        &CleanupMode::Builtin,
        &backend,
        None,
        Some(&teardown),
    )
    .unwrap();
    assert!(report.removed.is_empty());
    assert_eq!(
        report.left[0].reason,
        "the teardown command failed (exit 1)\nboom"
    );
    assert!(wt.exists());
    assert!(f.branches().contains("feat/7-x"));
    assert!(!backend.calls().iter().any(|c| c.starts_with("close_space")));
}

#[test]
fn teardown_does_not_run_for_a_worktree_that_is_left_anyway() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    std::fs::write(wt.join("a.txt"), "changed").unwrap();
    let ran = std::cell::Cell::new(false);
    let teardown = |_: &Path| -> Result<(), String> {
        ran.set(true);
        Ok(())
    };
    let report = cleanup(
        &f.repo,
        &Fixture::merged(&[7]),
        &CleanupMode::Builtin,
        &FakeBackend::default(),
        None,
        Some(&teardown),
    )
    .unwrap();
    assert_eq!(report.left.len(), 1);
    assert!(!ran.get());
}

// POSIX shell command lines.
#[cfg(unix)]
#[test]
fn a_cleanup_command_replaces_the_built_in_removal() {
    let f = Fixture::new(true);
    let wt = f.task(7);
    let mode = CleanupMode::Command(crate::tasks::CommandSpec::Shell(
        "printf '%s-%s-%s' {pr} {nr} {branch} > cleanup.out".into(),
    ));
    let report = cleanup(
        &f.repo,
        &Fixture::merged(&[7]),
        &mode,
        &FakeBackend::default(),
        None,
        None,
    )
    .unwrap();
    assert_eq!(report.removed.len(), 1, "{report:?}");
    assert_eq!(
        std::fs::read_to_string(f.repo.join("cleanup.out")).unwrap(),
        "107-7-feat/7-x",
        "run in the repository root with expanded placeholders"
    );
    assert!(wt.exists(), "the command, not poimen, removes the worktree");
}

#[test]
fn an_argv_cleanup_runs_without_a_shell_and_each_element_stays_one_argument() {
    let f = Fixture::new(true);
    f.task(7);
    let mode = CleanupMode::Command(crate::tasks::CommandSpec::Argv(
        [
            "sh",
            "-c",
            "printf '%s|%s' \"$1\" \"$2\" > cleanup.out",
            "sh",
            "pr {pr};$(x)",
            "{branch}",
        ]
        .map(String::from)
        .to_vec(),
    ));
    let report = cleanup(
        &f.repo,
        &Fixture::merged(&[7]),
        &mode,
        &FakeBackend::default(),
        None,
        None,
    )
    .unwrap();
    assert_eq!(report.removed.len(), 1, "{report:?}");
    assert_eq!(
        std::fs::read_to_string(f.repo.join("cleanup.out")).unwrap(),
        "pr 107;$(x)|feat/7-x"
    );
}

// POSIX shell command lines.
#[cfg(unix)]
#[test]
fn a_failing_cleanup_command_leaves_the_worktree_with_its_command() {
    let f = Fixture::new(true);
    f.task(7);
    let mode = CleanupMode::Command(crate::tasks::CommandSpec::Shell(
        "echo boom >&2; exit 3 # {pr}".into(),
    ));
    let report = cleanup(
        &f.repo,
        &Fixture::merged(&[7]),
        &mode,
        &FakeBackend::default(),
        None,
        None,
    )
    .unwrap();
    assert!(report.removed.is_empty());
    assert!(
        report.left[0].reason.contains("exit 3): boom"),
        "{:?}",
        report.left
    );
    assert!(report.left[0].command.contains("107"));
}

#[test]
fn a_dirty_worktree_is_left_in_command_mode_and_the_command_does_not_run() {
    for untracked in [false, true] {
        let f = Fixture::new(true);
        let wt = f.task(7);
        let file = if untracked { "new.txt" } else { "a.txt" };
        std::fs::write(wt.join(file), "changed").unwrap();
        let backend = FakeBackend::default();
        panes_in(&backend, &[("w2", &wt)]);
        let report = cleanup(
            &f.repo,
            &Fixture::merged(&[7]),
            &CleanupMode::Command(crate::tasks::CommandSpec::Shell("touch ran".into())),
            &backend,
            None,
            None,
        )
        .unwrap();
        assert!(report.removed.is_empty(), "{report:?}");
        assert_eq!(report.left.len(), 1);
        assert!(report.left[0].reason.contains("uncommitted"));
        assert!(!f.repo.join("ran").exists(), "the command must not run");
        assert!(!backend.calls().iter().any(|c| c.starts_with("close_space")));
        assert!(wt.join(file).exists());
    }
}

#[test]
fn a_cleanup_command_needs_an_issue_number_in_the_branch() {
    let f = Fixture::new(true);
    let dir = f.base.join("odd");
    run(
        &f.repo,
        &[
            "worktree",
            "add",
            "-b",
            "odd",
            dir.to_str().unwrap(),
            "main",
        ],
    );
    let merged = vec![MergedPr {
        branch: "odd".into(),
        number: 1,
        head: None,
    }];
    let report = cleanup(
        &f.repo,
        &merged,
        &CleanupMode::Command(crate::tasks::CommandSpec::Shell("touch ran".into())),
        &FakeBackend::default(),
        None,
        None,
    )
    .unwrap();
    assert_eq!(report.left.len(), 1);
    assert!(!f.repo.join("ran").exists());
}

#[test]
fn issue_numbers_come_from_the_branch_name() {
    assert_eq!(issue_of_branch("feat/192-clean-up"), Some(192));
    assert_eq!(issue_of_branch("fix/7"), Some(7));
    assert_eq!(issue_of_branch("feat/7x-y"), None);
    assert_eq!(issue_of_branch("main"), None);
    assert_eq!(issue_of_branch("feat/no-number"), None);
}

#[test]
fn merged_pull_requests_are_parsed_and_each_is_kept() {
    let json = r#"[{"headRefName":"a","number":3},{"headRefName":"a","number":9},
        {"headRefName":"b","number":4},{"number":5}]"#;
    let got = parse_merged_prs(json).unwrap();
    assert_eq!(
        got,
        vec![
            MergedPr {
                branch: "a".into(),
                number: 3,
                head: None,
            },
            MergedPr {
                branch: "a".into(),
                number: 9,
                head: None,
            },
            MergedPr {
                branch: "b".into(),
                number: 4,
                head: None,
            },
        ]
    );
    assert!(parse_merged_prs("{}").is_err());
    assert!(parse_merged_prs("nope").is_err());
}

struct FakeGh(std::io::Result<crate::github::Output>);

impl crate::github::Runner for FakeGh {
    fn gh(&self, args: &[String]) -> std::io::Result<crate::github::Output> {
        assert_eq!(&args[..2], ["pr", "list"]);
        assert!(args.contains(&"o/r".to_owned()) && args.contains(&"merged".to_owned()));
        match &self.0 {
            Ok(o) => Ok(crate::github::Output {
                code: o.code,
                stdout: o.stdout.clone(),
                stderr: o.stderr.clone(),
            }),
            Err(e) => Err(std::io::Error::new(e.kind(), "x")),
        }
    }
    fn now(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

fn gh_repo() -> crate::github::Repo {
    crate::github::Repo::github_com("o", "r")
}

#[test]
fn the_gh_call_lists_merged_pull_requests_and_reports_failures() {
    let ok = FakeGh(Ok(crate::github::Output {
        code: Some(0),
        stdout: r#"[{"headRefName":"feat/1-x","number":2}]"#.into(),
        stderr: String::new(),
    }));
    assert_eq!(merged_prs(&ok, &gh_repo()).unwrap().len(), 1);
    let failed = FakeGh(Ok(crate::github::Output {
        code: Some(1),
        stdout: String::new(),
        stderr: "not logged in\n".into(),
    }));
    assert!(
        merged_prs(&failed, &gh_repo())
            .unwrap_err()
            .contains("not logged in")
    );
    let missing = FakeGh(Err(std::io::Error::from(std::io::ErrorKind::NotFound)));
    assert!(
        merged_prs(&missing, &gh_repo())
            .unwrap_err()
            .contains("not installed")
    );
}

/// The trusted `teardown` starts files of the worktree, and a cleanup command git: neither runs
/// where a sandboxed agent could write.
#[cfg(unix)]
#[test]
fn nothing_of_a_worktree_a_sandboxed_agent_wrote_runs_in_the_cleanup() {
    use crate::sandbox_roots::{Roots, record, with_dir};
    let f = Fixture::new(true);
    let (theirs, own) = (f.task(7), f.task(8));
    let settings = f.base.join("settings");
    let roots = Roots {
        common: vec![f.repo.join(".git")],
        write: vec![theirs.clone(), f.repo.join(".git")],
    };
    record(&settings, &theirs, roots, Vec::new()).unwrap();
    let ran = f.base.join("ran");
    let line = format!("basename \"$PWD\" >> '{}'", ran.display());
    let text = serde_json::json!({ "teardown": line }).to_string();
    std::fs::create_dir_all(f.repo.join(".poimen")).unwrap();
    std::fs::write(f.repo.join(".poimen/config.json"), &text).unwrap();
    let root = f.repo.to_string_lossy().into_owned();
    let trusted = [(root, crate::trust::sha256_hex(&text))].into();
    let clean = |modes: &crate::tasks::TaskModes| {
        with_dir(&settings, || {
            let merged = Fixture::merged(&[7, 8]);
            let spaces = FakeBackend::default();
            cleanup_merged(&f.repo, &merged, modes, &trusted, &spaces, None, false).unwrap()
        })
    };
    let report = clean(&crate::tasks::TaskModes::default());
    let removed: Vec<_> = report.removed.iter().map(|r| r.pr).collect();
    assert_eq!(removed, [108], "{report:?}");
    assert!(report.left[0].reason.contains("teardown did not run"));
    assert!(theirs.exists() && !own.exists());
    let name = own.file_name().unwrap().to_string_lossy();
    assert_eq!(std::fs::read_to_string(&ran).unwrap(), format!("{name}\n"));

    std::fs::remove_dir_all(f.repo.join(".poimen")).unwrap();
    std::fs::remove_file(&ran).unwrap();
    let mut modes = crate::tasks::TaskModes::default();
    modes.modes[0].cleanup = Some(crate::tasks::CommandSpec::Shell(line));
    let report = clean(&modes);
    assert!(
        report.left[0].reason.contains("cleanup command"),
        "{report:?}"
    );
    assert!(theirs.exists() && !ran.exists());
}
