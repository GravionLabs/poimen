use super::*;
use crate::sandbox_roots::NONE;
use crate::worktree::{git, git_ok};
use tempfile::TempDir;

fn run(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com"];
    all.extend(args);
    git(dir, &all).unwrap()
}

fn commit(dir: &Path, file: &str) {
    std::fs::write(dir.join(file), file).unwrap();
    run(dir, &["add", file]);
    run(dir, &["commit", "-m", file]);
}

struct Fixture {
    _tmp: TempDir,
    origin: PathBuf,
    repo: PathBuf,
    /// A linked worktree on the new branch `feat/x`.
    wt: PathBuf,
    start: String,
}

impl Fixture {
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let base = tmp.path().to_path_buf();
        let origin = base.join("origin.git");
        run(&base, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
        run(&base, &["clone", "-q", "origin.git", "app"]);
        let repo = base.join("app");
        run(&repo, &["checkout", "-q", "-b", "main"]);
        commit(&repo, "a.txt");
        run(&repo, &["push", "-q", "origin", "main"]);
        run(&repo, &["remote", "set-head", "origin", "main"]);
        let wt = base.join("wt");
        run(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feat/x",
                wt.to_str().unwrap(),
                "origin/main",
            ],
        );
        let start = run(&wt, &["rev-parse", "HEAD"]);
        Self {
            _tmp: tmp,
            origin,
            repo,
            wt,
            start,
        }
    }

    /// A commit on `feat/x`, pushed; returns the commit on the remote branch.
    fn pushed(&self) -> String {
        commit(&self.wt, "x.txt");
        run(&self.wt, &["push", "-q", "origin", "feat/x"]);
        tracking_head(&NONE, &self.wt, "feat/x").unwrap()
    }

    fn check<'a>(&'a self, pushed: Option<&'a str>) -> Check<'a> {
        Check {
            path: &self.wt,
            branch: Some("feat/x"),
            start: &self.start,
            pushed,
        }
    }

    /// The remote deletes the branch (a merged pull request) and the clone prunes it.
    fn delete_on_remote(&self) {
        run(&self.origin, &["update-ref", "-d", "refs/heads/feat/x"]);
        run(&self.repo, &["fetch", "-q", "--prune", "origin"]);
    }

    fn merge_into_main(&self) {
        run(&self.repo, &["merge", "-q", "--no-ff", "-m", "m", "feat/x"]);
        run(&self.repo, &["push", "-q", "origin", "main"]);
    }
}

#[test]
fn the_setting_is_a_boolean_and_on_by_default() {
    let v = |t: &str| serde_json::from_str::<Value>(t).unwrap();
    assert_eq!(enabled(&v("{}")), Ok(true));
    assert_eq!(
        enabled(&v(r#"{"agents":{"removeFinishedWorktrees":false}}"#)),
        Ok(false)
    );
    assert!(enabled(&v(r#"{"agents":{"removeFinishedWorktrees":"no"}}"#)).is_err());

    let home = TempDir::new().unwrap();
    assert!(enabled_in(home.path()), "no config file is the default");
    let path = crate::settings::config_path(home.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for (text, on) in [
        ("{}", true),
        (r#"{"agents":{"removeFinishedWorktrees":false}}"#, false),
        (r#"{"agents":{"removeFinishedWorktrees":1}}"#, false),
        ("{ half", false),
    ] {
        std::fs::write(&path, text).unwrap();
        assert_eq!(enabled_in(home.path()), on, "{text}");
    }
}

#[test]
fn only_a_linked_worktree_is_marked_and_a_new_one_at_its_path_is_not() {
    let f = Fixture::new();
    assert!(
        mark(&NONE, &f.repo, "w1")
            .unwrap_err()
            .contains("main worktree")
    );
    std::fs::create_dir(f.wt.join("sub")).unwrap();
    assert!(mark(&NONE, &f.wt.join("sub"), "w1").is_err());
    assert_eq!(is_marked(&NONE, &f.wt, "w1"), Ok(false));
    let marked = mark(&NONE, &f.wt, "w1").unwrap();
    assert_eq!(marked.branch.as_deref(), Some("feat/x"));
    assert_eq!(marked.start, f.start);
    assert_eq!(is_marked(&NONE, &f.wt, "w1"), Ok(true));
    assert_eq!(is_marked(&NONE, &f.wt, "w2"), Ok(false));
    // The user removes it and makes one of their own at the same path.
    let path = f.wt.to_str().unwrap();
    run(&f.repo, &["worktree", "remove", path]);
    assert_eq!(is_marked(&NONE, &f.wt, "w1"), Ok(false));
    run(&f.repo, &["worktree", "add", "-q", path, "feat/x"]);
    assert_eq!(is_marked(&NONE, &f.wt, "w1"), Ok(false));
}

#[test]
fn a_branch_without_work_is_not_finished() {
    let f = Fixture::new();
    check_local(&NONE, &f.check(None)).unwrap();
    let why = check_finished(&NONE, &f.check(None)).unwrap_err();
    assert_eq!(why, "branch not merged into release/next or main");
}

#[test]
fn a_pushed_branch_is_not_finished_until_it_is_merged() {
    let f = Fixture::new();
    let sha = f.pushed();
    check_local(&NONE, &f.check(Some(&sha))).unwrap();
    assert!(check_finished(&NONE, &f.check(Some(&sha))).is_err());
    f.merge_into_main();
    check_finished(&NONE, &f.check(Some(&sha))).unwrap();
}

#[test]
fn a_merge_into_release_next_counts() {
    let f = Fixture::new();
    let sha = f.pushed();
    run(
        &f.repo,
        &["push", "-q", "origin", "feat/x:refs/heads/release/next"],
    );
    check_finished(&NONE, &f.check(Some(&sha))).unwrap();
}

/// Squash-merges `feat/x` into `main` and pushes it; the branch stays on the remote.
fn squash_into_main(f: &Fixture) {
    run(&f.repo, &["merge", "-q", "--squash", "feat/x"]);
    run(&f.repo, &["commit", "-q", "-m", "squash"]);
    run(&f.repo, &["push", "-q", "origin", "main"]);
}

/// Writes `text` to `file`, commits it and pushes `branch`.
fn change(dir: &Path, file: &str, text: &str, branch: &str) {
    std::fs::write(dir.join(file), text).unwrap();
    run(dir, &["commit", "-q", "-am", text]);
    run(dir, &["push", "-q", "origin", branch]);
}

#[test]
fn a_squash_merge_counts_while_the_branch_is_still_on_the_remote() {
    let f = Fixture::new();
    let sha = f.pushed();
    squash_into_main(&f);
    commit(&f.repo, "later.txt");
    run(&f.repo, &["push", "-q", "origin", "main"]);
    check_finished(&NONE, &f.check(Some(&sha))).unwrap();
}

#[test]
fn a_conflict_with_the_base_keeps_it() {
    let f = Fixture::new();
    change(&f.wt, "a.txt", "theirs", "feat/x");
    squash_into_main(&f);
    change(&f.repo, "a.txt", "changed again", "main");
    assert!(check_finished(&NONE, &f.check(None)).is_err());
}

#[test]
fn a_change_the_base_does_not_have_keeps_it() {
    let f = Fixture::new();
    f.pushed();
    squash_into_main(&f);
    commit(&f.wt, "more.txt");
    run(&f.wt, &["push", "-q", "origin", "feat/x"]);
    assert!(check_finished(&NONE, &f.check(None)).is_err());
}

#[test]
fn a_merge_driver_of_the_user_does_not_make_a_branch_look_merged() {
    let f = Fixture::new();
    // A driver that keeps the base's side would drop the branch's change from the merged tree.
    run(&f.repo, &["config", "merge.keep.driver", "true"]);
    std::fs::write(f.repo.join(".git/info/attributes"), "a.txt merge=keep\n").unwrap();
    change(&f.wt, "a.txt", "theirs", "feat/x");
    change(&f.repo, "a.txt", "ours", "main");
    assert!(check_finished(&NONE, &f.check(None)).is_err());
}

#[test]
fn a_git_without_merge_tree_write_tree_keeps_it() {
    // Before 2.38 `merge-tree` reads `--write-tree` as a tree and fails.
    let old = |args: &[&str]| match args.first() {
        Some(&"rev-parse") => Ok("tree".to_owned()),
        _ => Err("fatal: unknown rev --write-tree".to_owned()),
    };
    assert!(!adds_nothing(&old, "base", "head"));
}

#[test]
fn a_branch_deleted_on_the_remote_is_finished_and_its_commits_were_pushed() {
    let f = Fixture::new();
    let sha = f.pushed();
    f.delete_on_remote();
    assert_eq!(tracking_head(&NONE, &f.wt, "feat/x"), None);
    check_finished(&NONE, &f.check(Some(&sha))).unwrap();
    let removable = check_local(&NONE, &f.check(Some(&sha))).unwrap();
    // Without the memory of the push the commits are on no remote branch.
    let why = check_local(&NONE, &f.check(None)).unwrap_err();
    assert!(why.contains("1 commit(s) are on no remote branch"), "{why}");
    assert_eq!(remove(&NONE, &f.wt, &removable), Ok(None));
    assert!(!f.wt.exists());
    assert!(!git_ok(
        &f.repo,
        &["show-ref", "--verify", "--quiet", "refs/heads/feat/x"]
    ));
}

#[test]
fn uncommitted_and_untracked_changes_keep_it() {
    let f = Fixture::new();
    std::fs::write(f.wt.join("new.txt"), "n").unwrap();
    run(&f.repo, &["config", "status.showUntrackedFiles", "no"]);
    let why = check_local(&NONE, &f.check(None)).unwrap_err();
    assert!(why.contains("uncommitted or untracked"), "{why}");
    std::fs::remove_file(f.wt.join("new.txt")).unwrap();
    std::fs::write(f.wt.join("a.txt"), "changed").unwrap();
    assert!(check_local(&NONE, &f.check(None)).is_err());
}

#[test]
fn a_file_made_after_the_check_is_not_removed_when_the_git_config_hides_it() {
    let f = Fixture::new();
    run(&f.repo, &["config", "status.showUntrackedFiles", "no"]);
    let removable = check_local(&NONE, &f.check(None)).unwrap();
    std::fs::write(f.wt.join("new.txt"), "n").unwrap();
    let why = remove(&NONE, &f.wt, &removable).unwrap_err();
    assert!(why.contains("untracked"), "{why}");
    assert!(f.wt.join("new.txt").exists());
}

#[test]
fn a_commit_that_was_not_pushed_keeps_it_also_after_the_remote_deleted_the_branch() {
    let f = Fixture::new();
    let sha = f.pushed();
    commit(&f.wt, "later.txt");
    let why = check_local(&NONE, &f.check(Some(&sha))).unwrap_err();
    assert!(why.contains("1 commit(s)"), "{why}");
    f.delete_on_remote();
    assert!(check_local(&NONE, &f.check(Some(&sha))).is_err());
}

#[test]
fn local_state_counts_the_unpushed_commits_instead_of_refusing() {
    let f = Fixture::new();
    let sha = f.pushed();
    assert_eq!(local_state(&NONE, &f.check(Some(&sha))).unwrap().1, 0);
    commit(&f.wt, "later.txt");
    commit(&f.wt, "more.txt");
    let (removable, unpushed) = local_state(&NONE, &f.check(Some(&sha))).unwrap();
    assert_eq!(unpushed, 2);
    assert_eq!(removable.branch.map(|(b, _)| b).as_deref(), Some("feat/x"));
    std::fs::write(f.wt.join("new.txt"), "x").unwrap();
    assert!(local_state(&NONE, &f.check(Some(&sha))).is_err());
}

#[test]
fn a_detached_worktree_is_finished_and_takes_its_branch_with_it() {
    let f = Fixture::new();
    run(&f.wt, &["checkout", "-q", "--detach", "origin/main"]);
    check_finished(&NONE, &f.check(None)).unwrap();
    let removable = check_local(&NONE, &f.check(None)).unwrap();
    assert_eq!(removable.branch.as_ref().unwrap().0, "feat/x");
    assert_eq!(remove(&NONE, &f.wt, &removable), Ok(None));
    assert!(!f.wt.exists());
}

#[test]
fn a_detached_worktree_with_a_commit_of_its_own_stays() {
    let f = Fixture::new();
    run(&f.wt, &["checkout", "-q", "--detach"]);
    commit(&f.wt, "d.txt");
    assert!(
        check_local(&NONE, &f.check(None))
            .unwrap_err()
            .contains("no remote branch")
    );
}

#[test]
fn another_branch_a_lock_and_a_nested_worktree_keep_it() {
    let f = Fixture::new();
    run(&f.wt, &["checkout", "-q", "-b", "other"]);
    let why = check_local(&NONE, &f.check(None)).unwrap_err();
    assert!(why.contains("another branch checked out: other"), "{why}");
    run(&f.wt, &["checkout", "-q", "feat/x"]);

    let path = f.wt.to_str().unwrap();
    run(&f.repo, &["worktree", "lock", path]);
    assert_eq!(
        check_local(&NONE, &f.check(None)).unwrap_err(),
        "it is locked"
    );
    run(&f.repo, &["worktree", "unlock", path]);

    // Ignored, so the status stays clean.
    std::fs::write(f.repo.join(".git/info/exclude"), "inner/\n").unwrap();
    let inner = f.wt.join("inner");
    run(
        &f.repo,
        &["worktree", "add", "-q", "--detach", inner.to_str().unwrap()],
    );
    assert_eq!(
        check_local(&NONE, &f.check(None)).unwrap_err(),
        "it contains another worktree"
    );
}

#[test]
fn a_protected_branch_keeps_it() {
    let f = Fixture::new();
    run(&f.wt, &["checkout", "-q", "-b", "release/next"]);
    let check = Check {
        branch: Some("release/next"),
        ..f.check(None)
    };
    assert!(
        check_local(&NONE, &check)
            .unwrap_err()
            .contains("protected")
    );
}

#[test]
fn a_branch_that_moved_after_the_check_is_not_deleted() {
    let f = Fixture::new();
    let removable = check_local(&NONE, &f.check(None)).unwrap();
    commit(&f.wt, "late.txt");
    let note = remove(&NONE, &f.wt, &removable).unwrap().unwrap();
    assert!(note.contains("branch feat/x kept"), "{note}");
    assert!(git_ok(
        &f.repo,
        &["show-ref", "--verify", "--quiet", "refs/heads/feat/x"]
    ));
}

#[test]
fn an_unreachable_origin_keeps_it() {
    let f = Fixture::new();
    std::fs::remove_dir_all(&f.origin).unwrap();
    let why = check_finished(&NONE, &f.check(None)).unwrap_err();
    assert!(why.contains("origin could not be asked"), "{why}");
}

#[test]
fn an_untrusted_teardown_keeps_it_and_no_teardown_passes() {
    let f = Fixture::new();
    teardown(&NONE, None, &f.repo, &f.wt).unwrap();
    std::fs::create_dir_all(f.repo.join(".poimen")).unwrap();
    std::fs::write(
        f.repo.join(".poimen/config.json"),
        r#"{"teardown":"make down"}"#,
    )
    .unwrap();
    let why = teardown(&NONE, None, &f.repo, &f.wt).unwrap_err();
    assert!(why.contains("not trusted"), "{why}");
}

#[cfg(unix)]
#[test]
fn a_teardown_runs_only_where_no_sandbox_could_write() {
    let f = Fixture::new();
    let ran = f.repo.with_file_name("ran");
    let project = serde_json::json!({ "teardown": format!("touch '{}'", ran.display()) });
    let project = project.to_string();
    std::fs::create_dir_all(f.repo.join(".poimen")).unwrap();
    std::fs::write(f.repo.join(".poimen/config.json"), &project).unwrap();
    let home = f.repo.with_file_name("home");
    let config = crate::settings::config_path(&home);
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    let hash = crate::trust::sha256_hex(&project);
    let trusted = serde_json::json!({ "trustedProjects": { f.repo.to_str().unwrap(): hash } });
    std::fs::write(config, trusted.to_string()).unwrap();

    let written = Ok(crate::sandbox_roots::Roots {
        common: Vec::new(),
        write: vec![canonical(&f.wt)],
    });
    for records in [written, Err("the records cannot be read".to_owned())] {
        let why = teardown(&records, Some(&home), &f.repo, &f.wt).unwrap_err();
        assert!(why.contains("its teardown did not run"), "{why}");
        assert!(!ran.exists());
    }
    teardown(&NONE, Some(&home), &f.repo, &f.wt).unwrap();
    assert!(ran.exists());
}

#[cfg(unix)]
#[test]
fn an_origin_that_hangs_is_an_error_within_the_limit() {
    let f = Fixture::new();
    crate::remote_git::tests::hang_origin(&f.wt);
    let why = crate::remote_git::with_limit(Duration::from_secs(1), || {
        check_finished(&NONE, &f.check(None))
    })
    .unwrap_err();
    assert_eq!(
        why,
        "origin could not be asked: git ls-remote --heads origin did not answer within 1 s"
    );
}

/// A git that hangs must not read as "another worktree" or "detached": both let a record or the
/// worktree go.
#[cfg(unix)]
#[test]
fn a_git_that_hangs_is_an_error_and_not_an_answer() {
    let f = Fixture::new();
    mark(&NONE, &f.wt, "w1").unwrap();
    let pipe = f.repo.with_file_name("pipe");
    let made = crate::test_env::command("mkfifo", &f.repo)
        .arg(&pipe)
        .status();
    assert!(made.unwrap().success());
    // Every git in the repository now waits for a config nobody writes.
    run(&f.repo, &["config", "include.path", pipe.to_str().unwrap()]);
    let late = |e: String| assert!(e.contains("did not answer in time"), "{e}");
    std::thread::scope(|s| {
        s.spawn(|| late(is_marked(&NONE, &f.wt, "w1").unwrap_err()));
        s.spawn(|| late(mark(&NONE, &f.wt, "w2").unwrap_err()));
        s.spawn(|| late(check_finished(&NONE, &f.check(None)).unwrap_err()));
    });
}
