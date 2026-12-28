//! The one place that starts git (the `git-calls` ratchet). A repository names programs in its
//! configuration (`core.fsmonitor`, `filter.*`, hooks), and a sandboxed agent can write a
//! repository; poimen runs git outside the sandbox. So a repository a sandboxed process could
//! write is only opened through the git directory whose configuration that process could not write
//! ([`crate::sandbox_roots`]), whatever `.git` and `commondir` say now, or not at all.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::sandbox_roots::{self, Records, Roots};

/// Set for every call: no program that watches the files, no `ext::` URL, which is a command.
const SAFE: [(&str, &str); 2] = [("core.fsmonitor", "false"), ("protocol.ext.allow", "never")];
const NO_HOOKS: (&str, &str) = ("core.hooksPath", "/dev/null");

/// The repository a call is held to.
#[derive(Debug, PartialEq, Eq)]
struct Pinned {
    git_dir: PathBuf,
    common: PathBuf,
    top: PathBuf,
}

/// Where and how git may run for a directory.
#[derive(Debug, Default, PartialEq, Eq)]
struct Place {
    /// The directory without links, when records exist: a link may be changed after the check.
    dir: Option<PathBuf>,
    pinned: Option<Pinned>,
    /// A sandboxed process may write the working tree, and so what a hook runs.
    hooks_off: bool,
    /// A sandboxed process could write something git may look into from here.
    shared: bool,
}

/// The calls that keep the user's hooks in a checkout no sandboxed process writes: they run on
/// the files there. Any other may bring files of a branch such a process wrote.
const OWN_FILES: [&str; 2] = ["commit", "push"];

fn refused(what: &Path) -> String {
    format!(
        "{} could be changed by a sandboxed agent, so poimen does not run git there",
        what.display()
    )
}

/// The first `.git` at or above `dir` and the directory that holds it.
fn find(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    dir.ancestors()
        .map(|top| (top.join(".git"), top.to_owned()))
        .find(|(git, _)| git.exists())
}

/// The git directory `.git` stands for and the common one. The common one of a linked worktree
/// follows from its place (`<common>/worktrees/<name>`), not from its `commondir` file.
fn git_dirs(git: &Path) -> Option<(PathBuf, PathBuf)> {
    let own = if git.is_dir() {
        git.canonicalize().ok()?
    } else {
        let text = std::fs::read_to_string(git).ok()?;
        let target = text.strip_prefix("gitdir:")?.trim();
        git.parent()?.join(target).canonicalize().ok()?
    };
    let common = match own.parent() {
        Some(list) if list.file_name() == Some(OsStr::new("worktrees")) => list.parent()?,
        _ => &own,
    };
    Some((own.clone(), common.to_owned()))
}

fn place(dir: &Path, roots: &Roots) -> Result<Place, String> {
    if roots.is_empty() {
        return Ok(Place::default());
    }
    let dir = dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    let writable = roots.writable(&dir);
    let Some((git, top)) = find(&dir) else {
        // Not left to git, which also takes a directory that looks like a bare repository.
        return if writable {
            Err(format!("{} is not in a git repository", dir.display()))
        } else {
            Ok(Place {
                dir: Some(dir),
                ..Place::default()
            })
        };
    };
    let Some((git_dir, common)) = git_dirs(&git) else {
        return if writable {
            Err(refused(&git))
        } else {
            Ok(Place {
                dir: Some(dir),
                ..Place::default()
            })
        };
    };
    if !roots.trusted(&common) {
        return Err(refused(&common));
    }
    let involved = writable || roots.writable(&git_dir) || roots.common.contains(&common);
    if involved {
        check_worktree_config(&git_dir)?;
    }
    let inside = |w: &PathBuf| w.starts_with(&top) || w.starts_with(&common);
    Ok(Place {
        hooks_off: roots.writable(&top),
        shared: involved || roots.write.iter().any(inside),
        pinned: involved.then_some(Pinned {
            git_dir,
            common,
            top,
        }),
        dir: Some(dir),
    })
}

/// `config.worktree` of a worktree made while a sandbox ran is not write protected: only the keys
/// git itself puts there are accepted.
fn check_worktree_config(git_dir: &Path) -> Result<(), String> {
    let file = git_dir.join("config.worktree");
    if !file.exists() {
        return Ok(());
    }
    let out = crate::gui_path::command("git")
        .args(["config", "--no-includes", "--name-only", "--list", "--file"])
        .arg(&file)
        .current_dir("/")
        .output()
        .map_err(|e| format!("git could not be started: {e}"))?;
    let known = [
        "core.bare",
        "core.sparsecheckout",
        "core.sparsecheckoutcone",
        "index.sparse",
    ];
    let names = String::from_utf8_lossy(&out.stdout);
    if out.status.success() && names.lines().all(|name| known.contains(&name)) {
        Ok(())
    } else {
        Err(refused(&file))
    }
}

/// Where the subcommand stands in `args`.
fn subcommand(args: &[&OsStr]) -> usize {
    let mut at = 0;
    while let Some(arg) = args.get(at).and_then(|a| a.to_str()) {
        match arg {
            "-c" | "-C" => at += 2,
            _ if arg.starts_with('-') => at += 1,
            _ => break,
        }
    }
    at
}

/// `args` with what keeps git out of the submodules: a nested repository has a configuration of
/// its own, and `.gitmodules` wins over the settings that would keep git out.
fn without_submodules(args: &[&OsStr]) -> Vec<OsString> {
    let mut out: Vec<OsString> = args.iter().map(|a| (*a).to_owned()).collect();
    let at = subcommand(args);
    let has = |flag: &str| {
        args.iter()
            .any(|a| a.to_str().is_some_and(|a| a.starts_with(flag)))
    };
    let flag = match args.get(at).and_then(|a| a.to_str()) {
        Some("status" | "diff") if !has("--ignore-submodules") && !has("--no-index") => {
            "--ignore-submodules=dirty"
        }
        Some("fetch" | "pull" | "push") => "--no-recurse-submodules",
        _ => return out,
    };
    out.insert(at + 1, flag.into());
    out
}

fn build(dir: &Path, args: &[&OsStr], roots: &Roots) -> Result<Command, String> {
    let place = place(dir, roots)?;
    let name = args.get(subcommand(args)).and_then(|a| a.to_str());
    let own_files = name.is_some_and(|name| OWN_FILES.contains(&name));
    let mut cmd = crate::gui_path::command("git");
    cmd.arg("-C").arg(place.dir.as_deref().unwrap_or(dir));
    for (key, value) in config(&place, own_files) {
        cmd.arg("-c").arg(format!("{key}={value}"));
    }
    if place.shared {
        cmd.args(without_submodules(args));
    } else {
        cmd.args(args);
    }
    pin(&mut cmd, &place);
    Ok(cmd)
}

fn config(place: &Place, own_files: bool) -> impl Iterator<Item = (&'static str, &'static str)> {
    let off = place.hooks_off || (place.pinned.is_some() && !own_files);
    SAFE.into_iter().chain(off.then_some(NO_HOOKS))
}

fn pin(cmd: &mut Command, place: &Place) {
    if let Some(pinned) = &place.pinned {
        cmd.env("GIT_DIR", &pinned.git_dir)
            .env("GIT_COMMON_DIR", &pinned.common)
            .env("GIT_WORK_TREE", &pinned.top);
    }
}

/// The roots of `records`; records that could not be read are an error, so git does not run.
fn known(records: &Records) -> Result<&Roots, String> {
    records.as_ref().map_err(Clone::clone)
}

/// [`git_with`] for a caller that works for the user as a whole: reads the user's records.
pub fn git<S: AsRef<OsStr>>(dir: impl AsRef<Path>, args: &[S]) -> Result<Command, String> {
    git_with(&sandbox_roots::load(), dir, args)
}

/// `git -C dir <args>` (argv, no shell) under what `records` say; an error says why git is not run
/// there.
pub fn git_with<S: AsRef<OsStr>>(
    records: &Records,
    dir: impl AsRef<Path>,
    args: &[S],
) -> Result<Command, String> {
    let args: Vec<&OsStr> = args.iter().map(AsRef::as_ref).collect();
    build(dir.as_ref(), &args, known(records)?)
}

/// The working tree, git directory and common directory of the worktree at `dir` when a sandboxed
/// process could write its repository; an error when git is not run there.
pub(crate) fn shared_worktree(
    records: &Records,
    dir: &Path,
) -> Result<Option<[PathBuf; 3]>, String> {
    let place = place(dir, known(records)?)?;
    Ok(place.pinned.map(|p| [p.top, p.git_dir, p.common]))
}

/// `git <args>` that belongs to no repository (`clone`, `init`).
pub fn git_outside<S: AsRef<OsStr>>(program: &OsStr, args: &[S]) -> Command {
    let mut cmd = crate::gui_path::command(program);
    for (key, value) in SAFE {
        cmd.arg("-c").arg(format!("{key}={value}"));
    }
    cmd.args(args);
    cmd
}

/// Runs `cmd`, a program that calls git itself (`gh`), in `dir` under the rules of [`git`].
pub fn in_repository(cmd: &mut Command, dir: impl AsRef<Path>) -> Result<(), String> {
    in_repository_with(&sandbox_roots::load(), cmd, dir)
}

fn in_repository_with(
    records: &Records,
    cmd: &mut Command,
    dir: impl AsRef<Path>,
) -> Result<(), String> {
    let place = place(dir.as_ref(), known(records)?)?;
    cmd.current_dir(place.dir.as_deref().unwrap_or(dir.as_ref()));
    let given = std::env::var("GIT_CONFIG_COUNT").ok();
    let mut n: usize = given.and_then(|n| n.parse().ok()).unwrap_or(0);
    for (key, value) in config(&place, false) {
        cmd.env(format!("GIT_CONFIG_KEY_{n}"), key)
            .env(format!("GIT_CONFIG_VALUE_{n}"), value);
        n += 1;
    }
    cmd.env("GIT_CONFIG_COUNT", n.to_string());
    pin(cmd, &place);
    Ok(())
}

#[cfg(all(test, unix))]
#[path = "git_command_tests.rs"]
mod tests;
