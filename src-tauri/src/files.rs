//! The files below a pane root (#1401): the entries of one directory, a fuzzy search of the file
//! names and a watch of a directory's entries. Nothing here writes (`file_ops.rs` does), and every listing, search and
//! watch is refused outside the directories of the open spaces and the roots of their panes.

use crate::file_preview::{Handle, watch_events};
use crate::{Shared, home_dir, spaces};
use ignore::WalkBuilder;
use poimen_core::snapshot::{Snapshot, Terminal};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

/// Most entries one search walks; what lies beyond is not found.
const MAX_WALK: usize = 50_000;

/// Most results one search returns, whatever limit it asks for.
const MAX_RESULTS: usize = 200;

/// Longest a stream of changes holds back the next `fs-changed` event.
const MAX_BURST: Duration = Duration::from_secs(1);

const OUTSIDE_ROOTS: &str = "The directory is not the root of an open space or pane";
const OUTSIDE: &str = "The path is outside the root";

/// What a directory entry is; a symlink is not followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Dir,
    File,
    Symlink,
}

/// One entry of `fs_list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    /// Excluded by the ignore rules of git, itself or through a directory above it.
    pub ignored: bool,
}

/// The nearest directory at or above `dir` that holds `.git` (a linked worktree has a file).
fn git_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|a| a.join(".git").exists())
        .map(Path::to_path_buf)
}

/// The root of a pane (ADR 0023): the git root of its `foreground_cwd`, else of its `cwd`, else
/// outside a repository its directory.
fn pane_root(terminal: &Terminal) -> Option<PathBuf> {
    [&terminal.foreground_cwd, &terminal.cwd]
        .into_iter()
        .filter_map(|d| canonical(d.as_deref()?))
        .find_map(|d| git_root(&d))
        .or_else(|| canonical(terminal.dir()?))
}

/// A canonical path without the verbatim prefix Windows resolves to: the frontend shows it and
/// joins names to it with `/`.
fn plain(path: &str) -> String {
    match path.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => rest.to_owned(),
        },
        None => path.to_owned(),
    }
}

/// The root of the local terminal `pane`, as [`allowed_root`] accepts it.
fn root_of(pane: &str, snapshot: &Snapshot) -> Result<String, String> {
    snapshot
        .terminals
        .iter()
        .find(|t| t.terminal_id == pane)
        .and_then(pane_root)
        .map(|root| plain(&root.to_string_lossy()))
        .ok_or_else(|| "The pane has no directory".to_owned())
}

/// `path` with every symlink resolved; `None` for a relative or missing one.
fn canonical(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    path.is_absolute().then(|| path.canonicalize().ok())?
}

/// `root` resolved, when it is the directory of a space or the root of a pane.
pub(crate) fn allowed_root(root: &str, snapshot: &Snapshot) -> Result<PathBuf, String> {
    let root = canonical(root).ok_or(OUTSIDE_ROOTS)?;
    let space = snapshot
        .spaces
        .iter()
        .filter_map(|s| canonical(s.cwd.as_deref()?))
        .any(|dir| dir == root);
    let allowed = space
        || snapshot
            .terminals
            .iter()
            .any(|t| pane_root(t).is_some_and(|dir| dir == root));
    if allowed && root.is_dir() {
        Ok(root)
    } else {
        Err(OUTSIDE_ROOTS.into())
    }
}

pub(crate) fn is_git(name: &std::ffi::OsStr) -> bool {
    name.eq_ignore_ascii_case(".git")
}

/// `dir` (absolute, or relative to `root`) resolved, when it is a directory inside the resolved
/// `root` and not inside a `.git` directory.
fn inside(root: &Path, dir: &str) -> Result<PathBuf, String> {
    let dir = root.join(dir).canonicalize().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "The directory does not exist".to_owned(),
        _ => e.to_string(),
    })?;
    let below = dir.strip_prefix(root).map_err(|_| OUTSIDE)?;
    if below
        .components()
        .any(|c| matches!(c, Component::Normal(name) if is_git(name)))
    {
        return Err("The .git directory is not listed".into());
    }
    if !dir.is_dir() {
        return Err("Not a directory".into());
    }
    Ok(dir)
}

/// A walk of `root` without `.git` that follows the ignore rules of git and no symlink.
fn walker(root: &Path) -> WalkBuilder {
    let mut walk = WalkBuilder::new(root);
    walk.hidden(false).ignore(false).follow_links(false);
    walk
}

/// The names in `dir` the ignore rules of git keep. One walk from `root` down to `dir`, so a
/// directory above that is ignored leaves none.
fn kept(root: &Path, dir: &Path) -> HashSet<std::ffi::OsString> {
    let depth = dir.strip_prefix(root).map_or(0, |p| p.components().count());
    let target = dir.to_path_buf();
    walker(root)
        .max_depth(Some(depth + 1))
        .filter_entry(move |e| {
            target.starts_with(e.path()) || e.path().parent() == Some(target.as_path())
        })
        .build()
        .filter_map(Result::ok)
        .filter(|e| e.path().parent() == Some(dir))
        .map(|e| e.file_name().to_owned())
        .collect()
}

/// The entries of `dir` below the resolved `root`: directories first, then by name. Names with a
/// leading dot only with `hidden`; `.git` never.
pub fn list(root: &Path, dir: &str, hidden: bool) -> Result<Vec<Entry>, String> {
    let dir = inside(root, dir)?;
    let kept = kept(root, &dir);
    let mut entries: Vec<Entry> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let os_name = entry.file_name();
            let name = os_name.to_string_lossy().into_owned();
            if is_git(&os_name) || (!hidden && name.starts_with('.')) {
                return None;
            }
            let file_type = entry.file_type().ok()?;
            let kind = if file_type.is_symlink() {
                Kind::Symlink
            } else if file_type.is_dir() {
                Kind::Dir
            } else {
                Kind::File
            };
            Some(Entry {
                name,
                kind,
                ignored: !kept.contains(&os_name),
            })
        })
        .collect();
    entries.sort_by_cached_key(|e| (e.kind != Kind::Dir, e.name.to_lowercase(), e.name.clone()));
    Ok(entries)
}

/// How well the characters of `query` (lowercase) appear in order in `text`; `None` when they do
/// not. A character right after the previous one or at the start of a word counts more.
fn subsequence(query: &[char], text: &str) -> Option<i64> {
    let mut wanted = query.iter().peekable();
    let (mut score, mut previous, mut adjacent) = (0, None::<char>, false);
    for c in text.chars() {
        let Some(&&next) = wanted.peek() else {
            break;
        };
        let hit = c.to_lowercase().next() == Some(next);
        if hit {
            let word_start = previous.is_none_or(|p| {
                matches!(p, '/' | '_' | '-' | '.' | ' ') || (p.is_lowercase() && c.is_uppercase())
            });
            score += 1 + if adjacent { 5 } else { 0 } + if word_start { 3 } else { 0 };
            wanted.next();
        }
        adjacent = hit;
        previous = Some(c);
    }
    wanted.peek().is_none().then_some(score)
}

/// The rank of the relative path `path` for `query`: a match within the file name ranks above one
/// that needs the directories.
fn rank(query: &[char], path: &str) -> Option<(bool, i64)> {
    let name = path.rsplit('/').next().unwrap_or(path);
    match subsequence(query, name) {
        Some(score) => Some((true, score)),
        None => subsequence(query, path).map(|score| (false, score)),
    }
}

/// [`search`] over at most `max_walk` entries.
fn search_capped(root: &Path, query: &str, limit: usize, max_walk: usize) -> Vec<String> {
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '\\' { '/' } else { c })
        .flat_map(char::to_lowercase)
        .collect();
    let mut found: Vec<((bool, i64), String)> = walker(root)
        .sort_by_file_name(Ord::cmp)
        .filter_entry(|e| !is_git(e.file_name()))
        .build()
        // The root itself is the first entry.
        .skip(1)
        .take(max_walk)
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .filter_map(|e| {
            let parts: Vec<_> = e
                .path()
                .strip_prefix(root)
                .ok()?
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect();
            let path = parts.join("/");
            Some((rank(&query, &path)?, path))
        })
        .collect();
    // The best rank first, then the shorter path.
    found.sort_by(|(a, x), (b, y)| b.cmp(a).then(x.len().cmp(&y.len())).then(x.cmp(y)));
    found.truncate(limit.min(MAX_RESULTS));
    found.into_iter().map(|(_, path)| path).collect()
}

/// The files below the resolved `root` whose path matches `query`, as paths relative to it with
/// `/` separators, best first; ignored files and symlinks are skipped.
pub fn search(root: &Path, query: &str, limit: usize) -> Vec<String> {
    search_capped(root, query, limit, MAX_WALK)
}

/// Whether `event` may have changed the entries of a watched directory. Reading is no change (and
/// listing a directory reads it), and `.git` is never listed.
fn changes_entries(event: &notify::Event) -> bool {
    !event.kind.is_access()
        && (event.paths.is_empty()
            || event
                .paths
                .iter()
                .any(|p| !p.file_name().is_some_and(is_git)))
}

/// Calls `changed` after every change of the entries of the directory `dir` (bursts coalesced).
fn watch(dir: &Path, changed: impl Fn() + Send + 'static) -> Option<Handle> {
    watch_events(dir, Some(MAX_BURST), changes_entries, changed)
}

/// The running watches by `(root, dir)` as the caller wrote them, with the number of their users
/// (ADR 0023: two trees may show one directory).
#[derive(Default)]
pub struct Watches(Mutex<HashMap<(String, String), (usize, Handle)>>);

impl Watches {
    /// One more user of `key`; `handle` replaces the running watch, which may be of a directory
    /// that was removed and created again.
    fn add(&self, key: (String, String), handle: Handle) {
        if let Ok(mut map) = self.0.lock() {
            let users = map.get(&key).map_or(0, |(users, _)| *users);
            map.insert(key, (users + 1, handle));
        }
    }

    /// One user of `key` less; the last one stops the watch.
    fn release(&self, key: &(String, String)) {
        if let Ok(mut map) = self.0.lock()
            && let Some((users, _)) = map.get_mut(key)
        {
            *users -= 1;
            if *users == 0 {
                map.remove(key);
            }
        }
    }
}

/// Runs `f` off the main thread with the resolved `root`, once it is allowed.
async fn in_root<T: Send + 'static>(
    backend: &Shared,
    root: String,
    f: impl FnOnce(&Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    crate::on_backend(backend, move |b| {
        let snapshot = b.snapshot().map_err(|e| e.to_string())?;
        f(&allowed_root(&root, &snapshot)?)
    })
    .await
}

/// The root of the pane editor of `pane`: the git root of its `foreground_cwd`, else of its
/// `cwd`, else outside a repository its directory. Read only.
#[tauri::command]
pub async fn fs_pane_root(backend: State<'_, Shared>, pane: String) -> Result<String, String> {
    crate::on_backend(backend.inner(), move |b| {
        root_of(&pane, &b.snapshot().map_err(|e| e.to_string())?)
    })
    .await
}

/// A file below the root of a pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PaneFile {
    /// The root, as `fs_pane_root` answers it.
    pub root: String,
    /// The file relative to `root`, with `/`.
    pub path: String,
}

/// The file `path` (absolute) below the root of the terminal `pane`, with symlinks, `.` and `..`
/// resolved; `None` for a file outside the root and for anything that is not a file.
fn file_of(pane: &str, path: &str, snapshot: &Snapshot) -> Result<Option<PaneFile>, String> {
    let root = root_of(pane, snapshot)?;
    let Some(file) = canonical(path).filter(|f| f.is_file()) else {
        return Ok(None);
    };
    let Some(below) = canonical(&root).and_then(|r| file.strip_prefix(r).ok().map(Path::to_owned))
    else {
        return Ok(None);
    };
    let parts: Vec<_> = below.iter().map(|p| p.to_string_lossy()).collect();
    Ok(Some(PaneFile {
        root,
        path: parts.join("/"),
    }))
}

/// Where the file `path` of a terminal link is in the pane editor of `pane` (#1404): `null` when
/// it is outside the pane's root. Read only.
#[tauri::command]
pub async fn fs_pane_file(
    backend: State<'_, Shared>,
    pane: String,
    path: String,
) -> Result<Option<PaneFile>, String> {
    crate::on_backend(backend.inner(), move |b| {
        file_of(&pane, &path, &b.snapshot().map_err(|e| e.to_string())?)
    })
    .await
}

/// The entries of the directory `dir` below `root`. Read only.
#[tauri::command]
pub async fn fs_list(
    backend: State<'_, Shared>,
    root: String,
    dir: String,
    hidden: bool,
) -> Result<Vec<Entry>, String> {
    in_root(backend.inner(), root, move |root| list(root, &dir, hidden)).await
}

/// The files below `root` that match `query`, at most `limit`. Read only.
#[tauri::command]
pub async fn fs_search(
    backend: State<'_, Shared>,
    root: String,
    query: String,
    limit: usize,
) -> Result<Vec<String>, String> {
    in_root(backend.inner(), root, move |root| {
        Ok(search(root, &query, limit))
    })
    .await
}

/// Starts the watch of the directory `dir` below `root`: an `fs-changed` event `{ root, dir }`
/// follows each burst of changes of its entries. Every call needs its own `fs_unwatch`, after
/// this one answered.
#[tauri::command]
pub async fn fs_watch(
    app: AppHandle,
    backend: State<'_, Shared>,
    watches: State<'_, Watches>,
    root: String,
    dir: String,
) -> Result<(), String> {
    let key = (root.clone(), dir.clone());
    let payload = serde_json::json!({ "root": root, "dir": dir });
    let handle = in_root(backend.inner(), root, move |root| {
        watch(&inside(root, &dir)?, move || {
            let _ = app.emit("fs-changed", payload.clone());
        })
        .ok_or_else(|| "The directory cannot be watched".to_owned())
    })
    .await?;
    watches.add(key, handle);
    Ok(())
}

/// Ends one `fs_watch` of `(root, dir)`. It reads nothing, so it also works after the pane of the
/// root is gone.
#[tauri::command]
pub fn fs_unwatch(watches: State<'_, Watches>, root: String, dir: String) {
    watches.release(&(root, dir));
}

/// The subdirectories of a directory for the explorer tree; unreadable ones have none.
#[tauri::command]
pub async fn list_child_dirs(path: String, hidden: bool) -> Result<Vec<spaces::DirEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        spaces::child_dirs(&path, home_dir().as_deref(), hidden)
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
