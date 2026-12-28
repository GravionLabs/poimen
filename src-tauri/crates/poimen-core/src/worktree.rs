//! The git worktree and branch for an issue (`task_worktree`): created from the freshly fetched
//! base, or reused when the branch already has one. No herdr call, so it works on every backend.
//! Existing worktrees are never modified: no checkout, reset or file change.

pub use crate::pr_worktree::pr_worktree;
use crate::sandbox_roots::{self, Records};
use crate::tasks::{TaskVars, expand};
pub(crate) use crate::worktree_cleanup::spaces_in;
pub use crate::worktree_cleanup::{
    CleanupMode, CleanupReport, Left, MergedPr, Removed, Spaces, Teardown, cleanup, cleanup_merged,
    cleanup_repo, is_protected, issue_of_branch, manual_command, merged_head, merged_prs,
    parse_merged_prs,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(crate) use crate::paths::{canonical, normalize};
pub(crate) use crate::worktree_remove::remove_worktree;

/// The issue a worktree is for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Issue {
    pub nr: u64,
    pub title: String,
    #[serde(default)]
    pub url: String,
}

/// The worktree of a task.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Worktree {
    pub path: String,
    pub branch: String,
    /// `false` when an existing worktree of the branch was returned.
    pub created: bool,
}

/// [`git_with`] with the user's records.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    git_with(&sandbox_roots::load(), dir, args)
}

/// The trimmed output of `git -C dir <args>` under what `records` say.
pub(crate) fn git_with(records: &Records, dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = crate::git_command::git_with(records, dir, args)?
        .output()
        .map_err(|e| format!("git could not be started: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("git {} failed: {}", args.join(" "), err.trim()))
    }
}

/// [`git_ok_with`] with the user's records.
pub(crate) fn git_ok(dir: &Path, args: &[&str]) -> bool {
    git_ok_with(&sandbox_roots::load(), dir, args)
}

/// Whether `git -C dir <args>` succeeds under what `records` say.
pub(crate) fn git_ok_with(records: &Records, dir: &Path, args: &[&str]) -> bool {
    crate::git_command::git_with(records, dir, args)
        .ok()
        .and_then(|mut cmd| cmd.output().ok())
        .is_some_and(|o| o.status.success())
}

/// The top level of the worktree that contains `dir`.
pub fn toplevel(dir: &Path) -> Result<PathBuf, String> {
    toplevel_with(&sandbox_roots::load(), dir)
}

/// [`toplevel`] with given records.
pub(crate) fn toplevel_with(records: &Records, dir: &Path) -> Result<PathBuf, String> {
    git_with(records, dir, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

/// The main worktree of the repository containing `dir`, also when `dir` is a linked worktree.
pub fn main_worktree(dir: &Path) -> Result<PathBuf, String> {
    main_worktree_with(&sandbox_roots::load(), dir)
}

/// [`main_worktree`] with given records.
pub fn main_worktree_with(records: &Records, dir: &Path) -> Result<PathBuf, String> {
    let common = git_with(
        records,
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let common = PathBuf::from(common);
    match common.parent() {
        Some(parent) if common.file_name().is_some_and(|n| n == ".git") => Ok(parent.to_path_buf()),
        _ => Err(format!(
            "{} is not in a repository with a working tree",
            dir.display()
        )),
    }
}

/// A path of `git worktree list` as this platform writes it: git lists `/` on Windows too, so
/// it is normalized like a created path and both calls for the same issue return the same string.
pub(crate) fn listed_path(path: &str) -> String {
    normalize(Path::new(path)).to_string_lossy().into_owned()
}

/// The checked-out worktrees as (path, branch) from `git worktree list --porcelain`.
pub fn parse_worktrees(output: &str) -> Vec<(String, Option<String>)> {
    let mut list: Vec<(String, Option<String>)> = Vec::new();
    for line in output.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            list.push((path.to_owned(), None));
        } else if let Some(branch) = line.strip_prefix("branch ")
            && let Some(last) = list.last_mut()
        {
            last.1 = Some(
                branch
                    .strip_prefix("refs/heads/")
                    .unwrap_or(branch)
                    .to_owned(),
            );
        }
    }
    list
}

/// Creates or reuses the worktree of `issue`: the branch from `branch_template`, the place from
/// `worktree_dir` (`worktree_dir::target`), relative to the main worktree of the repository of
/// `repo_dir`. Git runs under what `records` say.
pub fn ensure(
    records: &Records,
    repo_dir: &str,
    issue: &Issue,
    branch_template: &str,
    worktree_dir: &str,
) -> Result<Worktree, String> {
    let root = main_worktree_with(records, Path::new(repo_dir))?;
    let repo = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let vars = TaskVars::new(issue.nr, &issue.title, &issue.url, &repo);
    let branch = expand(branch_template, &vars, None);
    if branch.trim().is_empty()
        || git_with(records, &root, &["check-ref-format", "--branch", &branch]).is_err()
    {
        return Err(format!("{branch:?} is not a valid branch name"));
    }
    let target = crate::worktree_dir::target(&root, worktree_dir, &vars, &branch);
    crate::branch_worktree::add(records, &root, branch, &target, None)
}

/// Why [`task_worktree`] made no worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskWorktreeError {
    /// No task mode of that name for the repository.
    UnknownMode(String),
    /// [`ensure`] failed.
    Failed(String),
}

impl std::fmt::Display for TaskWorktreeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownMode(m) | Self::Failed(m) => f.write_str(m),
        }
    }
}

/// `task_worktree` of #190: the task mode `mode` of `repo_dir` ([`crate::tasks::for_dir`]) and its
/// worktree through [`ensure`]; a new one gets the listed ignored files (`worktree_copy`).
pub fn task_worktree(
    records: &Records,
    home: Option<&Path>,
    repo_dir: &str,
    issue: &Issue,
    mode: &str,
) -> Result<Worktree, TaskWorktreeError> {
    let resolved = crate::tasks::for_dir_with(records, home, repo_dir);
    let found = resolved
        .modes
        .modes
        .iter()
        .find(|m| m.name == mode)
        .ok_or_else(|| TaskWorktreeError::UnknownMode(format!("unknown task mode {mode:?}")))?;
    ensure(
        records,
        repo_dir,
        issue,
        &found.branch,
        &resolved.modes.worktree_dir,
    )
    .map_err(TaskWorktreeError::Failed)
    .inspect(|wt| crate::worktree_copy::after_task(records, home, repo_dir, wt))
}

/// A worktree of a repository and the branch checked out in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checkout {
    pub path: String,
    pub branch: Option<String>,
}

/// The worktrees of the repository of `dir` with their branches (`git worktree list --porcelain`).
pub fn list_worktrees(dir: &str) -> Result<Vec<Checkout>, String> {
    let root = main_worktree(Path::new(dir))?;
    Ok(
        parse_worktrees(&git(&root, &["worktree", "list", "--porcelain"])?)
            .into_iter()
            .map(|(path, branch)| Checkout {
                path: listed_path(&path),
                branch,
            })
            .collect(),
    )
}

#[cfg(test)]
#[path = "worktree_cleanup_tests.rs"]
mod cleanup_tests;

#[cfg(test)]
#[path = "worktree_cleanup_branch_tests.rs"]
mod cleanup_branch_tests;

/// Native Windows has no sandbox, so no such record.
#[cfg(all(test, unix))]
#[path = "worktree_cleanup_sandbox_tests.rs"]
mod cleanup_sandbox_tests;

#[cfg(test)]
#[path = "pr_worktree_tests.rs"]
mod pr_worktree_tests;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sandbox_roots::NONE;
    use crate::test_dir::TestDir;

    pub(crate) fn run(dir: &Path, args: &[&str]) -> String {
        let out = crate::test_env::command("git", dir)
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// Fetches `other` from `origin` in `clone` as soon as the next fetch there has updated its
    /// refs, so before its caller reads the commit: a `reference-transaction` hook that runs once.
    /// Returns the directory the hook makes when it ran.
    pub(crate) fn fetch_in_between(clone: &Path, other: &str) -> PathBuf {
        let hooks = clone.join(".git").join("race-hooks");
        std::fs::create_dir(&hooks).unwrap();
        let ran = hooks.join("ran");
        let hook = hooks.join("reference-transaction");
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = committed ] || exit 0\n\
             mkdir \"$(dirname \"$0\")/ran\" 2>/dev/null || exit 0\n\
             git fetch --quiet origin {other}\n"
        );
        std::fs::write(&hook, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        run(
            clone,
            &["config", "core.hooksPath", hooks.to_str().unwrap()],
        );
        // A fetch of a pull ref updates a ref of its own, also without a refspec that names one.
        let pulls = "+refs/pull/*:refs/remotes/pull/*";
        run(clone, &["config", "--add", "remote.origin.fetch", pulls]);
        ran
    }

    pub(super) struct Fixture {
        pub(super) base: PathBuf,
        _dir: TestDir,
        pub(super) repo: PathBuf,
    }

    impl Fixture {
        /// A bare `origin` with branch `main` (and `release/next` when asked) and a clone `app`.
        pub(super) fn new(release_next: bool) -> Self {
            let dir = TestDir::new("poimen-wt-");
            // Windows canonicalizes to `\\?\C:\...`, which git reads as a host name.
            let base = PathBuf::from(
                dir.canonicalize()
                    .unwrap()
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\"),
            );
            let origin = base.join("origin.git");
            let seed = base.join("seed");
            std::fs::create_dir_all(&seed).unwrap();
            run(&base, &["init", "--bare", "-b", "main", "origin.git"]);
            run(&seed, &["init", "-b", "main"]);
            std::fs::write(seed.join("a.txt"), "a").unwrap();
            run(&seed, &["add", "."]);
            run(&seed, &["commit", "-m", "init"]);
            run(
                &seed,
                &["remote", "add", "origin", origin.to_str().unwrap()],
            );
            run(&seed, &["push", "origin", "main"]);
            if release_next {
                run(&seed, &["checkout", "-b", "release/next"]);
                std::fs::write(seed.join("b.txt"), "b").unwrap();
                run(&seed, &["add", "."]);
                run(&seed, &["commit", "-m", "next"]);
                run(&seed, &["push", "origin", "release/next"]);
            }
            run(&base, &["clone", origin.to_str().unwrap(), "app"]);
            let repo = base.join("app");
            Self {
                base,
                _dir: dir,
                repo,
            }
        }

        fn issue() -> Issue {
            Issue {
                nr: 7,
                title: "feat(x): Add thing".into(),
                url: "https://example.com/7".into(),
            }
        }

        fn ensure(&self, dir: &Path) -> Result<Worktree, String> {
            ensure(
                &NONE,
                dir.to_str().unwrap(),
                &Self::issue(),
                "{type}/{nr}-{slug}",
                "../{repo}-{nr}",
            )
        }
    }

    #[test]
    fn creates_worktree_from_release_next() {
        let f = Fixture::new(true);
        let wt = f.ensure(&f.repo).unwrap();
        assert_eq!(wt.branch, "feat/7-add-thing");
        assert_eq!(PathBuf::from(&wt.path), f.base.join("app-7"));
        assert!(wt.created);
        assert!(f.base.join("app-7/b.txt").exists(), "based on release/next");
    }

    #[test]
    fn task_worktree_uses_the_mode_of_the_user_config() {
        let f = Fixture::new(false);
        let home = f.base.join("home");
        let config = crate::settings::config_path(&home);
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(
            &config,
            r#"{"tasks": {"worktreeDir": "../wt-{nr}", "modes": [{"name": "fix", "branch": "fix/{nr}"}]}}"#,
        )
        .unwrap();
        let repo = f.repo.to_str().unwrap();
        let wt = task_worktree(&NONE, Some(&home), repo, &Fixture::issue(), "fix").unwrap();
        assert_eq!(wt.branch, "fix/7");
        assert_eq!(PathBuf::from(&wt.path), f.base.join("wt-7"));
        assert!(wt.created);
        // The default mode is replaced by the user's list, as in the app.
        assert!(matches!(
            task_worktree(&NONE, Some(&home), repo, &Fixture::issue(), "agent"),
            Err(TaskWorktreeError::UnknownMode(_))
        ));
        // Without a home: the default `agent` mode.
        let wt = task_worktree(&NONE, None, repo, &Fixture::issue(), "agent").unwrap();
        assert_eq!(wt.branch, "feat/7-add-thing");
    }

    #[test]
    fn falls_back_to_default_branch() {
        let f = Fixture::new(false);
        let wt = f.ensure(&f.repo).unwrap();
        assert!(wt.created);
        assert!(f.base.join("app-7/a.txt").exists());
        assert!(!f.base.join("app-7/b.txt").exists());
    }

    #[test]
    fn base_is_fetched_in_the_same_call() {
        let f = Fixture::new(false);
        let seed = f.base.join("seed");
        std::fs::write(seed.join("c.txt"), "c").unwrap();
        run(&seed, &["add", "."]);
        run(&seed, &["commit", "-m", "later"]);
        run(&seed, &["push", "origin", "main"]);
        f.ensure(&f.repo).unwrap();
        assert!(f.base.join("app-7/c.txt").exists());
    }

    #[test]
    fn reuses_the_worktree_of_the_branch() {
        let f = Fixture::new(true);
        let first = f.ensure(&f.repo).unwrap();
        std::fs::write(f.base.join("app-7/wip.txt"), "wip").unwrap();
        let head = run(&f.base.join("app-7"), &["rev-parse", "HEAD"]);
        let again = f.ensure(&f.repo).unwrap();
        assert_eq!(again.path.replace('\\', "/"), first.path.replace('\\', "/"));
        assert!(!again.created);
        assert!(f.base.join("app-7/wip.txt").exists());
        assert_eq!(run(&f.base.join("app-7"), &["rev-parse", "HEAD"]), head);
    }

    #[test]
    fn reuses_an_existing_branch_without_worktree() {
        let f = Fixture::new(true);
        run(&f.repo, &["branch", "feat/7-add-thing", "main"]);
        let wt = f.ensure(&f.repo).unwrap();
        assert!(wt.created);
        assert!(f.base.join("app-7/a.txt").exists());
        assert!(!f.base.join("app-7/b.txt").exists(), "branch kept at main");
    }

    #[test]
    fn path_collision_names_the_path() {
        let f = Fixture::new(true);
        std::fs::create_dir_all(f.base.join("app-7")).unwrap();
        std::fs::write(f.base.join("app-7/keep.txt"), "k").unwrap();
        let err = f.ensure(&f.repo).unwrap_err();
        assert!(err.contains("app-7"), "{err}");
        assert!(f.base.join("app-7/keep.txt").exists());
        let branches = run(&f.repo, &["branch", "--list", "feat/7-add-thing"]);
        assert!(branches.is_empty(), "no branch created");
    }

    #[test]
    fn linked_worktree_as_input_uses_the_main_worktree() {
        let f = Fixture::new(true);
        run(
            &f.repo,
            &[
                "worktree",
                "add",
                "-b",
                "other",
                f.base.join("other").to_str().unwrap(),
                "main",
            ],
        );
        let wt = f.ensure(&f.base.join("other")).unwrap();
        assert_eq!(PathBuf::from(&wt.path), f.base.join("app-7"));
    }

    #[test]
    fn rejects_a_directory_outside_a_repository() {
        let f = Fixture::new(true);
        assert!(f.ensure(&f.base).is_err());
    }

    #[test]
    fn parses_the_porcelain_list() {
        let out =
            "worktree /r\nHEAD abc\nbranch refs/heads/main\n\nworktree /r-1\nHEAD def\ndetached\n";
        assert_eq!(
            parse_worktrees(out),
            vec![("/r".into(), Some("main".into())), ("/r-1".into(), None)]
        );
    }

    // --- pull request worktrees -------------------------------------------------------------

    impl Fixture {
        /// Pushes a commit that is on no branch to `refs/pull/<nr>/head` (a fork-style head).
        pub(crate) fn fork_pull(&self, nr: u64, file: &str) -> String {
            let seed = self.base.join("seed");
            run(&seed, &["checkout", "-q", "--detach", "main"]);
            std::fs::write(seed.join(file), "x").unwrap();
            run(&seed, &["add", "."]);
            run(&seed, &["commit", "-m", "fork change"]);
            let sha = run(&seed, &["rev-parse", "HEAD"]);
            run(
                &seed,
                &["push", "origin", &format!("HEAD:refs/pull/{nr}/head")],
            );
            sha
        }

        /// Pushes branch `name` with a commit and points `refs/pull/<nr>/head` at it.
        fn own_pull(&self, nr: u64, name: &str) {
            let seed = self.base.join("seed");
            run(&seed, &["checkout", "-q", "-B", name, "main"]);
            std::fs::write(seed.join("own.txt"), "own").unwrap();
            run(&seed, &["add", "."]);
            run(&seed, &["commit", "-m", "own change"]);
            run(&seed, &["push", "origin", name]);
            run(
                &seed,
                &["push", "origin", &format!("HEAD:refs/pull/{nr}/head")],
            );
        }

        fn pr(&self, dir: &Path, nr: u64, head: Option<&str>) -> Result<Worktree, String> {
            pr_worktree(dir.to_str().unwrap(), nr, head, "../{repo}-{nr}")
        }
    }

    #[test]
    fn pr_worktree_of_a_fork_head_uses_pr_branch() {
        let f = Fixture::new(false);
        let sha = f.fork_pull(1, "fork.txt");
        let wt = f.pr(&f.repo, 1, Some("main")).unwrap();
        assert_eq!(wt.branch, "pr/1");
        assert!(wt.created);
        assert_eq!(PathBuf::from(&wt.path), f.base.join("app-pr1"));
        assert!(f.base.join("app-pr1/fork.txt").exists());
        assert_eq!(run(&f.base.join("app-pr1"), &["rev-parse", "HEAD"]), sha);
    }

    #[test]
    fn pr_worktree_of_an_own_pull_request_uses_its_head_branch() {
        let f = Fixture::new(false);
        f.own_pull(2, "feat/own");
        let wt = f.pr(&f.repo, 2, Some("feat/own")).unwrap();
        assert_eq!(wt.branch, "feat/own");
        assert!(f.base.join("app-pr2/own.txt").exists());
        assert_eq!(
            run(
                &f.base.join("app-pr2"),
                &["rev-parse", "--abbrev-ref", "feat/own@{upstream}"]
            ),
            "origin/feat/own"
        );
    }

    #[test]
    fn pr_worktree_reuses_a_worktree_with_the_branch_and_changes_nothing() {
        let f = Fixture::new(false);
        f.fork_pull(1, "fork.txt");
        let first = f.pr(&f.repo, 1, None).unwrap();
        let wt_dir = PathBuf::from(&first.path);
        std::fs::write(wt_dir.join("dirty.txt"), "wip").unwrap();
        let head = run(&wt_dir, &["rev-parse", "HEAD"]);
        let again = f.pr(&f.repo, 1, None).unwrap();
        assert!(!again.created);
        assert_eq!(again.path.replace('\\', "/"), first.path.replace('\\', "/"));
        assert_eq!(again.branch, "pr/1");
        assert_eq!(run(&wt_dir, &["rev-parse", "HEAD"]), head);
        assert_eq!(
            std::fs::read_to_string(wt_dir.join("dirty.txt")).unwrap(),
            "wip"
        );
    }

    #[test]
    fn pr_worktree_returns_the_worktree_where_the_head_branch_is_checked_out() {
        let f = Fixture::new(false);
        f.own_pull(2, "feat/own");
        run(&f.repo, &["fetch", "origin"]);
        let elsewhere = f.base.join("elsewhere");
        run(
            &f.repo,
            &[
                "worktree",
                "add",
                "--track",
                "-b",
                "feat/own",
                elsewhere.to_str().unwrap(),
                "origin/feat/own",
            ],
        );
        let wt = f.pr(&f.repo, 2, Some("feat/own")).unwrap();
        assert!(!wt.created);
        assert_eq!(PathBuf::from(&wt.path), elsewhere);
        assert!(!f.base.join("app-pr2").exists());
    }

    #[test]
    fn pr_worktree_errors_naming_a_colliding_path() {
        let f = Fixture::new(false);
        f.fork_pull(1, "fork.txt");
        let taken = f.base.join("app-pr1");
        std::fs::create_dir_all(&taken).unwrap();
        std::fs::write(taken.join("mine.txt"), "mine").unwrap();
        let err = f.pr(&f.repo, 1, None).unwrap_err();
        assert!(err.contains(taken.to_str().unwrap()), "{err}");
        assert_eq!(
            std::fs::read_to_string(taken.join("mine.txt")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn pr_worktree_works_from_a_linked_worktree() {
        let f = Fixture::new(true);
        f.fork_pull(1, "fork.txt");
        let linked = f.base.join("linked");
        run(
            &f.repo,
            &[
                "worktree",
                "add",
                "-b",
                "other",
                linked.to_str().unwrap(),
                "origin/release/next",
            ],
        );
        let wt = f.pr(&linked, 1, None).unwrap();
        assert_eq!(PathBuf::from(&wt.path), f.base.join("app-pr1"));
        assert!(f.base.join("app-pr1/fork.txt").exists());
    }

    #[test]
    fn pr_worktree_keeps_a_local_branch_with_its_own_commits() {
        let f = Fixture::new(false);
        let sha = f.fork_pull(1, "fork.txt");
        run(&f.repo, &["branch", "pr/1", "main"]);
        run(&f.repo, &["checkout", "-q", "pr/1"]);
        std::fs::write(f.repo.join("mine.txt"), "m").unwrap();
        run(&f.repo, &["add", "."]);
        run(&f.repo, &["commit", "-m", "local"]);
        let mine = run(&f.repo, &["rev-parse", "HEAD"]);
        run(&f.repo, &["checkout", "-q", "main"]);
        assert_ne!(mine, sha);
        f.pr(&f.repo, 1, None).unwrap();
        assert_eq!(run(&f.repo, &["rev-parse", "pr/1"]), mine);
    }

    #[test]
    fn pr_worktree_moves_an_old_local_branch_forward() {
        let f = Fixture::new(false);
        let sha = f.fork_pull(1, "fork.txt");
        run(&f.repo, &["branch", "pr/1", "main"]);
        f.pr(&f.repo, 1, None).unwrap();
        assert_eq!(run(&f.repo, &["rev-parse", "pr/1"]), sha);
    }

    #[test]
    fn pr_worktree_errors_for_a_missing_pull_request() {
        let f = Fixture::new(false);
        let err = f.pr(&f.repo, 99, None).unwrap_err();
        assert!(err.contains("#99"), "{err}");
    }

    #[test]
    fn lists_worktrees_with_branches() {
        let f = Fixture::new(false);
        f.fork_pull(1, "fork.txt");
        f.pr(&f.repo, 1, None).unwrap();
        let list = list_worktrees(f.repo.to_str().unwrap()).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list.iter().any(|c| c.branch.as_deref() == Some("pr/1")));
    }
}
