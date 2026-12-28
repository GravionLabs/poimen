//! The ignored files a project lists for new task worktrees (#1379): `worktree.copy` of the
//! project file and the lines of `.worktreeinclude` at the repository root, both paths or globs
//! relative to the root. [`after_create`] copies the matches from the main worktree into a worktree
//! `task_worktree` has just created, only when `trust::gate` allows the project (the patterns are
//! part of the trusted content, [`crate::trust::Sources`]).
//!
//! Only files git ignores are copied (`git ls-files --others --ignored`): tracked files and
//! untracked files that are not ignored are skipped. A file is never overwritten (created with
//! `create_new`), a symlink whose target is outside the repository is skipped, and no directory
//! is created through a symlink of the new worktree.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::sandbox_roots::Records;
use crate::trust::{Gate, Sources};
use crate::worktree::Worktree;

/// The include file at the repository root: one pattern per line, `#` starts a comment.
pub const INCLUDE_FILE: &str = ".worktreeinclude";

/// The patterns of an include file: trimmed lines without blank lines and `#` comments.
pub fn include_patterns(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// Every pattern of `sources`: `worktree.copy` of the project file, then `.worktreeinclude`.
pub fn patterns(sources: &Sources) -> Vec<String> {
    let mut out = Vec::new();
    if let Some((path, text)) = &sources.project {
        let config = crate::project::parse(path, text, crate::project::platform()).config;
        out.extend(config.worktree_copy);
    }
    if let Some((_, text)) = &sources.include {
        out.extend(include_patterns(text));
    }
    out
}

/// What [`after_create`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CopyReport {
    /// The patterns were listed, but the project is not trusted: nothing was copied.
    pub untrusted: bool,
    /// Copied files, relative to the root with `/`.
    pub copied: Vec<String>,
    /// Patterns or files left out, with the reason.
    pub skipped: Vec<(String, String)>,
}

/// Copies the listed ignored files of the main worktree of `repo_dir` into `worktree` when it was
/// just created and the project files of the main worktree pass `trust::gate` against `trusted`.
/// Never fails: what could not be copied is in [`CopyReport::skipped`].
pub fn after_create(
    records: &Records,
    repo_dir: &str,
    worktree: &Worktree,
    trusted: &BTreeMap<String, String>,
) -> CopyReport {
    if !worktree.created {
        return CopyReport::default();
    }
    let Ok(main) = crate::worktree::main_worktree_with(records, Path::new(repo_dir)) else {
        return CopyReport::default();
    };
    let root = crate::worktree::toplevel_with(records, &main).unwrap_or(main);
    let root = root.to_string_lossy().into_owned();
    let sources = Sources::read(&root);
    let patterns = patterns(&sources);
    if patterns.is_empty() {
        return CopyReport::default();
    }
    match crate::trust::gate(&sources, trusted, None) {
        Gate::Run { .. } => copy_ignored(
            records,
            Path::new(&root),
            Path::new(&worktree.path),
            &patterns,
        ),
        _ => CopyReport {
            untrusted: true,
            ..CopyReport::default()
        },
    }
}

/// [`after_create`] with the trusted projects of the user config under `home` (none: nothing is
/// trusted), for `task_worktree`.
pub fn after_task(records: &Records, home: Option<&Path>, repo_dir: &str, worktree: &Worktree) {
    let trusted = home.map(crate::settings::trusted_projects);
    after_create(records, repo_dir, worktree, &trusted.unwrap_or_default());
}

/// Why `pattern` is refused, `None` when it is a relative path or glob inside the root.
fn refused(pattern: &str) -> Option<&'static str> {
    let path = Path::new(pattern);
    if pattern.starts_with('!') {
        Some("negation is not supported")
    } else if pattern.starts_with(':') {
        Some("pathspec magic is not supported")
    } else if path.is_absolute() || pattern.starts_with(['/', '\\']) || path.has_root() {
        Some("not relative to the repository root")
    } else if path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
    {
        Some("leaves the repository")
    } else {
        None
    }
}

/// Copies the files of `main` that git ignores and that match `patterns` into `worktree` (same
/// relative path). Pure apart from git and the file system; the caller has passed the trust gate.
pub fn copy_ignored(
    records: &Records,
    main: &Path,
    worktree: &Path,
    patterns: &[String],
) -> CopyReport {
    let mut report = CopyReport::default();
    let mut specs = Vec::new();
    for p in patterns {
        match refused(p) {
            Some(why) => report.skipped.push((p.clone(), why.into())),
            None => specs.push(format!(":(glob){}", p.replace('\\', "/"))),
        }
    }
    if specs.is_empty() {
        return report;
    }
    let (Ok(main_c), Ok(wt_c)) = (fs::canonicalize(main), fs::canonicalize(worktree)) else {
        report
            .skipped
            .push((main.display().to_string(), "not a directory".into()));
        return report;
    };
    let mut args = vec![
        "ls-files",
        "-z",
        "--others",
        "--ignored",
        "--exclude-standard",
        "--",
    ];
    args.extend(specs.iter().map(String::as_str));
    let listed = match crate::worktree::git_with(records, main, &args) {
        Ok(out) => out,
        Err(e) => {
            report.skipped.push((specs.join(" "), e));
            return report;
        }
    };
    for rel in listed
        .split('\0')
        .filter(|r| !r.is_empty() && !r.ends_with('/'))
    {
        match copy_one(&main_c, &wt_c, rel) {
            Ok(()) => report.copied.push(rel.to_owned()),
            Err(why) => report.skipped.push((rel.to_owned(), why)),
        }
    }
    report
}

/// Copies `rel` from `main` to `worktree`, both canonical.
fn copy_one(main: &Path, worktree: &Path, rel: &str) -> Result<(), String> {
    // Joined per component: git lists `a/b`, and a verbatim `\\?\` root on Windows keeps a `/`.
    let source = fs::canonicalize(rel.split('/').fold(main.to_path_buf(), |p, c| p.join(c)))
        .map_err(|e| e.to_string())?;
    if !source.starts_with(main) {
        return Err("a symlink out of the repository".into());
    }
    if source.starts_with(worktree) {
        return Err("inside the new worktree".into());
    }
    if !source.is_file() {
        return Err("not a file".into());
    }
    let rel = Path::new(rel);
    let name = rel.file_name().ok_or("no file name")?;
    let dir = make_dirs(worktree, rel.parent().unwrap_or(Path::new("")))?;
    let target = dir.join(name);
    let mut to = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => "exists in the worktree".to_owned(),
            _ => e.to_string(),
        })?;
    let mut from = fs::File::open(&source).map_err(|e| e.to_string())?;
    std::io::copy(&mut from, &mut to).map_err(|e| e.to_string())?;
    if let Ok(meta) = fs::metadata(&source) {
        let _ = to.set_permissions(meta.permissions());
    }
    Ok(())
}

/// Creates `rel` below `root` one directory at a time; a component that is a symlink or no
/// directory is refused, so nothing is written outside `root`.
fn make_dirs(root: &Path, rel: &Path) -> Result<PathBuf, String> {
    let mut dir = root.to_path_buf();
    for part in rel.components() {
        let Component::Normal(part) = part else {
            return Err("not a plain relative path".into());
        };
        dir.push(part);
        match fs::symlink_metadata(&dir) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!("{} is a symlink in the worktree", dir.display()));
            }
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(format!("{} is not a directory", dir.display())),
            Err(_) => fs::create_dir(&dir).map_err(|e| e.to_string())?,
        }
    }
    Ok(dir)
}

#[cfg(test)]
#[path = "worktree_copy_tests.rs"]
mod tests;
