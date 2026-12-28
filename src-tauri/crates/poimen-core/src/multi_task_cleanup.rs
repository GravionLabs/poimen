//! Cleaning up a multi-repo task (#1440, ADR 0029) as a whole: every repository's worktree, the
//! task record and the task folder go, and the task's space is closed. Each repository keeps the
//! rules of the single-repo cleanup (`finished_worktree::local_state`: nothing uncommitted, no
//! other branch, not locked, no protected branch; commits on no remote branch only after a
//! confirmation, and then its branch stays). Everything is checked before anything is touched:
//! one repository that fails keeps the whole task, so no task is removed half-way. Only a
//! `git worktree remove` that fails after the others succeeded can leave a part, and the report
//! says which.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::finished_worktree::{Check, Removable, local_state, remove, tracking_head};
use crate::multi_task::{TASK_FILE, TaskRepo};
use crate::project::{self, ProcessRunner, TeardownPlan};
use crate::sandbox_roots::{Records, could_write};
use crate::trust::{Gate, Sources, Trust, gate};
use crate::worktree::{Spaces, canonical, main_worktree_with, spaces_in};

/// What a repository of the task needs before it may go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoState {
    pub owner: String,
    pub repo: String,
    pub path: String,
    pub branch: String,
    /// The merged pull request whose head is the branch.
    pub merged: Option<u64>,
    /// Why the merge state is unknown (`gh` failed); counts as not merged.
    pub merge_error: Option<String>,
    /// Commits on no remote branch: removing the worktree needs a confirmation, the branch stays.
    pub unpushed: u64,
    /// `none`, `run`, `untrusted` (the project file has a teardown and is not trusted) or
    /// `sandboxed` (a sandboxed agent could change the files it uses).
    pub teardown: &'static str,
    /// The worktree is gone already: nothing to remove.
    pub gone: bool,
    /// The invariant it fails: it keeps its worktree and the task stays.
    pub blocked: Option<String>,
}

/// The state of a task and of each of its repositories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub folder: String,
    pub repos: Vec<RepoState>,
    /// A rule of the task itself fails (another file in the folder, a space with terminals
    /// outside it): nothing may go.
    pub blocked: Option<String>,
    /// The spaces that are closed with the task.
    pub spaces: Vec<String>,
}

/// What the user confirmed in the dialog.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Confirmed {
    /// Remove a task whose branch is not merged in every repository.
    #[serde(default)]
    pub unmerged: bool,
    /// Remove a worktree with commits on no remote branch (its branch stays).
    #[serde(default)]
    pub unpushed: bool,
    /// Remove a worktree whose teardown does not run (`untrusted`, `sandboxed`).
    #[serde(default)]
    pub skip_teardown: bool,
}

impl Plan {
    /// Why the task cannot go as it is: a failed rule, or a confirmation `confirmed` lacks.
    pub fn refusal(&self, confirmed: Confirmed) -> Option<String> {
        if let Some(reason) = &self.blocked {
            return Some(reason.clone());
        }
        if let Some(r) = self.repos.iter().find(|r| r.blocked.is_some()) {
            return Some(format!(
                "{}/{}: {}",
                r.owner,
                r.repo,
                r.blocked.as_deref().unwrap_or_default()
            ));
        }
        let live = || self.repos.iter().filter(|r| !r.gone);
        if !confirmed.unmerged && live().any(|r| r.merged.is_none()) {
            return Some("the branch is not merged in every repository".into());
        }
        if !confirmed.unpushed && live().any(|r| r.unpushed > 0) {
            return Some("a repository has commits on no remote branch".into());
        }
        if !confirmed.skip_teardown && live().any(|r| r.teardown == "untrusted") {
            return Some("a teardown cannot run: its project file is not trusted".into());
        }
        if !confirmed.skip_teardown && live().any(|r| r.teardown == "sandboxed") {
            return Some(
                "a teardown does not run: a sandboxed agent could change the files it uses".into(),
            );
        }
        None
    }
}

/// What happened to one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoOutcome {
    pub owner: String,
    pub repo: String,
    pub path: String,
    pub removed: bool,
    /// Why it stays, or what was kept with its removal (the branch).
    pub note: Option<String>,
}

/// The result of a cleanup: `removed` when the task folder is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub removed: bool,
    /// Why the task stays.
    pub reason: Option<String>,
    pub repos: Vec<RepoOutcome>,
    /// The state the cleanup started from.
    pub plan: Plan,
}

/// The merged pull request of a repository's branch: `Ok(None)` when none is merged.
pub type MergedOf<'a> = dyn Fn(&TaskRepo) -> Result<Option<u64>, String> + 'a;

/// Reads the state of the task in `folder` with the repositories `repos` (the space's `repos`
/// field, or the task record). Touches nothing.
pub fn plan(
    folder: &Path,
    repos: &[TaskRepo],
    merged: &MergedOf<'_>,
    trust: Trust<'_>,
    spaces: &dyn Spaces,
) -> Result<Plan, String> {
    if repos.is_empty() {
        return Err("the task has no repository".into());
    }
    let root = canonical(folder);
    let mut blocked = None;
    if !root.is_dir() {
        blocked = Some(format!("the task folder {} is gone", folder.display()));
    } else if let Some(other) = foreign_entries(&root, repos)?.first() {
        blocked = Some(format!(
            "the task folder has another entry: {other}; it is not removed"
        ));
    }
    let view = spaces.view()?;
    let (whole, partial) = spaces_in(&view, &root);
    if blocked.is_none() && !partial.is_empty() {
        blocked = Some(format!(
            "space {} also has terminals outside the task folder",
            partial.join(", ")
        ));
    }
    let states = repos
        .iter()
        .map(|r| repo_state(&root, r, merged, trust))
        .collect();
    Ok(Plan {
        folder: folder.to_string_lossy().into_owned(),
        repos: states,
        blocked,
        spaces: whole,
    })
}

/// The entries of the folder that are neither a repository's worktree nor the task record.
fn foreign_entries(root: &Path, repos: &[TaskRepo]) -> Result<Vec<String>, String> {
    let known: Vec<PathBuf> = repos
        .iter()
        .map(|r| canonical(Path::new(&r.path)))
        .collect();
    let entries =
        std::fs::read_dir(root).map_err(|e| format!("the task folder cannot be read: {e}"))?;
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("the task folder cannot be read: {e}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == TASK_FILE || known.contains(&canonical(&entry.path())) {
            continue;
        }
        out.push(name);
    }
    out.sort();
    Ok(out)
}

fn repo_state(folder: &Path, r: &TaskRepo, merged: &MergedOf<'_>, trust: Trust<'_>) -> RepoState {
    let path = Path::new(&r.path);
    let (merged_pr, merge_error) = match merged(r) {
        Ok(pr) => (pr, None),
        Err(e) => (None, Some(e)),
    };
    let mut state = RepoState {
        owner: r.owner.clone(),
        repo: r.repo.clone(),
        path: r.path.clone(),
        branch: r.branch.clone(),
        merged: merged_pr,
        merge_error,
        unpushed: 0,
        teardown: "none",
        gone: false,
        blocked: None,
    };
    if !canonical(path).starts_with(folder) || canonical(path) == folder {
        state.blocked = Some("its worktree is not inside the task folder".into());
        return state;
    }
    if !path.exists() {
        state.gone = true;
        return state;
    }
    match local(trust.records, r) {
        Ok((_, unpushed)) => state.unpushed = unpushed,
        Err(e) => {
            state.blocked = Some(e);
            return state;
        }
    }
    state.teardown = match teardown_plan(path, trust) {
        Ok(TeardownPlan::Run(_)) if could_write(trust.records, path) => "sandboxed",
        Ok(TeardownPlan::Run(_)) => "run",
        Ok(TeardownPlan::Untrusted) => "untrusted",
        Ok(TeardownPlan::None) => "none",
        Err(e) => {
            state.blocked = Some(e);
            "none"
        }
    };
    state
}

/// The single-repo rules for the worktree of `r` (`finished_worktree::local_state`).
fn local(records: &Records, r: &TaskRepo) -> Result<(Removable, u64), String> {
    let path = Path::new(&r.path);
    let top = crate::worktree::toplevel_with(records, path)?;
    if canonical(&top) != canonical(path) {
        return Err("it is not the top of a worktree".into());
    }
    if canonical(&main_worktree_with(records, path)?) == canonical(path) {
        return Err("it is the main worktree of its repository".into());
    }
    let pushed = tracking_head(records, path, &r.branch);
    local_state(
        records,
        &Check {
            path,
            branch: Some(&r.branch),
            start: "",
            pushed: pushed.as_deref(),
        },
    )
}

/// The teardown of the worktree's project file: trusted at the worktree or, for the same content,
/// at its clone (as `multi_task` trusts the setup).
fn teardown_plan(path: &Path, trust: Trust<'_>) -> Result<TeardownPlan, String> {
    let trusted = trust.projects;
    let sources = Sources::read(&path.to_string_lossy());
    let at_worktree = project::teardown_plan(&sources, trusted);
    if !matches!(at_worktree, TeardownPlan::Untrusted) {
        return Ok(at_worktree);
    }
    let root = canonical(&main_worktree_with(trust.records, path)?);
    // git prints the clone path its own way (forward slashes on Windows, symlinks resolved): the
    // trusted key is the stored path that names the same directory.
    let key = trusted
        .keys()
        .find(|k| canonical(Path::new(k.as_str())) == root)
        .cloned()
        .unwrap_or_else(|| root.to_string_lossy().into_owned());
    let at_clone = Sources {
        root: key,
        ..sources.clone()
    };
    if matches!(gate(&at_clone, trusted, None), Gate::Run { .. }) {
        return Ok(project::teardown_plan(&at_clone, trusted));
    }
    Ok(TeardownPlan::Untrusted)
}

/// Cleans up the task: reads the [`plan`] again, refuses what `confirmed` does not cover, runs
/// each trusted teardown, checks every worktree again, closes the task's spaces, removes each
/// worktree (its branch too when every commit is on a remote branch), the task record and the
/// empty folder. Any failure before the first removal leaves everything.
pub fn cleanup(
    folder: &Path,
    repos: &[TaskRepo],
    merged: &MergedOf<'_>,
    trust: Trust<'_>,
    spaces: &dyn Spaces,
    confirmed: Confirmed,
    runner: &dyn ProcessRunner,
) -> Result<Report, String> {
    let plan = plan(folder, repos, merged, trust, spaces)?;
    let kept = |plan: Plan, reason: String, repo: Option<(&str, String)>| Report {
        removed: false,
        repos: plan
            .repos
            .iter()
            .map(|r| RepoOutcome {
                owner: r.owner.clone(),
                repo: r.repo.clone(),
                path: r.path.clone(),
                removed: false,
                note: match &repo {
                    Some((path, note)) if *path == r.path => Some(note.clone()),
                    _ => r.blocked.clone(),
                },
            })
            .collect(),
        reason: Some(reason),
        plan,
    };
    if let Some(reason) = plan.refusal(confirmed) {
        return Ok(kept(plan, reason, None));
    }
    let live: Vec<&TaskRepo> = repos
        .iter()
        .filter(|r| Path::new(&r.path).exists())
        .collect();
    for r in &live {
        if let Ok(TeardownPlan::Run(command)) = teardown_plan(Path::new(&r.path), trust)
            && !could_write(trust.records, Path::new(&r.path))
        {
            let failed = match project::run_teardown(runner, &command, Path::new(&r.path)) {
                Ok(result) if result.success() => None,
                Ok(result) => Some(result.failure_text()),
                Err(e) => Some(e),
            };
            if let Some(why) = failed {
                let reason = format!("{}/{}: the teardown failed", r.owner, r.repo);
                return Ok(kept(plan, reason, Some((&r.path, why))));
            }
        }
    }
    // A teardown may leave files behind: every rule is read again before the first removal.
    let mut removals = Vec::new();
    for r in &live {
        match local(trust.records, r) {
            Ok((removable, 0)) => removals.push((*r, removable, None)),
            Ok((removable, n)) if confirmed.unpushed => {
                let note = format!(
                    "branch {} kept: {n} commit(s) on no remote branch",
                    r.branch
                );
                removals.push((
                    *r,
                    Removable {
                        branch: None,
                        ..removable
                    },
                    Some(note),
                ));
            }
            Ok((_, n)) => {
                let why = format!("{n} commit(s) are on no remote branch");
                let reason = format!("{}/{}: {why}", r.owner, r.repo);
                return Ok(kept(plan, reason, Some((&r.path, why))));
            }
            Err(why) => {
                let reason = format!("{}/{}: {why}", r.owner, r.repo);
                return Ok(kept(plan, reason, Some((&r.path, why))));
            }
        }
    }
    for space in &plan.spaces {
        if let Err(e) = spaces.close_space(space) {
            let reason = format!("space {space} could not be closed: {e}");
            return Ok(kept(plan, reason, None));
        }
    }
    let mut outcomes: Vec<RepoOutcome> = Vec::new();
    let mut failed = None;
    for (r, removable, note) in removals {
        let outcome = |removed, note| RepoOutcome {
            owner: r.owner.clone(),
            repo: r.repo.clone(),
            path: r.path.clone(),
            removed,
            note,
        };
        if failed.is_some() {
            outcomes.push(outcome(
                false,
                Some("not removed: an earlier removal failed".into()),
            ));
            continue;
        }
        match remove(trust.records, Path::new(&r.path), &removable) {
            Ok(kept_branch) => outcomes.push(outcome(true, note.or(kept_branch))),
            Err(e) => {
                failed = Some(format!("{}/{}: {e}", r.owner, r.repo));
                outcomes.push(outcome(false, Some(e)));
            }
        }
    }
    for r in repos
        .iter()
        .filter(|r| !live.iter().any(|l| l.path == r.path))
    {
        outcomes.push(RepoOutcome {
            owner: r.owner.clone(),
            repo: r.repo.clone(),
            path: r.path.clone(),
            removed: true,
            note: Some("its worktree was gone already".into()),
        });
    }
    if let Some(reason) = failed {
        return Ok(Report {
            removed: false,
            reason: Some(reason),
            repos: outcomes,
            plan,
        });
    }
    let reason = remove_folder(folder).err();
    Ok(Report {
        removed: reason.is_none(),
        reason,
        repos: outcomes,
        plan,
    })
}

/// The task record, then the folder, only while it is empty (never recursively).
fn remove_folder(folder: &Path) -> Result<(), String> {
    match std::fs::remove_file(folder.join(TASK_FILE)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("the task record could not be removed: {e}")),
    }
    std::fs::remove_dir(folder)
        .map_err(|e| format!("the task folder {} stays: {e}", folder.display()))
}

#[cfg(test)]
#[path = "multi_task_cleanup_tests.rs"]
mod tests;
