//! Removing a linked worktree, never forced.

use std::path::{Path, PathBuf};

use crate::git_command::shared_worktree;
use crate::sandbox_roots::Records;
use crate::worktree::{canonical, git_with, normalize};
use crate::worktree_dir::place_of;

/// Removes the worktree `path` of the repository at `root` unless it has changes or is locked.
/// Where a sandboxed process could write, poimen does the steps of `git worktree remove` itself.
pub(crate) fn remove_worktree(records: &Records, root: &Path, path: &str) -> Result<(), String> {
    // git refuses an untracked file only while its own status shows it.
    let untracked = "status.showUntrackedFiles=normal";
    match shared_worktree(records, &root.join(path))? {
        Some([top, git_dir, common]) => {
            remove_shared(records, root, &root.join(path), &top, &git_dir, &common)
        }
        None => git_with(
            records,
            root,
            &["-c", untracked, "worktree", "remove", path],
        )
        .map(drop),
    }
}

/// Where a worktree at `path` lies. Not over a link in its own place, which leads to another
/// worktree, or over one a sandboxed process could have made; a link of the user above it is fine.
fn worktree_place(records: &Records, path: &Path) -> Result<PathBuf, &'static str> {
    let path = normalize(path);
    let own = path.symlink_metadata();
    if own.is_ok_and(|m| m.is_symlink()) || place_of(records, &path).is_err() {
        return Err("its path leads over a link");
    }
    Ok(canonical(&path))
}

/// The git directories in `common` whose worktree git lists at `top`.
fn listed_at(records: &Records, common: &Path, top: &Path) -> Vec<PathBuf> {
    let dirs = std::fs::read_dir(common.join("worktrees"));
    let dirs = dirs
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path());
    dirs.filter(|dir| {
        // Written by git with the worktree; relative with `worktree.useRelativePaths`.
        let back = std::fs::read_to_string(dir.join("gitdir")).unwrap_or_default();
        let back = dir.join(back.trim_end());
        back.file_name() == Some(".git".as_ref())
            && back
                .parent()
                .is_some_and(|at| worktree_place(records, at).is_ok_and(|at| at == top))
    })
    .collect()
}

fn remove_shared(
    records: &Records,
    root: &Path,
    path: &Path,
    top: &Path,
    git_dir: &Path,
    common: &Path,
) -> Result<(), String> {
    let not_removed = |why: &str| Err(format!("{} is not removed: {why}", path.display()));
    let place = match worktree_place(records, path) {
        Ok(place) => place,
        Err(why) => return not_removed(why),
    };
    if place != top {
        return not_removed("it is not the top of a worktree");
    }
    let own = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    if canonical(Path::new(&git_with(records, root, &own)?)) != common {
        return not_removed("it belongs to another repository");
    }
    if git_dir.parent() != Some(&common.join("worktrees")) {
        return not_removed("it is the main worktree");
    }
    // Two at one place: a link leads from the place of one to the other.
    if listed_at(records, common, top) != [git_dir] {
        return not_removed("its git directory belongs to another worktree");
    }
    if git_dir.join("locked").exists() {
        return not_removed("it is locked");
    }
    // The repository of a submodule stays there when a commit takes the submodule out.
    let modules = git_dir.join("modules").symlink_metadata().is_ok();
    let entries = git_with(records, top, &["ls-files", "--stage"])?;
    if modules || entries.lines().any(|entry| entry.starts_with("160000 ")) {
        return not_removed("it has a submodule");
    }
    let status = ["status", "--porcelain", "--untracked-files=normal"];
    if !git_with(records, top, &status)?.is_empty() {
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
