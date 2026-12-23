//! Removing a linked worktree, never forced.

use std::path::Path;

use crate::git_command::shared_worktree;
use crate::worktree::{canonical, git};

/// Removes the worktree `path` of the repository at `root` unless it has changes or is locked.
/// `git worktree remove` starts a second git in the worktree, for which nothing was checked, so
/// where a sandboxed process could write poimen does the same steps itself.
pub(crate) fn remove_worktree(root: &Path, path: &str) -> Result<(), String> {
    // git refuses an untracked file only while its own status shows it.
    let untracked = "status.showUntrackedFiles=normal";
    match shared_worktree(&root.join(path))? {
        Some([top, git_dir, common]) => remove_shared(&root.join(path), &top, &git_dir, &common),
        None => git(root, &["-c", untracked, "worktree", "remove", path]).map(drop),
    }
}

fn remove_shared(path: &Path, top: &Path, git_dir: &Path, common: &Path) -> Result<(), String> {
    let not_removed = |why: &str| Err(format!("{} is not removed: {why}", path.display()));
    if canonical(path) != top {
        return not_removed("it is not the top of a worktree");
    }
    if git_dir.parent() != Some(&common.join("worktrees")) {
        return not_removed("it is the main worktree");
    }
    // Written by git with the worktree; relative with `worktree.useRelativePaths`.
    let back = std::fs::read_to_string(git_dir.join("gitdir")).unwrap_or_default();
    if canonical(&git_dir.join(back.trim_end())) != canonical(&top.join(".git")) {
        return not_removed("its git directory belongs to another worktree");
    }
    if git_dir.join("locked").exists() {
        return not_removed("it is locked");
    }
    let entries = git(top, &["ls-files", "--stage"])?;
    if entries.lines().any(|entry| entry.starts_with("160000 ")) {
        return not_removed("it has a submodule");
    }
    let status = ["status", "--porcelain", "--untracked-files=normal"];
    if !git(top, &status)?.is_empty() {
        return not_removed("it has uncommitted or untracked changes");
    }
    // Asked again right before: a directory above may have become a link meanwhile.
    let remove = |dir: &Path| {
        if canonical(dir) != dir {
            return Err(format!("{} was replaced", dir.display()));
        }
        std::fs::remove_dir_all(dir)
            .map_err(|e| format!("{} could not be removed: {e}", dir.display()))
    };
    remove(top)?;
    remove(git_dir)?;
    // As git leaves it; not empty with another worktree.
    let _ = std::fs::remove_dir(common.join("worktrees"));
    Ok(())
}

#[cfg(all(test, unix))]
#[path = "worktree_remove_tests.rs"]
mod tests;
