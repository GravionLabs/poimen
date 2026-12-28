//! "Clean up merged tasks": the worktrees of fork pull requests and the local branches whose
//! content is in the base (squash merges).

use super::cleanup_tests::FakeBackend;
use super::tests::{Fixture, run};
use super::*;
use crate::sandbox_roots::NONE;
use crate::worktree_cleanup::{Origin, has_content};
use std::time::Duration;

impl Fixture {
    /// Squash-merges `commit` into `into` of `origin`.
    fn squash(&self, commit: &str, into: &str) {
        let seed = self.base.join("seed");
        run(&seed, &["fetch", "-q", "origin"]);
        run(
            &seed,
            &["checkout", "-q", "-B", into, &format!("origin/{into}")],
        );
        run(&seed, &["merge", "--squash", commit]);
        run(&seed, &["commit", "-m", "squashed"]);
        run(&seed, &["push", "origin", into]);
    }

    /// The worktree of task `nr` with a commit, pushed as the head of pull request `100 + nr`.
    fn task_pull(&self, nr: u64) -> (PathBuf, String) {
        let wt = self.task(nr);
        let file = format!("task-{nr}.txt");
        std::fs::write(wt.join(file), "t").unwrap();
        run(&wt, &["add", "."]);
        run(&wt, &["commit", "-m", "task change"]);
        let pull = format!("HEAD:refs/pull/{}/head", 100 + nr);
        run(&wt, &["push", "origin", "HEAD", &pull]);
        let sha = run(&wt, &["rev-parse", "HEAD"]);
        (wt, sha)
    }

    /// Deletes the remote branch of task `nr`, as GitHub does after a merge, and prunes.
    fn delete_remote_branch(&self, nr: u64) {
        let branch = format!("feat/{nr}-x");
        run(
            &self.base.join("seed"),
            &["push", "origin", "--delete", &branch],
        );
        run(&self.repo, &["fetch", "-q", "--prune", "origin"]);
    }

    /// The worktree `../app-pr<nr>` of a pull request from a fork, on `pr/<nr>`.
    fn fork_worktree(&self, nr: u64) -> (PathBuf, String) {
        let sha = self.fork_pull(nr, &format!("fork-{nr}.txt"));
        let repo = self.repo.to_str().unwrap();
        let wt = pr_worktree(repo, nr, Some("patch-1"), "../{repo}-{nr}").unwrap();
        assert_eq!(wt.branch, format!("pr/{nr}"));
        (PathBuf::from(wt.path), sha)
    }

    /// Cleans up with pull request `107` of task 7 merged and returns the note of its branch,
    /// which must be kept.
    fn kept_note(&self) -> String {
        let report = self.clean(&Fixture::merged(&[7]), &FakeBackend::default(), None);
        assert_eq!(report.removed.len(), 1, "{report:?}");
        assert!(!report.removed[0].branch_deleted, "{report:?}");
        assert!(self.branches().contains("feat/7-x"));
        report.removed[0].note.clone().unwrap()
    }
}

fn pull(branch: &str, number: u64) -> MergedPr {
    MergedPr {
        branch: branch.into(),
        number,
        head: None,
    }
}

#[test]
fn the_worktree_of_a_merged_fork_pull_request_is_removed_with_its_branch() {
    let f = Fixture::new(true);
    let (wt, sha) = f.fork_worktree(12);
    f.squash(&sha, "release/next");
    // Another fork's pull request has the same head branch name.
    let merged = [pull("patch-1", 13), pull("patch-1", 12)];
    let report = f.clean(&merged, &FakeBackend::default(), None);
    assert_eq!(report.left, vec![]);
    assert_eq!(report.removed.len(), 1, "{report:?}");
    assert_eq!(report.removed[0].pr, 12);
    assert_eq!(report.removed[0].note, None);
    assert!(report.removed[0].branch_deleted);
    assert!(!wt.exists());
    assert!(!f.branches().contains("pr/12"));
}

#[test]
fn a_dirty_fork_worktree_is_left() {
    let f = Fixture::new(true);
    let (wt, _) = f.fork_worktree(12);
    std::fs::write(wt.join("new.txt"), "n").unwrap();
    let report = f.clean(&[pull("patch-1", 12)], &FakeBackend::default(), None);
    assert!(report.removed.is_empty(), "{report:?}");
    assert_eq!(
        report.left[0].reason,
        "it has uncommitted or untracked changes"
    );
    assert!(wt.join("new.txt").exists());
}

#[test]
fn a_branch_with_several_merged_pull_requests_is_matched_to_the_highest_number() {
    let merged = [
        pull("feat/7-x", 3),
        pull("feat/7-x", 107),
        pull("feat/7-x", 50),
    ];
    // "Clean up task…" of a multi-repo task asks this.
    assert_eq!(
        merged_head(&merged, "feat/7-x").map(|p| p.number),
        Some(107)
    );
    assert_eq!(merged_head(&merged, "feat/8-x"), None);
    let f = Fixture::new(true);
    f.task(7);
    let report = f.clean(&merged, &FakeBackend::default(), None);
    assert_eq!(report.removed[0].pr, 107);
}

#[test]
fn a_squash_merged_branch_is_deleted_for_both_bases() {
    for base in ["release/next", "main"] {
        let f = Fixture::new(true);
        let (wt, sha) = f.task_pull(7);
        f.squash(&sha, base);
        f.delete_remote_branch(7);
        let report = f.clean(&Fixture::merged(&[7]), &FakeBackend::default(), None);
        assert_eq!(report.removed.len(), 1, "{base}: {report:?}");
        assert_eq!(report.removed[0].note, None, "{base}");
        assert!(report.removed[0].branch_deleted, "{base}");
        assert!(!wt.exists());
        assert!(!f.branches().contains("feat/7-x"), "{base}");
    }
}

#[test]
fn a_branch_with_a_commit_after_the_merged_pull_request_is_kept() {
    let f = Fixture::new(true);
    let (wt, sha) = f.task_pull(7);
    f.squash(&sha, "release/next");
    f.delete_remote_branch(7);
    std::fs::write(wt.join("later.txt"), "l").unwrap();
    run(&wt, &["add", "."]);
    run(&wt, &["commit", "-m", "later"]);
    assert_eq!(
        f.kept_note(),
        "branch kept: 1 commit(s) after merged pull request #107, on no remote branch"
    );
}

#[test]
fn a_branch_with_a_change_the_base_does_not_have_is_kept() {
    let f = Fixture::new(true);
    f.task_pull(7);
    f.delete_remote_branch(7);
    assert_eq!(
        f.kept_note(),
        "branch kept: it has a change that is not in the base"
    );
}

/// Pull request `107` of task 7 as Azure DevOps names it: with its head, which `origin` has no
/// ref for.
fn named(head: &str) -> [MergedPr; 1] {
    [MergedPr {
        head: Some(head.into()),
        ..pull("feat/7-x", 107)
    }]
}

/// The worktree of task 7, squash-merged, without `refs/pull/107/head` in `origin`.
fn squashed_without_pull_ref(f: &Fixture) -> (PathBuf, String) {
    let (wt, sha) = f.task_pull(7);
    f.squash(&sha, "release/next");
    f.delete_remote_branch(7);
    let origin = f.base.join("origin.git");
    run(&origin, &["update-ref", "-d", "refs/pull/107/head"]);
    (wt, sha)
}

#[test]
fn a_squash_merged_branch_with_a_named_head_is_deleted_without_a_pull_ref() {
    let f = Fixture::new(true);
    let (wt, sha) = squashed_without_pull_ref(&f);
    let report = f.clean(&named(&sha), &FakeBackend::default(), None);
    assert_eq!(report.removed.len(), 1, "{report:?}");
    assert_eq!(report.removed[0].note, None);
    assert!(report.removed[0].branch_deleted);
    assert!(!wt.exists());
    assert!(!f.branches().contains("feat/7-x"));
}

#[test]
fn a_named_head_that_is_not_in_the_repository_keeps_the_branch() {
    let f = Fixture::new(true);
    // `origin` has the pull ref: it is not asked for it.
    let (wt, sha) = f.task_pull(7);
    f.squash(&sha, "release/next");
    f.delete_remote_branch(7);
    let report = f.clean(
        &named("0123456789abcdef0123456789abcdef01234567"),
        &FakeBackend::default(),
        None,
    );
    assert_eq!(
        report.removed[0].note.as_deref(),
        Some(
            "branch kept: the head of pull request #107 (commit 0123456789ab) is not in this \
             repository"
        )
    );
    assert!(!wt.exists());
    assert!(f.branches().contains("feat/7-x"));
}

#[test]
fn a_commit_after_the_named_head_keeps_the_branch() {
    let f = Fixture::new(true);
    let (wt, sha) = squashed_without_pull_ref(&f);
    std::fs::write(wt.join("later.txt"), "l").unwrap();
    run(&wt, &["add", "."]);
    run(&wt, &["commit", "-m", "later"]);
    let report = f.clean(&named(&sha), &FakeBackend::default(), None);
    assert_eq!(
        report.removed[0].note.as_deref(),
        Some("branch kept: 1 commit(s) after merged pull request #107, on no remote branch")
    );
    assert!(f.branches().contains("feat/7-x"));
}

#[test]
fn a_named_head_whose_change_no_base_has_keeps_the_branch() {
    let f = Fixture::new(true);
    let (_, sha) = f.task_pull(7);
    f.delete_remote_branch(7);
    let report = f.clean(&named(&sha), &FakeBackend::default(), None);
    assert_eq!(
        report.removed[0].note.as_deref(),
        Some("branch kept: it has a change that is not in the base")
    );
    assert!(f.branches().contains("feat/7-x"));
}

#[test]
fn a_pull_request_head_that_cannot_be_fetched_keeps_the_branch_and_the_cleanup_goes_on() {
    let f = Fixture::new(true);
    let (lost, sha) = f.task_pull(7);
    f.squash(&sha, "release/next");
    f.delete_remote_branch(7);
    let (other, sha) = f.task_pull(8);
    f.squash(&sha, "release/next");
    f.delete_remote_branch(8);
    let origin = f.base.join("origin.git");
    run(&origin, &["update-ref", "-d", "refs/pull/107/head"]);
    let report = f.clean(&Fixture::merged(&[7, 8]), &FakeBackend::default(), None);
    assert_eq!(report.removed.len(), 2, "{report:?}");
    assert!(!lost.exists() && !other.exists());
    let of = |pr| report.removed.iter().find(|r| r.pr == pr).unwrap();
    assert_eq!(
        of(107).note.as_deref(),
        Some(
            "branch kept: the head of pull request #107 could not be fetched: \
             origin has no refs/pull/107/head"
        )
    );
    assert!(of(108).branch_deleted);
    assert!(f.branches().contains("feat/7-x"));
    assert!(!f.branches().contains("feat/8-x"));
}

#[test]
fn an_unreachable_origin_keeps_the_branch() {
    let f = Fixture::new(true);
    f.task_pull(7);
    f.delete_remote_branch(7);
    let gone = f.base.join("gone");
    run(
        &f.repo,
        &["remote", "set-url", "origin", gone.to_str().unwrap()],
    );
    let note = f.kept_note();
    assert!(
        note.starts_with("branch kept: the head of pull request #107 could not be fetched: "),
        "{note}"
    );
}

#[test]
fn a_base_that_cannot_be_fetched_keeps_the_branch() {
    let f = Fixture::new(true);
    let (_, sha) = f.task_pull(7);
    f.squash(&sha, "release/next");
    f.delete_remote_branch(7);
    // A ref below the tracking ref: git cannot write `origin/release/next`.
    let tracking = "refs/remotes/origin/release/next";
    run(&f.repo, &["update-ref", "-d", tracking]);
    run(
        &f.repo,
        &["update-ref", &format!("{tracking}/blocked"), "main"],
    );
    let note = f.kept_note();
    assert!(
        note.starts_with("branch kept: origin/release/next could not be fetched: "),
        "{note}"
    );
}

#[test]
fn origin_has_a_time_limit_and_is_asked_for_a_base_once() {
    let f = Fixture::new(true);
    let (_, sha) = f.task_pull(7);
    let slow = Origin::new(&NONE, &f.repo, Duration::ZERO).holds(
        &pull("feat/7-x", 107),
        &sha,
        Some("main"),
    );
    assert!(slow.unwrap_err().contains("did not answer in time"));

    let mut origin = Origin::new(&NONE, &f.repo, Duration::from_secs(60));
    assert_eq!(origin.fetch_base("release/next"), Ok(()));
    let gone = f.base.join("gone");
    run(
        &f.repo,
        &["remote", "set-url", "origin", gone.to_str().unwrap()],
    );
    assert_eq!(origin.fetch_base("release/next"), Ok(()));
    assert!(origin.fetch_base("main").is_err());
}

#[test]
fn a_git_without_merge_tree_write_tree_cannot_compare() {
    let old = |args: &[&str]| -> Result<String, String> {
        if args.contains(&"merge-tree") {
            Err("unknown option".into())
        } else {
            Ok("tree".into())
        }
    };
    assert_eq!(has_content(&old, "base", "head"), None);
}

#[test]
fn a_cleanup_command_and_the_teardown_do_not_run_for_a_pr_branch() {
    let f = Fixture::new(true);
    let (wt, _) = f.fork_worktree(12);
    let torn_down = std::cell::Cell::new(false);
    let teardown = |_: &Path| -> Result<(), String> {
        torn_down.set(true);
        Ok(())
    };
    let report = cleanup(
        &NONE,
        &f.repo,
        &[pull("patch-1", 12)],
        &CleanupMode::Command(crate::tasks::CommandSpec::Shell("touch ran".into())),
        &FakeBackend::default(),
        None,
        Some(&teardown),
    )
    .unwrap();
    assert!(report.removed.is_empty(), "{report:?}");
    assert_eq!(report.left[0].reason, "the branch name has no issue number");
    assert!(!torn_down.get() && !f.repo.join("ran").exists());
    assert!(wt.exists());
}
