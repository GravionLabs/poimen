//! "Clean up merged tasks": the worktrees of merged pull requests and what is removed with them.

use crate::finished_worktree::{adds_nothing, delete_branch};
use crate::sandbox_roots::{Records, TEARDOWN_NOT_RUN, could_write};
use crate::snapshot::Snapshot;
use crate::tasks::TaskVars;
use crate::typed_line::Shell;
use crate::worktree::{
    canonical, git_ok_with, git_with, listed_path, parse_worktrees, remove_worktree,
};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

// ---------------------------------------------------------------------------------------------
// Clean up merged tasks: remove the worktrees, spaces and local branches of tasks whose pull
// request is merged. Invariants: never a worktree with uncommitted or untracked changes, the main
// worktree or the worktree of the focused space; never a protected branch (`main`, `master`,
// `release/*`, the default branch of `origin`); a branch with commits on no remote branch only
// when the head of its pull request and a base of `origin` hold all of it (`Origin::holds`).
// Nothing here forces: `git worktree remove` without `--force`; the branch goes with
// `git branch -d`, or by the commit that was checked (`delete_branch`).
// ---------------------------------------------------------------------------------------------

/// Why a worktree without a branch stays: nothing can match it to a pull request.
const DETACHED: &str = "kept: no branch, so no merged pull request can be matched";

/// The GitHub repository whose merged pull requests the cleanup of the repository at `root`
/// matches.
pub fn cleanup_repo(root: &Path) -> Result<crate::github::Repo, String> {
    crate::github::repo_of(root).ok_or_else(|| {
        "the repository has no GitHub origin. Clean up merged tasks matches the merged pull \
         requests of GitHub and, on this computer, the completed ones of Azure DevOps; a \
         worktree can be removed from its space with `git worktree remove <path>`"
            .to_owned()
    })
}

/// A merged pull request: its head branch, number and, when the host names it, head commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedPr {
    pub branch: String,
    pub number: u64,
    /// Azure DevOps names it; GitHub's is fetched from `origin` (`refs/pull/<number>/head`).
    pub head: Option<String>,
}

/// Parses `gh pr list --json headRefName,number`. Every pull request is kept, also those with the
/// same head branch name (forks often use `main`): a `pr/<number>` worktree is matched by number.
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
        out.push(MergedPr {
            branch: branch.to_owned(),
            number,
            head: None,
        });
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

/// The number of a `pr/<number>` branch, as [`crate::worktree::pr_worktree`] names it.
fn pr_of_branch(branch: &str) -> Option<u64> {
    let rest = branch.strip_prefix("pr/")?;
    rest.parse().ok().filter(|n: &u64| n.to_string() == rest)
}

/// The merged pull request whose head branch is `branch`; of several the highest number.
pub fn merged_head<'a>(merged: &'a [MergedPr], branch: &str) -> Option<&'a MergedPr> {
    merged
        .iter()
        .filter(|p| p.branch == branch)
        .max_by_key(|p| p.number)
}

/// The merged pull request of the worktree on `branch`: the one with that head branch, else for
/// `pr/<number>` the one with that number.
fn merged_of_branch<'a>(merged: &'a [MergedPr], branch: &str) -> Option<&'a MergedPr> {
    merged_head(merged, branch).or_else(|| {
        let number = pr_of_branch(branch)?;
        merged.iter().find(|p| p.number == number)
    })
}

/// The default branch of `origin` (`origin/HEAD`), when known.
pub(crate) fn default_branch(records: &Records, root: &Path) -> Option<String> {
    let head = git_with(
        records,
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
/// head of a merged pull request, or `pr/<number>` of one. Detached worktrees are listed as left. `focused_space` is never
/// touched. Spaces with terminals in a
/// worktree are closed through `spaces` before it is removed.
pub fn cleanup(
    records: &Records,
    root: &Path,
    merged: &[MergedPr],
    mode: &CleanupMode,
    spaces: &dyn Spaces,
    focused_space: Option<&str>,
    teardown: Option<&Teardown<'_>>,
) -> Result<CleanupReport, String> {
    let root = canonical(root);
    let listed = parse_worktrees(&git_with(
        records,
        &root,
        &["worktree", "list", "--porcelain"],
    )?);
    let default = default_branch(records, &root);
    let mut origin = Origin::new(records, &root, FETCH_LIMIT);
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
        let Some(pr) = merged_of_branch(merged, &branch) else {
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
        match git_with(
            records,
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
        // `{nr}` of a task mode is an issue number; the number of `pr/<number>` is a pull request.
        if matches!(mode, CleanupMode::Command(_))
            && (pr_of_branch(&branch).is_some() || issue_of_branch(&branch).is_none())
        {
            report
                .left
                .push(left("the branch name has no issue number".into()));
            continue;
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
                // It runs outside the sandbox and starts git of its own there.
                if could_write(records, Path::new(&path)) || could_write(records, &root) {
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
                match remove_builtin(&mut origin, &path, &branch, pr, default.as_deref()) {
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
                        branch_deleted: !git_ok_with(
                            records,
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

/// How long `origin` may take to answer one question of [`Origin`].
const FETCH_LIMIT: Duration = Duration::from_secs(60);

/// What one cleanup asks `origin` about the branches it wants to delete. Each call has a time
/// limit; the branches of `origin` and each base are asked for once.
pub(crate) struct Origin<'a> {
    records: &'a Records,
    root: &'a Path,
    limit: Duration,
    heads: Option<Result<Vec<String>, String>>,
    bases: HashMap<String, Result<(), String>>,
}

impl<'a> Origin<'a> {
    pub(crate) fn new(records: &'a Records, root: &'a Path, limit: Duration) -> Self {
        Self {
            records,
            root,
            limit,
            heads: None,
            bases: HashMap::new(),
        }
    }

    /// A git command that talks to `origin`.
    fn ask(&self, args: &[&str]) -> Result<String, String> {
        let mut cmd = crate::git_command::git_with(self.records, self.root, args)?;
        cmd.env("GIT_TERMINAL_PROMPT", "0");
        let out = crate::bounded::full_output_within(cmd, self.limit).map_err(|e| {
            if e.kind() == std::io::ErrorKind::TimedOut {
                format!("git {} did not answer in time", args.join(" "))
            } else {
                format!("git could not be started: {e}")
            }
        })?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            Err(format!("git {} failed: {}", args.join(" "), err.trim()))
        }
    }

    /// The commit of `refs/pull/<number>/head` of `origin`, fetched.
    fn pull_head(&self, number: u64) -> Result<String, String> {
        let name = format!("refs/pull/{number}/head");
        let listed = self.ask(&["ls-remote", "origin", &name])?;
        let sha = listed
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .find(|(_, r)| *r == name)
            .map(|(sha, _)| sha.to_owned())
            .ok_or_else(|| format!("origin has no {name}"))?;
        // By name, without a local ref: a ref under `refs/remotes` would count as pushed.
        self.ask(&["fetch", "--no-tags", "origin", &name])?;
        Ok(sha)
    }

    fn heads(&mut self) -> Result<Vec<String>, String> {
        if let Some(heads) = &self.heads {
            return heads.clone();
        }
        let heads = self.ask(&["ls-remote", "--heads", "origin"]).map(|out| {
            out.lines()
                .filter_map(|l| l.split_once("refs/heads/"))
                .map(|(_, name)| name.trim().to_owned())
                .collect::<Vec<_>>()
        });
        self.heads.insert(heads).clone()
    }

    pub(crate) fn fetch_base(&mut self, base: &str) -> Result<(), String> {
        if let Some(fetched) = self.bases.get(base) {
            return fetched.clone();
        }
        let spec = format!("+refs/heads/{base}:refs/remotes/origin/{base}");
        let fetched = self
            .ask(&["fetch", "--no-tags", "origin", &spec])
            .map(|_| ())
            .map_err(|e| format!("origin/{base} could not be fetched: {e}"));
        self.bases.insert(base.to_owned(), fetched.clone());
        fetched
    }

    /// The head commit of `pr`: the one it names, which must be in the repository (it is not
    /// fetched), else the one of `origin` ([`Self::pull_head`]).
    fn head_of(&self, pr: &MergedPr) -> Result<String, String> {
        let number = pr.number;
        let Some(head) = &pr.head else {
            return self.pull_head(number).map_err(|e| {
                format!("the head of pull request #{number} could not be fetched: {e}")
            });
        };
        let commit = format!("{head}^{{commit}}");
        git_with(
            self.records,
            self.root,
            &["rev-parse", "--verify", "--quiet", &commit],
        )
        .map_err(|_| {
            let short: String = head.chars().take(12).collect();
            format!("the head of pull request #{number} (commit {short}) is not in this repository")
        })
    }

    /// Whether nothing of the branch at `commit` is lost with it: it has no commit that is not in
    /// the head of merged pull request `pr`, and `release/next` or the default branch of
    /// `origin`, fetched now, has its content (also after a squash merge). `Err` is why it stays.
    pub(crate) fn holds(
        &mut self,
        pr: &MergedPr,
        commit: &str,
        default: Option<&str>,
    ) -> Result<(), String> {
        let head = self.head_of(pr)?;
        let number = pr.number;
        let (records, root) = (self.records, self.root);
        let after = git_with(
            records,
            root,
            &["rev-list", "--count", commit, "--not", &head],
        )
        .ok()
        .and_then(|n| n.parse::<u64>().ok())
        .ok_or_else(|| {
            format!("it could not be compared with the head of pull request #{number}")
        })?;
        if after > 0 {
            return Err(format!(
                "{after} commit(s) after merged pull request #{number}, on no remote branch"
            ));
        }
        let heads = self
            .heads()
            .map_err(|e| format!("the base could not be fetched: {e}"))?;
        let (mut compared, mut failed) = (false, None);
        let other = default.filter(|d| *d != "release/next");
        for base in ["release/next"].into_iter().chain(other) {
            if !heads.iter().any(|h| h == base) {
                continue;
            }
            if let Err(e) = self.fetch_base(base) {
                failed = Some(e);
                continue;
            }
            let tracking = format!("refs/remotes/origin/{base}");
            match has_content(&|args| git_with(records, root, args), &tracking, commit) {
                Some(true) => return Ok(()),
                Some(false) => compared = true,
                None => {
                    failed = Some(format!(
                        "it could not be compared with origin/{base} (git merge-tree \
                         --write-tree, git 2.38 or newer)"
                    ));
                }
            }
        }
        Err(match failed {
            Some(reason) => reason,
            None if compared => "it has a change that is not in the base".into(),
            None => "origin has no release/next or default branch to compare with".into(),
        })
    }
}

/// Whether `base` has the content of `head` (`finished_worktree::adds_nothing`); `None` when this
/// git cannot compare.
pub(crate) fn has_content(
    git: &dyn Fn(&[&str]) -> Result<String, String>,
    base: &str,
    head: &str,
) -> Option<bool> {
    if adds_nothing(git, base, head) {
        return Some(true);
    }
    // A conflict fails as well: merging the base into itself tells the two apart.
    git(&["merge-tree", "--write-tree", base, base])
        .ok()
        .map(|_| false)
}

/// [`remove_worktree`], then the local branch: with `git branch -d` when every commit of it is on
/// a remote branch, else when [`Origin::holds`] it, at the commit that was checked. Returns whether
/// the branch was deleted and why not.
fn remove_builtin(
    origin: &mut Origin<'_>,
    path: &str,
    branch: &str,
    pr: &MergedPr,
    default: Option<&str>,
) -> Result<(bool, Option<String>), String> {
    let (records, root) = (origin.records, origin.root);
    remove_worktree(records, root, path)?;
    let kept = |reason: String| Ok((false, Some(format!("branch kept: {reason}"))));
    if is_protected(branch, default) {
        return kept("protected".into());
    }
    let local = format!("refs/heads/{branch}");
    let Ok(sha) = git_with(
        records,
        root,
        &["rev-parse", "--verify", &format!("{local}^{{commit}}")],
    ) else {
        return kept("its commits could not be checked".into());
    };
    let unpushed = git_with(
        records,
        root,
        &["rev-list", "--count", &sha, "--not", "--remotes"],
    )
    .ok()
    .and_then(|n| n.parse::<u64>().ok());
    let deleted = match unpushed {
        Some(0) => git_with(records, root, &["branch", "-d", branch]).map(|_| ()),
        Some(_) => origin
            .holds(pr, &sha, default)
            .and_then(|()| delete_branch(records, root, branch, &sha)),
        None => return kept("its commits could not be checked".into()),
    };
    match deleted {
        Ok(()) => Ok((true, None)),
        Err(e) => kept(e),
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
    trust: crate::trust::Trust<'_>,
    spaces: &dyn Spaces,
    focused_space: Option<&str>,
    skip_teardown: bool,
) -> Result<CleanupReport, String> {
    use crate::project;
    let trusted = trust.projects;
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
            if could_write(trust.records, worktree) {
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
        trust.records,
        root,
        merged,
        &mode,
        spaces,
        focused_space,
        teardown.as_ref().map(|t| t as &Teardown<'_>),
    )
}
