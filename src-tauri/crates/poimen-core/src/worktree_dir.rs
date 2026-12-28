//! Where a new worktree goes (`tasks.worktreeDir`) and the entry in `.git/info/exclude` that
//! keeps one inside its repository out of `git status`.

use crate::sandbox_roots::{Records, Roots};
use crate::tasks::TaskVars;
use crate::worktree::{git_ok_with, git_with, normalize};
use crate::worktree_names::{dir_name, expand_dir};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// How many links one path may follow, as the system limits it.
const MAX_LINKS: usize = 40;

/// Refuses `path` when a link on the way to it, or itself, lies where a sandboxed process could
/// make one: what poimen writes there would land elsewhere.
fn no_shared_link(path: &Path, roots: &Roots) -> Result<(), String> {
    if roots.is_empty() {
        return Ok(());
    }
    let parts = |path: &Path| -> Vec<std::ffi::OsString> {
        let parts = path.components().rev();
        parts.map(|c| c.as_os_str().to_owned()).collect()
    };
    let mut left = parts(path);
    let mut at = PathBuf::new();
    let mut links = 0;
    while let Some(part) = left.pop() {
        if part == ".." {
            at.pop();
            continue;
        }
        let next = at.join(&part);
        let Ok(target) = std::fs::read_link(&next) else {
            at = next;
            continue;
        };
        links += 1;
        // `at` has no links; on a file system that ignores case it may be spelled otherwise.
        let real = at.canonicalize().unwrap_or_else(|_| at.clone());
        if roots.writable(&real) || links > MAX_LINKS {
            return Err(format!(
                "{} is a link a sandboxed agent could have made, so poimen writes nothing there",
                next.display()
            ));
        }
        left.extend(parts(&target));
    }
    Ok(())
}

/// Where a file or directory poimen makes at `path` lies, without links; an error when a
/// sandboxed process could have led it elsewhere, or when `records` could not be read.
pub fn place_of(records: &Records, path: &Path) -> Result<PathBuf, String> {
    no_shared_link(path, records.as_ref().map_err(Clone::clone)?)?;
    let mut rest = Vec::new();
    for dir in path.ancestors() {
        if let Ok(real) = dir.canonicalize() {
            return Ok(rest.iter().rev().fold(real, |at, part| at.join(part)));
        }
        rest.extend(dir.file_name());
    }
    Ok(path.to_owned())
}

/// Runs `git worktree add` with `args`, which makes the worktree `path` of the repository at
/// `root`.
pub(crate) fn add_worktree(
    records: &Records,
    root: &Path,
    path: &Path,
    args: &[&str],
) -> Result<(), String> {
    let place = place_of(records, path)?;
    git_with(records, root, &[&["worktree", "add"], args].concat())?;
    // Nothing is removed: what is there now may be somebody else's.
    if place_of(records, path)? != place {
        return Err(format!(
            "{} was replaced while its worktree was made; look there before you use it",
            path.display()
        ));
    }
    Ok(())
}

/// The place of a new worktree of a repository.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Target {
    /// The worktree.
    pub path: PathBuf,
    /// What an ignore rule has to cover: the configured folder, or the worktree itself.
    ignore: PathBuf,
}

/// The directory name of the worktree of `branch`: the branch with `/` and the characters a file
/// system refuses replaced by `-` (on Windows also its device names and trailing dots).
pub(crate) fn branch_slug(branch: &str) -> String {
    let name = branch
        .chars()
        .map(|c| if "/\\<>:\"|?*".contains(c) { '-' } else { c })
        .collect();
    dir_name(name, cfg!(windows))
}

/// `dir` from the setting, relative to the main worktree `root` unless it is absolute.
fn resolve(root: &Path, dir: &str) -> PathBuf {
    normalize(&root.join(dir))
}

/// The worktree of `branch` for the setting `setting`: without a placeholder it names the folder
/// the worktree is created in, as `<folder>/<branch slug>`; with one it is the template of the
/// whole worktree path.
pub(crate) fn target(root: &Path, setting: &str, vars: &TaskVars, branch: &str) -> Target {
    if setting.contains('{') {
        let path = resolve(root, &expand_dir(setting, vars, cfg!(windows)));
        return Target {
            ignore: path.clone(),
            path,
        };
    }
    let folder = resolve(root, setting);
    let path = folder.join(branch_slug(branch));
    // The repository itself as the folder: only the worktree may be ignored.
    let ignore = if folder == normalize(root) {
        path.clone()
    } else {
        folder
    };
    Target { path, ignore }
}

impl Target {
    /// Adds `/<folder>/` to `.git/info/exclude` of the repository at `root` when the worktree lies
    /// inside it and no ignore rule covers it yet. Written once.
    pub(crate) fn exclude(&self, records: &Records, root: &Path) -> Result<(), String> {
        // One writer at a time: two starts must not both add the line.
        static WRITING: Mutex<()> = Mutex::new(());
        let top = normalize(root);
        let (Ok(path), Ok(ignore)) = (self.path.strip_prefix(&top), self.ignore.strip_prefix(&top))
        else {
            return Ok(()); // outside the repository
        };
        let slashed = |p: &Path| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        };
        let (path, ignore) = (slashed(path), slashed(ignore));
        if path.is_empty() || ignore.is_empty() {
            return Ok(());
        }
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        // The trailing slash: the worktree does not exist yet, and `dir/` rules must match it.
        if git_ok_with(
            records,
            root,
            &["check-ignore", "-q", "--", &format!("{path}/")],
        ) {
            return Ok(());
        }
        let mut line = String::from("/");
        for c in ignore.chars() {
            if "\\*?[".contains(c) {
                line.push('\\');
            }
            line.push(c);
        }
        line.push('/');
        // Not `--git-path info/exclude`: git follows a link there before it prints the path.
        let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        let file = Path::new(&git_with(records, root, &common)?).join("info/exclude");
        place_of(records, &file)?;
        append_line(&file, &line)
            .map_err(|e| format!("{} could not be written: {e}", file.display()))
    }
}

/// Appends `line` to `file` unless it has that line, creating the file and its directory.
fn append_line(file: &Path, line: &str) -> std::io::Result<()> {
    let old = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if String::from_utf8_lossy(&old).lines().any(|l| l == line) {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let newline = if old.is_empty() || old.ends_with(b"\n") {
        ""
    } else {
        "\n"
    };
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)?
        .write_all(format!("{newline}{line}\n").as_bytes())
}

#[cfg(test)]
#[path = "worktree_dir_tests.rs"]
mod tests;
