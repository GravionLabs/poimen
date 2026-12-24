//! The git worktree and branch for an issue (`task_worktree`): created from the freshly fetched
//! base, or reused when the branch already has one. No herdr call, so it works on every backend.
//! Existing worktrees are never modified: no checkout, reset or file change.

pub use crate::pr_worktree::pr_worktree;
use crate::sandbox_roots::{TEARDOWN_NOT_RUN, could_write};
use crate::snapshot::Snapshot;
use crate::tasks::{TaskVars, expand};
use crate::typed_line::Shell;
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

pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = crate::git_command::git(dir, args)?
        .output()
        .map_err(|e| format!("git could not be started: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("git {} failed: {}", args.join(" "), err.trim()))
    }
}

pub(crate) fn git_ok(dir: &Path, args: &[&str]) -> bool {
    crate::git_command::git(dir, args)
        .ok()
        .and_then(|mut cmd| cmd.output().ok())
        .is_some_and(|o| o.status.success())
}

/// The top level of the worktree that contains `dir`.
pub fn toplevel(dir: &Path) -> Result<PathBuf, String> {
    git(dir, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

/// The main worktree of the repository containing `dir`, also when `dir` is a linked worktree.
pub fn main_worktree(dir: &Path) -> Result<PathBuf, String> {
    let common = git(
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
/// `repo_dir`.
pub fn ensure(
    repo_dir: &str,
    issue: &Issue,
    branch_template: &str,
    worktree_dir: &str,
) -> Result<Worktree, String> {
    let root = main_worktree(Path::new(repo_dir))?;
    let repo = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let vars = TaskVars::new(issue.nr, &issue.title, &issue.url, &repo);
    let branch = expand(branch_template, &vars, None);
    if branch.trim().is_empty() || git(&root, &["check-ref-format", "--branch", &branch]).is_err() {
        return Err(format!("{branch:?} is not a valid branch name"));
    }
    let target = crate::worktree_dir::target(&root, worktree_dir, &vars, &branch);
    crate::branch_worktree::add(&root, branch, &target, None)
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
    home: Option<&Path>,
    repo_dir: &str,
    issue: &Issue,
    mode: &str,
) -> Result<Worktree, TaskWorktreeError> {
    let resolved = crate::tasks::for_dir(home, repo_dir);
    let found = resolved
        .modes
        .modes
        .iter()
        .find(|m| m.name == mode)
        .ok_or_else(|| TaskWorktreeError::UnknownMode(format!("unknown task mode {mode:?}")))?;
    ensure(repo_dir, issue, &found.branch, &resolved.modes.worktree_dir)
        .map_err(TaskWorktreeError::Failed)
        .inspect(|wt| crate::worktree_copy::after_task(home, repo_dir, wt))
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

// ---------------------------------------------------------------------------------------------
// Clean up merged tasks: remove the worktrees, spaces and local branches of tasks whose pull
// request is merged. Invariants: never a worktree with uncommitted or untracked changes, the main
// worktree or the worktree of the focused space; never a protected branch (`main`, `master`,
// `release/*`, the default branch of `origin`); never a branch with commits on no remote branch.
// Nothing here forces: `git worktree remove` and `git branch -d` without `--force`/`-D`.
// ---------------------------------------------------------------------------------------------

/// A merged pull request: its head branch and number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedPr {
    pub branch: String,
    pub number: u64,
}

/// Parses `gh pr list --json headRefName,number`; the highest number wins per head branch.
pub fn parse_merged_prs(json: &str) -> Result<Vec<MergedPr>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("unexpected gh answer: {e}"))?;
    let list = value.as_array().ok_or("unexpected gh answer")?;
    let mut out: Vec<MergedPr> = Vec::new();
    for item in list {
        let (Some(branch), Some(number)) = (item["headRefName"].as_str(), item["number"].as_u64())
        else {
            continue;
        };
        match out.iter_mut().find(|p| p.branch == branch) {
            Some(p) => p.number = p.number.max(number),
            None => out.push(MergedPr {
                branch: branch.to_owned(),
                number,
            }),
        }
    }
    Ok(out)
}

/// The merged pull requests of `repo` (`gh pr list --state merged`).
pub fn merged_prs<R: crate::github::Runner>(
    runner: &R,
    repo: &crate::github::Repo,
) -> Result<Vec<MergedPr>, String> {
    let args: Vec<String> = [
        "pr",
        "list",
        "--repo",
        &format!("{}/{}", repo.owner, repo.name),
        "--state",
        "merged",
        "--json",
        "headRefName,number",
        "--limit",
        "500",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let out = runner.gh(&args).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "gh is not installed".to_owned()
        } else {
            format!("gh could not be run: {e}")
        }
    })?;
    if out.code != Some(0) {
        return Err(format!("gh pr list failed: {}", out.stderr.trim()));
    }
    parse_merged_prs(&out.stdout)
}

/// The issue number of a task branch `<type>/<nr>-<slug>`.
pub fn issue_of_branch(branch: &str) -> Option<u64> {
    let (_, rest) = branch.split_once('/')?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let after = &rest[digits.len()..];
    if digits.is_empty() || !(after.is_empty() || after.starts_with('-')) {
        return None;
    }
    digits.parse().ok()
}

/// The default branch of `origin` (`origin/HEAD`), when known.
fn default_branch(root: &Path) -> Option<String> {
    let head = git(
        root,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .ok()?;
    head.strip_prefix("origin/").map(str::to_owned)
}

/// Whether `branch` is never deleted.
pub fn is_protected(branch: &str, default: Option<&str>) -> bool {
    branch == "main"
        || branch == "master"
        || branch.starts_with("release/")
        || default == Some(branch)
}

/// What the cleanup removed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    pub path: String,
    pub branch: String,
    pub pr: u64,
    pub branch_deleted: bool,
    /// Why the branch was kept.
    pub note: Option<String>,
}

/// A worktree the cleanup left, with the reason and the command to remove it by hand.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Left {
    pub path: String,
    pub branch: String,
    pub pr: u64,
    pub reason: String,
    pub command: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CleanupReport {
    pub removed: Vec<Removed>,
    pub left: Vec<Left>,
    /// The project has a teardown but is not trusted: nothing was removed; ask whether to
    /// remove without teardown.
    #[serde(rename = "teardownUntrusted")]
    pub teardown_untrusted: bool,
}

/// What a cleanup runs for each worktree: the built-in removal or the `cleanup` command of a
/// task mode (a template, expanded per worktree).
#[derive(Debug, Clone, PartialEq)]
pub enum CleanupMode {
    Builtin,
    Command(crate::tasks::CommandSpec),
}

/// The command that removes a worktree (and its branch) by hand.
pub fn manual_command(path: &str, branch: &str) -> String {
    crate::worktree_names::manual_command(path, branch, cfg!(windows))
}

/// The spaces in `worktree`: those with all their terminals in it (or, without terminals, whose
/// own `cwd` of the poimen backend is in it) and those with only some of their terminals in it.
/// The space's own `cwd` is matched by containment, as the terminals are, unlike the exact rule of
/// `spaces::find_space`; it only counts for a space without terminals.
pub(crate) fn spaces_in(view: &Snapshot, worktree: &Path) -> (Vec<String>, Vec<String>) {
    let root = canonical(worktree);
    let mut seen: Vec<(String, bool, bool)> = Vec::new(); // (space, all in, any in)
    for terminal in &view.terminals {
        let space = terminal.space_id.as_str();
        let inside = terminal
            .dir()
            .is_some_and(|d| canonical(Path::new(d)).starts_with(&root));
        match seen.iter_mut().find(|s| s.0 == space) {
            Some(s) => {
                s.1 &= inside;
                s.2 |= inside;
            }
            None => seen.push((space.to_owned(), inside, inside)),
        }
    }
    for space in &view.spaces {
        if seen.iter().any(|s| s.0 == space.space_id) {
            continue; // its terminals decide
        }
        let inside = space
            .cwd
            .as_deref()
            .filter(|d| !d.is_empty())
            .is_some_and(|d| canonical(Path::new(d)).starts_with(&root));
        if inside {
            seen.push((space.space_id.clone(), true, true));
        }
    }
    let whole = seen.iter().filter(|s| s.1).map(|s| s.0.clone()).collect();
    let partial = seen
        .iter()
        .filter(|s| s.2 && !s.1)
        .map(|s| s.0.clone())
        .collect();
    (whole, partial)
}

/// Runs the expanded cleanup command in `root`: an argv directly, a (deprecated) shell line
/// through the platform shell (`cleanup_argv`).
fn run_cleanup_command(root: &Path, command: &crate::tasks::Cmd) -> Result<(), String> {
    use crate::project::{cleanup_argv, has_pwsh, platform};
    let argv = cleanup_argv(platform(), has_pwsh(), command);
    let mut cmd = crate::gui_path::command(&argv[0]);
    cmd.args(&argv[1..]);
    let out = cmd
        .current_dir(root)
        .env("PATH", crate::gui_path::child_path())
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("the cleanup command could not be started: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let text = if err.trim().is_empty() {
        String::from_utf8_lossy(&out.stdout).into_owned()
    } else {
        err.into_owned()
    };
    let last = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    Err(format!(
        "the cleanup command failed ({}){}{}",
        out.status
            .code()
            .map_or("killed".to_owned(), |c| format!("exit {c}")),
        if last.is_empty() { "" } else { ": " },
        last.trim()
    ))
}

/// The spaces the cleanup may close; the app implements it over its `Backend`, poimen-core stays
/// free of it.
pub trait Spaces {
    /// The current spaces and their terminals (the backend's snapshot). The cleanup reads only
    /// `Space::space_id`/`cwd` and `Terminal::space_id`/`cwd`; the poimen-server implementation
    /// (`ServerSpaces`) fills just these and leaves the other fields and `tabs` empty.
    fn view(&self) -> Result<Snapshot, String>;
    /// Closes a space with all its terminals.
    fn close_space(&self, id: &str) -> Result<(), String>;
}

/// Runs the project's teardown in a worktree; `Err` carries the text to show.
pub type Teardown<'a> = dyn Fn(&Path) -> Result<(), String> + 'a;

/// Cleans up the worktrees of the repository at `root` (its main worktree) whose branch is the
/// head of a merged pull request. `focused_space` is never touched. Spaces with terminals in a
/// worktree are closed through `spaces` before it is removed.
pub fn cleanup(
    root: &Path,
    merged: &[MergedPr],
    mode: &CleanupMode,
    spaces: &dyn Spaces,
    focused_space: Option<&str>,
    teardown: Option<&Teardown<'_>>,
) -> Result<CleanupReport, String> {
    let root = canonical(root);
    let listed = parse_worktrees(&git(&root, &["worktree", "list", "--porcelain"])?);
    let default = default_branch(&root);
    let repo = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut report = CleanupReport::default();
    for (path, branch) in listed {
        let Some(branch) = branch else { continue };
        let path = listed_path(&path);
        let Some(pr) = merged.iter().find(|p| p.branch == branch) else {
            continue;
        };
        if canonical(Path::new(&path)) == root {
            continue; // the main worktree
        }
        let left = |reason: String| Left {
            path: path.clone(),
            branch: branch.clone(),
            pr: pr.number,
            reason,
            command: manual_command(&path, &branch),
        };
        if is_protected(&branch, default.as_deref()) {
            report
                .left
                .push(left(format!("{branch} is a protected branch")));
            continue;
        }
        let view = spaces.view()?;
        let (whole, partial) = spaces_in(&view, Path::new(&path));
        if focused_space.is_some_and(|f| whole.iter().chain(&partial).any(|s| s == f)) {
            report
                .left
                .push(left("its space is the focused one".into()));
            continue;
        }
        if !partial.is_empty() {
            report.left.push(left(format!(
                "space {} also has terminals outside the worktree",
                partial.join(", ")
            )));
            continue;
        }
        match git(
            Path::new(&path),
            &["status", "--porcelain", "--untracked-files=normal"],
        ) {
            Ok(status) if status.is_empty() => {}
            Ok(_) => {
                report
                    .left
                    .push(left("it has uncommitted or untracked changes".into()));
                continue;
            }
            Err(e) => {
                report.left.push(left(e));
                continue;
            }
        }
        // The project's teardown runs in the worktree before anything is closed or removed; a
        // failure (or timeout) leaves the worktree with the output as the reason.
        if let Some(teardown) = teardown
            && let Err(reason) = teardown(Path::new(&path))
        {
            report.left.push(left(reason));
            continue;
        }
        match mode {
            CleanupMode::Builtin => {}
            CleanupMode::Command(_) => {
                if issue_of_branch(&branch).is_none() {
                    report
                        .left
                        .push(left("the branch name has no issue number".into()));
                    continue;
                }
                // It runs outside the sandbox and starts git of its own there.
                if could_write(Path::new(&path)) || could_write(&root) {
                    report.left.push(left(
                        "a sandboxed agent could change its files, so the cleanup command of the \
                         task mode did not run"
                            .into(),
                    ));
                    continue;
                }
            }
        }
        let mut close_failed = None;
        for space in &whole {
            if let Err(e) = spaces.close_space(space) {
                close_failed = Some(format!("space {space} could not be closed: {e}"));
                break;
            }
        }
        if let Some(reason) = close_failed {
            report.left.push(left(reason));
            continue;
        }
        match mode {
            CleanupMode::Builtin => {
                match remove_builtin(&root, &path, &branch, default.as_deref()) {
                    Ok((branch_deleted, note)) => report.removed.push(Removed {
                        path: path.clone(),
                        branch: branch.clone(),
                        pr: pr.number,
                        branch_deleted,
                        note,
                    }),
                    Err(e) => report.left.push(left(e)),
                }
            }
            CleanupMode::Command(template) => {
                let nr = issue_of_branch(&branch).unwrap_or_default();
                let mut vars = TaskVars::new(nr, "", "", &repo);
                vars.branch = branch.clone();
                vars.pr = pr.number.to_string();
                let command = crate::tasks::expand_command(template, &vars, Shell::local());
                match run_cleanup_command(&root, &command) {
                    Ok(()) => report.removed.push(Removed {
                        path: path.clone(),
                        branch: branch.clone(),
                        pr: pr.number,
                        branch_deleted: !git_ok(
                            &root,
                            &[
                                "show-ref",
                                "--verify",
                                "--quiet",
                                &format!("refs/heads/{branch}"),
                            ],
                        ),
                        note: None,
                    }),
                    Err(e) => report.left.push(Left {
                        command: command.line(Shell::local()),
                        ..left(e)
                    }),
                }
            }
        }
    }
    Ok(report)
}

/// [`remove_worktree`], then `git branch -d` when every commit of the branch is
/// on a remote branch. Returns whether the branch was deleted and why not.
fn remove_builtin(
    root: &Path,
    path: &str,
    branch: &str,
    default: Option<&str>,
) -> Result<(bool, Option<String>), String> {
    remove_worktree(root, path)?;
    if is_protected(branch, default) {
        return Ok((false, Some("branch kept: protected".into())));
    }
    let local = format!("refs/heads/{branch}");
    let unpushed = git(root, &["rev-list", "--count", &local, "--not", "--remotes"])
        .ok()
        .and_then(|n| n.parse::<u64>().ok());
    match unpushed {
        Some(0) => {}
        Some(n) => {
            return Ok((
                false,
                Some(format!("branch kept: {n} commit(s) on no remote branch")),
            ));
        }
        None => {
            return Ok((
                false,
                Some("branch kept: its commits could not be checked".into()),
            ));
        }
    }
    match git(root, &["branch", "-d", branch]) {
        Ok(_) => Ok((true, None)),
        Err(e) => Ok((false, Some(format!("branch kept: {e}")))),
    }
}

/// "Clean up merged tasks" of the repository whose main worktree is `root`, as the app and
/// poimen-server (`worktree.cleanup`, #284) run it: the first task mode (of `user` with the
/// trusted project file's `tasks` merged over them) with a `cleanup` command replaces the built-in
/// removal, and the project's `teardown` runs in each worktree first when the project file is
/// trusted. An untrusted project file with a teardown removes nothing and answers
/// `teardown_untrusted`, unless `skip_teardown`.
pub fn cleanup_merged(
    root: &Path,
    merged: &[MergedPr],
    user: &crate::tasks::TaskModes,
    trusted: &std::collections::BTreeMap<String, String>,
    spaces: &dyn Spaces,
    focused_space: Option<&str>,
    skip_teardown: bool,
) -> Result<CleanupReport, String> {
    use crate::project;
    let sources = crate::trust::Sources::read(&root.to_string_lossy());
    let resolved = crate::tasks::for_project(user, &sources, trusted);
    let mode = resolved
        .modes
        .modes
        .iter()
        .find_map(|m| m.cleanup.clone())
        .map_or(CleanupMode::Builtin, CleanupMode::Command);
    let command = match project::teardown_plan(&sources, trusted) {
        project::TeardownPlan::Run(command) => Some(command),
        project::TeardownPlan::Untrusted if !skip_teardown => {
            return Ok(CleanupReport {
                teardown_untrusted: true,
                ..Default::default()
            });
        }
        _ => None,
    };
    let teardown = command.map(|command| {
        move |worktree: &Path| -> Result<(), String> {
            if could_write(worktree) {
                return Err(TEARDOWN_NOT_RUN.into());
            }
            let result = project::run_teardown(&project::SystemRunner, &command, worktree)?;
            if result.success() {
                Ok(())
            } else {
                Err(result.failure_text())
            }
        }
    });
    cleanup(
        root,
        merged,
        &mode,
        spaces,
        focused_space,
        teardown.as_ref().map(|t| t as &Teardown<'_>),
    )
}

#[cfg(test)]
#[path = "worktree_cleanup_tests.rs"]
mod cleanup_tests;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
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
        let wt = task_worktree(Some(&home), repo, &Fixture::issue(), "fix").unwrap();
        assert_eq!(wt.branch, "fix/7");
        assert_eq!(PathBuf::from(&wt.path), f.base.join("wt-7"));
        assert!(wt.created);
        // The default mode is replaced by the user's list, as in the app.
        assert!(matches!(
            task_worktree(Some(&home), repo, &Fixture::issue(), "agent"),
            Err(TaskWorktreeError::UnknownMode(_))
        ));
        // Without a home: the default `agent` mode.
        let wt = task_worktree(None, repo, &Fixture::issue(), "agent").unwrap();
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
        fn fork_pull(&self, nr: u64, file: &str) -> String {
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
