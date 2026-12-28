//! The git side of removing the worktree of a finished worker (#1556, ADR 0027): which worktree
//! poimen created, whether it may go, and removing it. Nothing is forced: every doubt is a reason
//! to keep it. The terminals are the server's business. Each function gets the records of the
//! sandboxes from its caller, who reads them again before the next step.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::project;
use crate::remote_git;
use crate::sandbox_roots::{Records, TEARDOWN_NOT_RUN, could_write};
use crate::worktree::{
    canonical, git_ok_with, git_with, is_protected, listed_path, parse_worktrees, remove_worktree,
};
use crate::worktree_dir::place_of;

/// The file in a worktree's own git directory that says poimen created it. Removing the worktree
/// removes it, so another worktree later made at the same path does not carry it.
const MARKER: &str = "poimen-worker";

/// How long one read of a worktree's own git state may take. A worker's start waits for it, and
/// its client gives up after 10 s.
const READ_LIMIT: Duration = Duration::from_secs(4);

/// `agents.removeFinishedWorktrees`: absent and `null` are on; anything but a boolean is an error
/// with the reason (the setting then counts as off).
pub fn enabled(root: &Value) -> Result<bool, String> {
    match root
        .get("agents")
        .and_then(|a| a.get("removeFinishedWorktrees"))
    {
        None | Some(Value::Null) => Ok(true),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err("agents.removeFinishedWorktrees must be true or false".into()),
    }
}

/// [`enabled`] of the user config below `home`. No file is the default (on); a file that cannot be
/// read or parsed is off, so a half-edited config never removes anything.
pub fn enabled_in(home: &Path) -> bool {
    match std::fs::read_to_string(crate::settings::config_path(home)) {
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        Ok(text) => crate::jsonc::from_str::<Value>(&text)
            .ok()
            .and_then(|root| enabled(&root).ok())
            .unwrap_or(false),
    }
}

/// A linked worktree poimen created, as it was marked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marked {
    /// The branch it was created on; `None` for a detached one.
    pub branch: Option<String>,
    /// The commit it was created at.
    pub start: String,
}

/// A quick local git command that is killed after [`READ_LIMIT`]. The outer error is a git that gave
/// no answer, which says nothing about the worktree; the inner one is git's own refusal.
fn read(records: &Records, dir: &Path, args: &[&str]) -> Result<Result<String, String>, String> {
    let cmd = crate::git_command::git_with(records, dir, args)?;
    let out = crate::bounded::full_output_within(cmd, READ_LIMIT).map_err(|e| match e.kind() {
        ErrorKind::TimedOut => format!("git {} did not answer in time", args.join(" ")),
        _ => format!("git could not be started: {e}"),
    })?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    Ok(if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            text(&out.stderr)
        ))
    })
}

const OWN_GIT_DIR: [&str; 3] = ["rev-parse", "--path-format=absolute", "--git-dir"];
const COMMON_GIT_DIR: [&str; 3] = ["rev-parse", "--path-format=absolute", "--git-common-dir"];

fn own_git_dir(records: &Records, worktree: &Path) -> Result<PathBuf, String> {
    read(records, worktree, &OWN_GIT_DIR)?.map(PathBuf::from)
}

/// The branch checked out; `None` when detached.
fn head_branch(records: &Records, worktree: &Path) -> Result<Option<String>, String> {
    read(
        records,
        worktree,
        &["symbolic-ref", "--quiet", "--short", "HEAD"],
    )
    .map(Result::ok)
}

/// Marks the linked worktree at `path` with `id` and returns what it was created as. The main
/// worktree and a directory that is not the top of a worktree are an error.
pub fn mark(records: &Records, path: &Path, id: &str) -> Result<Marked, String> {
    let top = read(records, path, &["rev-parse", "--show-toplevel"])??;
    if canonical(Path::new(&top)) != canonical(path) {
        return Err(format!("{} is not the top of a worktree", path.display()));
    }
    let dir = own_git_dir(records, path)?;
    let common = read(records, path, &COMMON_GIT_DIR)??;
    if canonical(&dir) == canonical(Path::new(&common)) {
        return Err(format!("{} is the main worktree", path.display()));
    }
    let start = read(records, path, &["rev-parse", "HEAD"])??;
    let branch = head_branch(records, path)?;
    let marker = place_of(records, &dir.join(MARKER))?;
    std::fs::write(marker, id).map_err(|e| format!("could not mark the worktree: {e}"))?;
    Ok(Marked { branch, start })
}

/// Whether the worktree at `path` is still the one marked with `id`. An error is a git that gave no
/// answer: the worktree may still be the one.
pub fn is_marked(records: &Records, path: &Path, id: &str) -> Result<bool, String> {
    if !path.is_dir() {
        return Ok(false);
    }
    Ok(read(records, path, &OWN_GIT_DIR)?
        .ok()
        .and_then(|dir| std::fs::read_to_string(Path::new(&dir).join(MARKER)).ok())
        .is_some_and(|text| text.trim() == id))
}

/// The commit of `origin/<branch>` as the last fetch or push left it.
pub fn tracking_head(records: &Records, path: &Path, branch: &str) -> Option<String> {
    let tracking = format!("refs/remotes/origin/{branch}^{{commit}}");
    git_with(
        records,
        path,
        &["rev-parse", "--verify", "--quiet", &tracking],
    )
    .ok()
}

/// What a worktree has to be checked against.
#[derive(Debug, Clone, Copy)]
pub struct Check<'a> {
    pub path: &'a Path,
    /// As [`mark`] returned it.
    pub branch: Option<&'a str>,
    pub start: &'a str,
    /// The last commit seen on `origin/<branch>`: the branch was pushed.
    pub pushed: Option<&'a str>,
}

/// A worktree that may be removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removable {
    /// The main worktree of its repository.
    pub root: PathBuf,
    /// The local branch to delete with it, and the commit it was checked at.
    pub branch: Option<(String, String)>,
}

/// Everything that is read from the worktree itself: not locked, no other worktree inside it, its
/// own branch (or none) checked out, nothing uncommitted and every commit on a remote branch.
/// `Err` is why it stays.
pub fn check_local(records: &Records, check: &Check<'_>) -> Result<Removable, String> {
    match local_state(records, check)? {
        (removable, 0) => Ok(removable),
        (_, n) => Err(format!("{n} commit(s) are on no remote branch")),
    }
}

/// [`check_local`] without its last rule: the worktree as it may be removed and how many of its
/// commits are on no remote branch (a multi-repo task asks before it removes such a worktree and
/// then keeps the branch, #1440).
pub fn local_state(records: &Records, check: &Check<'_>) -> Result<(Removable, u64), String> {
    let path = check.path;
    let root = crate::worktree::main_worktree_with(records, path)?;
    let here = canonical(path);
    let listing = git_with(records, &root, &["worktree", "list", "--porcelain"])?;
    for (other, _) in parse_worktrees(&listing) {
        let other = canonical(Path::new(&listed_path(&other)));
        if other != here && other.starts_with(&here) {
            return Err("it contains another worktree".into());
        }
    }
    if own_git_dir(records, path)?.join("locked").exists() {
        return Err("it is locked".into());
    }
    let current = head_branch(records, path)?;
    if let Some(current) = current.as_deref()
        && check.branch != Some(current)
    {
        return Err(format!("it has another branch checked out: {current}"));
    }
    let status = git_with(
        records,
        path,
        // Changes inside a submodule are not seen; git removes no worktree that has one.
        &["status", "--porcelain", "--untracked-files=normal"],
    )?;
    if !status.is_empty() {
        return Err("it has uncommitted or untracked changes".into());
    }
    let default = git_with(
        records,
        &root,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .ok()
    .and_then(|h| h.strip_prefix("origin/").map(str::to_owned));
    let branch = match check.branch {
        Some(branch) => {
            let local = format!("refs/heads/{branch}^{{commit}}");
            git_with(records, path, &["rev-parse", "--verify", "--quiet", &local])
                .ok()
                .map(|sha| (branch.to_owned(), sha))
        }
        None => None,
    };
    if let Some((name, _)) = &branch
        && is_protected(name, default.as_deref())
    {
        return Err(format!("{name} is a protected branch"));
    }
    // A commit of a branch the remote has deleted since (a squash merge) was pushed: the last
    // commit seen on the remote counts as a remote branch.
    let pushed = check.pushed.filter(|sha| {
        git_ok_with(
            records,
            path,
            &["cat-file", "-e", &format!("{sha}^{{commit}}")],
        )
    });
    let mut args = vec!["rev-list", "--count", "HEAD"];
    if let Some((_, sha)) = &branch {
        args.push(sha);
    }
    args.extend(["--not", "--remotes"]);
    args.extend(pushed);
    match git_with(records, path, &args)?.parse::<u64>() {
        Ok(n) => Ok((Removable { root, branch }, n)),
        Err(_) => Err("its commits could not be checked".into()),
    }
}

/// Whether the work of the worktree is over: it is detached, or its branch is merged into the base
/// (`release/next` or the default branch of `origin`, fetched now), by ancestry or by content (a
/// squash merge), or deleted on the remote after it was there. Asks `origin`. `Err` is why it stays.
pub fn check_finished(records: &Records, check: &Check<'_>) -> Result<(), String> {
    let path = check.path;
    let current = head_branch(records, path)?;
    let Some(branch) = check.branch.filter(|_| current.is_some()) else {
        return Ok(());
    };
    let heads = remote_git::git_with(records, path, &["ls-remote", "--heads", "origin"])
        .map_err(|e| format!("origin could not be asked: {e}"))?;
    let on_remote: Vec<&str> = heads
        .lines()
        .filter_map(|l| l.split_once("refs/heads/").map(|(_, name)| name.trim()))
        .collect();
    if !on_remote.contains(&branch) && check.pushed.is_some() {
        return Ok(());
    }
    let head = git_with(records, path, &["rev-parse", "HEAD"])?;
    let default = git_with(
        records,
        path,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .ok()
    .and_then(|h| h.strip_prefix("origin/").map(str::to_owned));
    // A branch without a commit of its own is an ancestor of its base, not merged into it.
    if head != check.start {
        for base in ["release/next"].into_iter().chain(default.as_deref()) {
            if base == branch || !on_remote.contains(&base) {
                continue;
            }
            let spec = format!("+refs/heads/{base}:refs/remotes/origin/{base}");
            remote_git::git_with(records, path, &["fetch", "--no-tags", "origin", &spec])
                .map_err(|e| format!("origin/{base} could not be fetched: {e}"))?;
            let tracking = format!("refs/remotes/origin/{base}");
            if git_ok_with(
                records,
                path,
                &["merge-base", "--is-ancestor", &head, &tracking],
            ) || adds_nothing(&|args| git_with(records, path, args), &tracking, &head)
            {
                return Ok(());
            }
        }
    }
    Err(format!(
        "branch not merged into release/next or {}",
        default.as_deref().unwrap_or("the default branch")
    ))
}

/// Whether merging `head` into `base` would leave the tree of `base` as it is: what `head` changed
/// since the merge base is already there, as after a squash merge. A conflict, or a git without
/// `merge-tree --write-tree` (before 2.38), is a no.
pub(crate) fn adds_nothing(
    git: &dyn Fn(&[&str]) -> Result<String, String>,
    base: &str,
    head: &str,
) -> bool {
    // A merge driver of the user may keep one side and so drop the branch's change from the
    // result: each is made to fail, which is a conflict.
    let drivers = git(&[
        "config",
        "--name-only",
        "--get-regexp",
        r"^merge\..*\.driver$",
    ])
    .unwrap_or_default();
    let off: Vec<String> = drivers.lines().map(|key| format!("{key}=false")).collect();
    let mut args: Vec<&str> = off.iter().flat_map(|o| ["-c", o.as_str()]).collect();
    args.extend(["merge-tree", "--write-tree", base, head]);
    let tree = format!("{base}^{{tree}}");
    matches!(
        (git(&args), git(&["rev-parse", &tree])),
        (Ok(merged), Ok(base)) if merged == base
    )
}

/// The project's `teardown` for the worktree, as "Clean up merged tasks" runs it: only when the
/// project file is trusted and no sandboxed agent could write the worktree. A project whose task
/// modes replace the removal with a `cleanup` command, and a teardown that does not run, keep the
/// worktree.
pub fn teardown(
    records: &Records,
    home: Option<&Path>,
    root: &Path,
    path: &Path,
) -> Result<(), String> {
    let config = home
        .and_then(|h| std::fs::read_to_string(crate::settings::config_path(h)).ok())
        .and_then(|t| crate::jsonc::from_str::<Value>(&t).ok())
        .unwrap_or(Value::Null);
    let user = crate::tasks::user_modes(&config, &mut Vec::new());
    let trusted = home
        .map(crate::settings::trusted_projects)
        .unwrap_or_default();
    let sources = crate::trust::Sources::read(&root.to_string_lossy());
    let modes = crate::tasks::for_project(&user, &sources, &trusted).modes;
    if modes.modes.iter().any(|m| m.cleanup.is_some()) {
        return Err("a task mode has its own cleanup command: use Clean up merged tasks".into());
    }
    match project::teardown_plan(&sources, &trusted) {
        project::TeardownPlan::Run(_) if could_write(records, path) => Err(TEARDOWN_NOT_RUN.into()),
        project::TeardownPlan::Run(command) => {
            let result = project::run_teardown(&project::SystemRunner, &command, path)?;
            if result.success() {
                Ok(())
            } else {
                Err(result.failure_text())
            }
        }
        project::TeardownPlan::Untrusted => {
            Err("the project has a teardown command but is not trusted".into())
        }
        _ => Ok(()),
    }
}

/// [`remove_worktree`], then the local branch, only while it is still at the
/// commit that was checked. The error is why the worktree stays; a branch that could not be
/// deleted is the `Ok` note.
pub fn remove(
    records: &Records,
    path: &Path,
    removable: &Removable,
) -> Result<Option<String>, String> {
    let root = &removable.root;
    remove_worktree(records, root, &path.to_string_lossy())?;
    let Some((branch, sha)) = &removable.branch else {
        return Ok(None);
    };
    Ok(delete_branch(records, root, branch, sha)
        .err()
        .map(|reason| format!("branch {branch} kept: {reason}")))
}

/// Deletes the local branch only while it is at `sha`, the commit that was checked, and no
/// worktree has it checked out. The error is why it stays.
pub(crate) fn delete_branch(
    records: &Records,
    root: &Path,
    branch: &str,
    sha: &str,
) -> Result<(), String> {
    let elsewhere = parse_worktrees(&git_with(
        records,
        root,
        &["worktree", "list", "--porcelain"],
    )?)
    .iter()
    .any(|(_, b)| b.as_deref() == Some(branch));
    if elsewhere {
        return Err("another worktree has it checked out".into());
    }
    let local = format!("refs/heads/{branch}");
    git_with(records, root, &["update-ref", "-d", &local, sha])?;
    // Its upstream settings go with it; there may be none.
    let _ = git_with(
        records,
        root,
        &["config", "--remove-section", &format!("branch.{branch}")],
    );
    Ok(())
}

#[cfg(test)]
#[path = "finished_worktree_tests.rs"]
mod tests;
