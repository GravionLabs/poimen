//! Where a new worktree goes (`tasks.worktreeDir`) and the entry in `.git/info/exclude` that
//! keeps one inside its repository out of `git status`.

use crate::tasks::TaskVars;
use crate::worktree::{git, git_ok, normalize};
use crate::worktree_names::{dir_name, expand_dir};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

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
    pub(crate) fn exclude(&self, root: &Path) -> Result<(), String> {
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
        if git_ok(root, &["check-ignore", "-q", "--", &format!("{path}/")]) {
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
        let file = PathBuf::from(git(
            root,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-path",
                "info/exclude",
            ],
        )?);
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
