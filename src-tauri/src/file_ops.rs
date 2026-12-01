//! The file operations of the file tree (#1426): create a file or folder, rename and move to the
//! trash. Each one is refused outside the root of the tree and outside the directories of the open
//! spaces (ADR 0024), also through a symlink, and none replaces an existing entry.

use crate::Shared;
use crate::files::{allowed_root, is_git};
use poimen_core::snapshot::Snapshot;
use serde::Deserialize;
use std::fs::Metadata;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use tauri::State;

const OUTSIDE: &str = "The path is outside the space's directory";
const EXISTS: &str = "A file or folder with that name already exists";
const GIT: &str = "The .git directory cannot be changed";

/// What `fs_create` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewKind {
    File,
    Dir,
}

/// Where operations are allowed: the resolved root of the tree and the resolved directories of the
/// open spaces.
pub struct Scope {
    root: PathBuf,
    spaces: Vec<PathBuf>,
}

impl Scope {
    /// The scope of the tree of `root`, which has to be the root of an open space or pane.
    pub fn of(root: &str, snapshot: &Snapshot) -> Result<Self, String> {
        Ok(Self {
            root: allowed_root(root, snapshot)?,
            spaces: snapshot
                .spaces
                .iter()
                .filter_map(|s| s.cwd.as_deref())
                .filter_map(|dir| Path::new(dir).canonicalize().ok())
                .collect(),
        })
    }

    /// Whether the resolved `path` lies below the root and in the directory of a space.
    fn holds(&self, path: &Path) -> bool {
        path.starts_with(&self.root) && self.spaces.iter().any(|dir| path.starts_with(dir))
    }

    /// The entry `path` (relative to the root, with `/`) names: its directory resolved, its name
    /// as it is, so a symlink in the last place stays the link.
    fn entry(&self, path: &str) -> Result<PathBuf, String> {
        let given = Path::new(path);
        if path.contains('\0')
            || !given
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(OUTSIDE.into());
        }
        if given.components().any(|c| is_git(c.as_os_str())) {
            return Err(GIT.into());
        }
        let (Some(parent), Some(name)) = (given.parent(), given.file_name()) else {
            return Err(OUTSIDE.into());
        };
        let parent = self
            .root
            .join(parent)
            .canonicalize()
            .map_err(|e| match e.kind() {
                ErrorKind::NotFound => "The directory does not exist".to_owned(),
                _ => e.to_string(),
            })?;
        if !self.holds(&parent) {
            return Err(OUTSIDE.into());
        }
        // A link inside the root may lead into `.git`.
        if parent
            .strip_prefix(&self.root)
            .is_ok_and(|below| below.components().any(|c| is_git(c.as_os_str())))
        {
            return Err(GIT.into());
        }
        Ok(parent.join(name))
    }

    /// The existing entry `path`; a symlink has to lead to a place inside the scope.
    fn existing(&self, path: &str) -> Result<(PathBuf, Metadata), String> {
        let entry = self.entry(path)?;
        let meta = entry.symlink_metadata().map_err(|e| match e.kind() {
            ErrorKind::NotFound => "The file or folder does not exist".to_owned(),
            _ => e.to_string(),
        })?;
        if meta.file_type().is_symlink() && !entry.canonicalize().is_ok_and(|to| self.holds(&to)) {
            return Err("The link leads outside the space's directory".into());
        }
        Ok((entry, meta))
    }
}

/// Refuses a name that is not the name of one new entry.
fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Enter a name".into());
    }
    if matches!(name, "." | "..") || name.contains(['/', '\\', '\0']) {
        return Err("The name must not be a path".into());
    }
    if is_git(name.as_ref()) {
        return Err(GIT.into());
    }
    Ok(())
}

fn clash(e: std::io::Error) -> String {
    match e.kind() {
        ErrorKind::AlreadyExists => EXISTS.to_owned(),
        _ => e.to_string(),
    }
}

/// Creates the empty file or the folder `path`.
pub fn create(scope: &Scope, path: &str, kind: NewKind) -> Result<(), String> {
    check_name(path.rsplit('/').next().unwrap_or_default())?;
    let entry = scope.entry(path)?;
    match kind {
        // `create_new` also refuses a symlink in that place, dangling or not.
        NewKind::File => std::fs::File::create_new(&entry).map(drop),
        NewKind::Dir => std::fs::create_dir(&entry),
    }
    .map_err(clash)
}

/// Whether both paths name one entry: a rename that only changes the case on a file system that
/// ignores it.
fn same_entry(from: &Path, to: &Path) -> bool {
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    lower(from) == lower(to)
        && matches!(
            (from.canonicalize(), to.canonicalize()),
            (Ok(a), Ok(b)) if a == b
        )
}

/// Renames the entry `path` to `name` in the same directory.
pub fn rename(scope: &Scope, path: &str, name: &str) -> Result<(), String> {
    check_name(name)?;
    let (from, _) = scope.existing(path)?;
    let to = from.with_file_name(name);
    if from == to {
        return Ok(());
    }
    // `rename` replaces a file silently, so the place is checked first.
    if to.symlink_metadata().is_ok() && !same_entry(&from, &to) {
        return Err(EXISTS.into());
    }
    std::fs::rename(from, to).map_err(clash)
}

/// Hands the entry `path` to `trash`; a symlink goes itself, not what it leads to.
pub fn remove(
    scope: &Scope,
    path: &str,
    trash: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let (entry, _) = scope.existing(path)?;
    trash(&entry)
}

fn to_trash(path: &Path) -> Result<(), String> {
    #[allow(unused_mut)]
    let mut context = trash::TrashContext::default();
    // The default of macOS drives Finder through a script host and asks for its permission.
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        context.set_delete_method(DeleteMethod::NsFileManager);
    }
    context
        .delete(path)
        .map_err(|e| format!("Cannot move to the trash: {e}"))
}

/// Runs `f` off the main thread with the scope of the tree of `root`.
async fn in_scope(
    backend: &Shared,
    root: String,
    f: impl FnOnce(&Scope) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    crate::on_backend(backend, move |b| {
        let snapshot = b.snapshot().map_err(|e| e.to_string())?;
        f(&Scope::of(&root, &snapshot)?)
    })
    .await
}

/// Creates the empty file or the folder `path` below `root`.
#[tauri::command]
pub async fn fs_create(
    backend: State<'_, Shared>,
    root: String,
    path: String,
    kind: NewKind,
) -> Result<(), String> {
    in_scope(backend.inner(), root, move |s| create(s, &path, kind)).await
}

/// Renames the entry `path` below `root` to `name`.
#[tauri::command]
pub async fn fs_rename(
    backend: State<'_, Shared>,
    root: String,
    path: String,
    name: String,
) -> Result<(), String> {
    in_scope(backend.inner(), root, move |s| rename(s, &path, &name)).await
}

/// Moves the entry `path` below `root` to the trash.
#[tauri::command]
pub async fn fs_trash(
    backend: State<'_, Shared>,
    root: String,
    path: String,
) -> Result<(), String> {
    in_scope(backend.inner(), root, move |s| remove(s, &path, to_trash)).await
}

#[cfg(test)]
#[path = "file_ops_tests.rs"]
mod tests;
