//! "Clean up merged tasks": the worktrees of merged pull requests and what is removed with them.

use crate::sandbox_roots::{TEARDOWN_NOT_RUN, could_write};
use crate::snapshot::Snapshot;
use crate::tasks::TaskVars;
use crate::typed_line::Shell;
use crate::worktree::{canonical, git, git_ok, listed_path, parse_worktrees, remove_worktree};
use serde::Serialize;
use std::path::Path;

// ---------------------------------------------------------------------------------------------
// Clean up merged tasks: remove the worktrees, spaces and local branches of tasks whose pull
// request is merged. Invariants: never a worktree with uncommitted or untracked changes, the main
// worktree or the worktree of the focused space; never a protected branch (`main`, `master`,
// `release/*`, the default branch of `origin`); never a branch with commits on no remote branch.
// Nothing here forces: `git worktree remove` and `git branch -d` without `--force`/`-D`.
// ---------------------------------------------------------------------------------------------

/// Why a worktree without a branch stays: nothing can match it to a pull request.
const DETACHED: &str = "kept: no branch, so no merged pull request can be matched";

/// The GitHub repository whose merged pull requests the cleanup of the repository at `root`
/// matches.
pub fn cleanup_repo(root: &Path) -> Result<crate::github::Repo, String> {
    crate::github::repo_of(root).ok_or_else(|| {
        "the repository has no GitHub origin. Clean up merged tasks matches the merged pull \
         requests of GitHub; a worktree can be removed from its space with \
         `git worktree remove <path>`"
            .to_owned()
    })
}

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
pub(crate) fn default_branch(root: &Path) -> Option<String> {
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

/// A worktree the cleanup left, with the reason and the command to remove it by hand. A detached
/// worktree has an empty `branch` and `command` and `pr` 0: removing it could lose commits that
/// are on no branch.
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
/// head of a merged pull request. Detached worktrees are listed as left. `focused_space` is never
/// touched. Spaces with terminals in a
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
        let path = listed_path(&path);
        if canonical(Path::new(&path)) == root {
            continue; // the main worktree
        }
        let Some(branch) = branch else {
            report.left.push(Left {
                path,
                branch: String::new(),
                pr: 0,
                reason: DETACHED.into(),
                command: String::new(),
            });
            continue;
        };
        let Some(pr) = merged.iter().find(|p| p.branch == branch) else {
            continue;
        };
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
