//! Reading and writing one agent script (#1315, ADR 0019). A file is named by its place (the
//! project or the user directory) and its file name, and never resolves beyond that directory.
//! Every write is validated with the runner's library first, and a project script the app saved is
//! trusted with the hash of the bytes written (`trustedScripts`), without the schedule consent
//! (#1357): a changed script asks for it again, and every write brings the registration of its
//! schedule with the local server in line.

use super::text;
use agent_scripts::dir::{self, Loaded};
use agent_scripts::format;
use poimen_core::script_trust::{
    ScriptTrust, forget_script, script_trust, trust_script, trusted_scripts,
};
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Which directory a script lives in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Project,
    User,
    /// The gh-aw workflows of the repository's `.github/workflows/` (ADR 0038): listed and run,
    /// never written by poimen.
    Workflows,
}

/// A write to `place`; the gh-aw workflows are refused.
fn writable(place: Place) -> Result<(), String> {
    match place {
        Place::Workflows => {
            Err("poimen does not write gh-aw workflows; edit them in the repository".into())
        }
        Place::Project | Place::User => Ok(()),
    }
}

/// The directories a write may touch.
pub struct Places {
    /// The repository root of the space; `None` without a space on this machine.
    pub root: Option<PathBuf>,
    pub user_dir: Option<PathBuf>,
}

impl Places {
    pub fn new(space_dir: Option<&Path>, user_dir: Option<PathBuf>) -> Self {
        Places {
            root: space_dir.map(dir::project_root),
            user_dir,
        }
    }
}

/// A script file inside one of the directories.
pub(super) struct Target {
    pub(super) path: PathBuf,
    /// Repository root and relative path, the key in `trustedScripts`; project scripts only.
    pub(super) trust: Option<(String, String)>,
}

/// The answer of `scripts_read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScriptFile {
    pub path: String,
    /// `None` when the file does not exist.
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldError {
    /// The library's key (`output.path`, `body`, `frontmatter`, …).
    pub key: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Saved {
    #[serde(rename = "saved")]
    Written,
    /// Nothing was written.
    Invalid { errors: Vec<FieldError> },
    /// The file is not what the editor last saw; nothing was written.
    Changed { disk: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Created {
    Created {
        file: String,
        path: String,
    },
    /// The name cannot be used; nothing was written.
    Refused {
        reason: String,
    },
}

/// `file` in the directory of `place`. Anything but a plain `*.md` name is refused, as is a
/// directory or file that links out of where it belongs.
pub(super) fn target(places: &Places, place: Place, file: &str) -> Result<Target, String> {
    let mut parts = Path::new(file).components();
    let plain = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(name)), None) if name.to_str() == Some(file)
    );
    if !plain || file.contains(['/', '\\']) || !file.ends_with(".md") {
        return Err(format!("{file:?} is not the file name of a script"));
    }
    let (directory, trust) = match place {
        Place::Project | Place::Workflows => {
            let root = places.root.as_ref().ok_or("no space directory")?;
            let sub = if place == Place::Project {
                dir::PROJECT_SCRIPTS
            } else {
                dir::GH_AW_WORKFLOWS
            };
            let directory = root.join(sub);
            if !super::resolved(&directory).starts_with(super::resolved(root)) {
                return Err(format!(
                    "{} leads out of the repository",
                    directory.display()
                ));
            }
            let relative = format!("{sub}/{file}");
            (directory, Some((text(root), relative)))
        }
        Place::User => {
            let directory = places.user_dir.clone();
            (
                directory.ok_or("the user script directory is not known")?,
                None,
            )
        }
    };
    let path = directory.join(file);
    if path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
        let inside = path
            .canonicalize()
            .is_ok_and(|real| real.parent() == Some(&super::resolved(&directory)));
        if !inside {
            return Err(format!(
                "{} links out of the script directory",
                path.display()
            ));
        }
    }
    Ok(Target { path, trust })
}

fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The library's verdict on `content` as the file `path`, among the other files of its directory.
fn load(path: &Path, content: &str) -> Result<Loaded, String> {
    dir::load_bytes(path, content.as_bytes().to_vec())
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub fn read_script(places: &Places, place: Place, file: &str) -> Result<ScriptFile, String> {
    let target = target(places, place, file)?;
    Ok(ScriptFile {
        text: read_optional(&target.path)?,
        path: text(&target.path),
    })
}

/// Writes `content` through a temporary file of its own, so a reader never sees half a script.
fn replace_file(path: &Path, content: &str) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    // Not `*.md`: the library does not list it.
    let tmp = path.with_extension(format!("md.{}-{n}.tmp", std::process::id()));
    let write = || {
        let mut file = std::fs::File::create_new(&tmp)?;
        file.write_all(content.as_bytes())?;
        if let Ok(old) = std::fs::metadata(path) {
            file.set_permissions(old.permissions())?;
        }
        drop(file);
        std::fs::rename(&tmp, path)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Writes `content` to a file that must not exist yet.
fn create_file(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::File::create_new(path)?.write_all(content.as_bytes())
}

/// Saves `content` when the file still holds `base` (`None`: it does not exist) and the library
/// accepts the content.
pub fn save_script(
    places: &Places,
    home: &Path,
    place: Place,
    file: &str,
    content: &str,
    base: Option<&str>,
) -> Result<Saved, String> {
    writable(place)?;
    let target = target(places, place, file)?;
    let disk = read_optional(&target.path)?;
    // A file that already holds `content` loses nothing.
    if disk.as_deref() != base && disk.as_deref() != Some(content) {
        return Ok(Saved::Changed { disk });
    }
    if let Err(invalid) = load(&target.path, content)? {
        let errors = invalid.errors.into_iter().map(|e| FieldError {
            key: e.key,
            reason: e.reason,
        });
        return Ok(Saved::Invalid {
            errors: errors.collect(),
        });
    }
    let failed = |e: std::io::Error| format!("{}: {e}", target.path.display());
    if let Some(parent) = target.path.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    replace_file(&target.path, content).map_err(failed)?;
    if let Some((root, relative)) = &target.trust {
        // The same content keeps what was trusted for it, the schedule consent too.
        let store = trusted_scripts(home);
        if script_trust(&store, root, relative, content.as_bytes()) != ScriptTrust::Trusted {
            trust_script(home, root, relative, content.as_bytes(), false)
                .map_err(|e| format!("saved, but the trust could not be stored: {e}"))?;
        }
    }
    Ok(Saved::Written)
}

/// The content of a new script named `name` (quoted: `true` or `1` are names too).
fn template(name: &str) -> String {
    format!(
        "---\nname: \"{name}\"\ndescription: What this script does\nharness: claude\ntools: [Read]\noutput: {{ target: show }}\n---\n\nDescribe what the agent should do.\n"
    )
}

/// The rule of ADR 0019 for `name`, checked here because the name goes into the template.
fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= format::MAX_NAME_LEN
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Forgets what was trusted for a file the app is about to create: it counts once saved.
fn forget(home: &Path, target: &Target) -> Result<(), String> {
    match &target.trust {
        Some((root, relative)) => forget_script(home, root, relative),
        None => Ok(()),
    }
}

/// Creates `<name>.md` (the `.md` of `name` is optional) from the template.
pub fn create_script(
    places: &Places,
    home: &Path,
    place: Place,
    name: &str,
) -> Result<Created, String> {
    writable(place)?;
    let name = name.trim();
    let stem = name.strip_suffix(".md").unwrap_or(name);
    let refused = |reason: String| Ok(Created::Refused { reason });
    if !is_name(stem) {
        return refused(
            "Use lowercase letters, digits and `-`, not starting with `-`, at most 64".into(),
        );
    }
    let file = format!("{stem}.md");
    let target = target(places, place, &file)?;
    let exists = || format!("A file named {file} exists already");
    if target.path.symlink_metadata().is_ok() {
        return refused(exists());
    }
    let content = template(stem);
    // Another file of the directory may carry the name.
    if let Err(invalid) = load(&target.path, &content)? {
        let reasons: Vec<String> = invalid.errors.iter().map(ToString::to_string).collect();
        return refused(reasons.join("; "));
    }
    forget(home, &target)?;
    match create_file(&target.path, &content) {
        Ok(()) => Ok(Created::Created {
            path: text(&target.path),
            file,
        }),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => refused(exists()),
        Err(e) => Err(format!("{}: {e}", target.path.display())),
    }
}

/// `content` with the top-level `name:` line of its frontmatter set to `name`; without such a line
/// the file name names the script.
fn renamed(content: &str, name: &str) -> String {
    let mut out = String::with_capacity(content.len() + name.len());
    let mut in_front = false;
    let mut dropping = false;
    for (index, line) in content.split_inclusive('\n').enumerate() {
        let delimiter = line.trim_start_matches('\u{feff}').trim_end() == "---";
        if index == 0 {
            in_front = delimiter;
        } else if delimiter {
            in_front = false;
        } else if in_front {
            // The continuation lines of a value that spans lines go with it.
            if dropping && line.starts_with([' ', '\t']) && !line.trim().is_empty() {
                continue;
            }
            dropping = ["name:", "\"name\":", "'name':"]
                .iter()
                .any(|key| line.starts_with(key));
            if dropping {
                let ending = &line[line.trim_end_matches(['\r', '\n']).len()..];
                out.push_str(&format!("name: \"{name}\"{ending}"));
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

/// The name the library reads in `content`; `None` when the file carries none it can read.
fn own_name(path: &Path, content: &str) -> Option<String> {
    match format::parse(path, content) {
        Ok(script) => Some(script.name),
        Err(invalid) => invalid.named.then_some(invalid.name),
    }
}

/// `<name>-copy`, `<name>-copy-2`, …, cut so that it stays a name.
fn copy_name(name: &str, n: u32) -> String {
    let suffix = match n {
        1 => "-copy".to_owned(),
        n => format!("-copy-{n}"),
    };
    let keep = format::MAX_NAME_LEN - suffix.len();
    let cut: String = name.chars().take(keep).collect();
    format!("{cut}{suffix}")
}

/// Copies a script as `<name>-copy.md` (`-copy-2`, …) in its directory. The copy is not trusted.
pub fn duplicate_script(
    places: &Places,
    home: &Path,
    place: Place,
    file: &str,
) -> Result<Created, String> {
    writable(place)?;
    let source = target(places, place, file)?;
    let content =
        read_optional(&source.path)?.ok_or_else(|| format!("{file} does not exist any more"))?;
    let name =
        load(&source.path, &content)?.map_or_else(|invalid| invalid.name, |script| script.name);
    let directory = source.path.parent().ok_or("a script has a directory")?;
    let taken: Vec<String> = dir::scan(directory)
        .map_err(|e| format!("{}: {e}", directory.display()))?
        .into_iter()
        .map(|s| s.map_or_else(|invalid| invalid.name, |script| script.name))
        .collect();
    // Bounded: names are taken by the scripts counted and by files without a readable name.
    for n in 1..=999 {
        let copy = copy_name(&name, n);
        if taken.contains(&copy) {
            continue;
        }
        let file = format!("{copy}.md");
        let target = target(places, place, &file)?;
        if target.path.symlink_metadata().is_ok() {
            continue;
        }
        let content = renamed(&content, &copy);
        if own_name(&target.path, &content).is_some_and(|own| own != copy) {
            return Ok(Created::Refused {
                reason: "The `name` of this script cannot be changed; edit it first".into(),
            });
        }
        forget(home, &target)?;
        match create_file(&target.path, &content) {
            Ok(()) => {
                return Ok(Created::Created {
                    path: text(&target.path),
                    file,
                });
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", target.path.display())),
        }
    }
    Err(format!("no free name for a copy of {file}"))
}

/// Removes the file and its `trustedScripts` entry.
pub fn delete_script(places: &Places, home: &Path, place: Place, file: &str) -> Result<(), String> {
    writable(place)?;
    let target = target(places, place, file)?;
    match std::fs::remove_file(&target.path) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", target.path.display())),
    }
    forget(home, &target)
}

/// Runs `work` off the main thread with the directories of the space directory `dir` and the home.
pub(super) async fn with_places<T: Send + 'static>(
    dir: Option<String>,
    work: impl FnOnce(&Places, &Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home =
            crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
        let places = Places::new(dir.as_deref().map(Path::new), dir::user_scripts_dir());
        work(&places, &home)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Brings the schedule registration of the project script `file` in line with its consent after a
/// write. Best effort: a server that cannot be reached is brought in line at the next start of the
/// app, and it never runs a file whose hash it was not given.
pub(crate) fn resync(places: &Places, home: &Path, place: Place, file: &str) {
    if let Ok(Target {
        trust: Some((root, relative)),
        ..
    }) = target(places, place, file)
    {
        let _ = super::schedule::sync_local(home, &root, &relative);
    }
}

/// The text of one script. Read only.
#[tauri::command]
pub async fn scripts_read(
    dir: Option<String>,
    place: Place,
    file: String,
) -> Result<ScriptFile, String> {
    with_places(dir, move |places, _| read_script(places, place, &file)).await
}

#[tauri::command]
pub async fn scripts_save(
    dir: Option<String>,
    place: Place,
    file: String,
    text: String,
    base: Option<String>,
) -> Result<Saved, String> {
    with_places(dir, move |places, home| {
        let saved = save_script(places, home, place, &file, &text, base.as_deref())?;
        if saved == Saved::Written {
            resync(places, home, place, &file);
        }
        Ok(saved)
    })
    .await
}

#[tauri::command]
pub async fn scripts_create(
    dir: Option<String>,
    place: Place,
    name: String,
) -> Result<Created, String> {
    with_places(dir, move |places, home| {
        let created = create_script(places, home, place, &name)?;
        if let Created::Created { file, .. } = &created {
            resync(places, home, place, file);
        }
        Ok(created)
    })
    .await
}

#[tauri::command]
pub async fn scripts_duplicate(
    dir: Option<String>,
    place: Place,
    file: String,
) -> Result<Created, String> {
    with_places(dir, move |places, home| {
        let created = duplicate_script(places, home, place, &file)?;
        if let Created::Created { file, .. } = &created {
            resync(places, home, place, file);
        }
        Ok(created)
    })
    .await
}

#[tauri::command]
pub async fn scripts_delete(dir: Option<String>, place: Place, file: String) -> Result<(), String> {
    with_places(dir, move |places, home| {
        delete_script(places, home, place, &file)?;
        resync(places, home, place, &file);
        Ok(())
    })
    .await
}

#[cfg(test)]
#[path = "scripts_edit_tests.rs"]
mod tests;
