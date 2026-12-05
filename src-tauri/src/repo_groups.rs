//! Repository groups (#1436, ADR 0029): `repoGroups[]` of the user config. A group is a name and
//! the repositories `owner/repo` that belong together; it never stores a path (an entry resolves to
//! the clone under `reposDir`). An entry that is not a clone on this machine, or not an
//! `owner/repo` at all, is kept and shown, never dropped from the file.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::home_dir;

/// One entry of `repoGroups[]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoGroup {
    pub name: String,
    /// `owner/repo` entries in the order of the file; an unknown shape is kept as written.
    pub repos: Vec<String>,
}

/// Whether `entry` reads as `owner/repo`.
pub fn is_slug(entry: &str) -> bool {
    let valid = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    entry
        .split_once('/')
        .is_some_and(|(o, r)| valid(o) && valid(r))
}

/// The groups of `repoGroups[]`; an entry that is not an object, has no name or repeats a name is a
/// warning and is left out, the rest loads. An entry of `repos` that is not `owner/repo` warns but
/// stays in the group, so a write never loses it.
pub fn parse(value: &Value, warnings: &mut Vec<String>) -> Vec<RepoGroup> {
    let Some(entries) = value.as_array() else {
        warnings.push("repoGroups must be a list; no repository groups".into());
        return Vec::new();
    };
    let mut out: Vec<RepoGroup> = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        match parse_entry(i, entry, warnings) {
            Ok(g) if out.iter().any(|o| o.name == g.name) => warnings.push(format!(
                "repoGroups[{i}]: the name {:?} is already used; ignored",
                g.name
            )),
            Ok(g) => out.push(g),
            Err(e) => warnings.push(format!("repoGroups[{i}]: {e}; ignored")),
        }
    }
    out
}

fn parse_entry(i: usize, entry: &Value, warnings: &mut Vec<String>) -> Result<RepoGroup, String> {
    let obj = entry.as_object().ok_or("must be an object")?;
    let name = match obj.get("name") {
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_owned(),
        _ => return Err("name must be a non-empty string".into()),
    };
    let repos = match obj.get("repos") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(list)) => {
            let mut repos: Vec<String> = Vec::new();
            for (j, r) in list.iter().enumerate() {
                match r {
                    Value::String(s) if !s.trim().is_empty() => {
                        let s = s.trim().to_owned();
                        if !is_slug(&s) {
                            warnings.push(format!(
                                "repoGroups[{i}].repos[{j}]: {s:?} is not owner/repo; kept, not resolved"
                            ));
                        }
                        if !repos.contains(&s) {
                            repos.push(s);
                        }
                    }
                    _ => return Err(format!("repos[{j}] must be a non-empty string")),
                }
            }
            repos
        }
        Some(_) => return Err("repos must be a list of owner/repo".into()),
    };
    Ok(RepoGroup { name, repos })
}

/// Returns `text` with `repoGroups` replaced by `groups` after validating it: the structure like
/// the loader (a name, no repeated name, string entries), but an entry that is not `owner/repo` is
/// accepted, because the file may hold one and the editor writes the whole list back. Other keys
/// and comments stay.
pub fn set_text(text: &str, groups: &Value) -> Result<String, String> {
    let mut warnings = Vec::new();
    let parsed = parse(groups, &mut warnings);
    warnings.retain(|w| !w.contains("is not owner/repo"));
    if warnings.is_empty() && parsed.len() != groups.as_array().map_or(0, Vec::len) {
        warnings.push("a group was not accepted".into());
    }
    if !warnings.is_empty() {
        return Err(format!("repoGroups: {}", warnings.join("; ")));
    }
    poimen_core::settings::set_key_text(text, "repoGroups", &groups.to_string())
}

/// Writes only `repoGroups` after validating it; the settings watcher emits the change.
#[tauri::command]
pub fn set_repo_groups(groups: Value) -> Result<(), String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| set_text(text, &groups))
}

/// A git repository one level below a folder, for "Create repository group".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Candidate {
    pub name: String,
    pub path: String,
    /// The GitHub `owner/repo` behind `origin`; `None` for a repository without one (it cannot be
    /// part of a group, which names repositories by `owner/repo`).
    pub repo: Option<String>,
}

/// The git repositories directly inside `dir` (one level, a `.git` entry), sorted by name.
pub fn scan(dir: &Path, remote_of: impl Fn(&Path) -> Option<String>) -> Vec<Candidate> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Candidate> = read
        .flatten()
        .filter(|e| e.path().is_dir() && e.path().join(".git").exists())
        .map(|e| Candidate {
            name: e.file_name().to_string_lossy().into_owned(),
            path: e.path().to_string_lossy().into_owned(),
            repo: remote_of(&e.path()),
        })
        .collect();
    out.sort_by_key(|c| c.name.to_lowercase());
    out
}

/// The repositories one level below `path` (the folder of an explorer row).
#[tauri::command]
pub async fn scan_repo_folder(path: String) -> Result<Vec<Candidate>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = crate::spaces::expand_home(path.trim(), home_dir().as_deref());
        scan(&dir, |p| {
            poimen_core::github::repo_of(p).map(|r| format!("{}/{}", r.owner, r.name))
        })
    })
    .await
    .map_err(|e| e.to_string())
}

/// Where an entry of a group stands on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntryState {
    /// The clone under `reposDir` exists.
    Cloned,
    /// No clone yet; `repo.ensure` clones it when a task starts.
    NotCloned,
    /// Not `owner/repo`.
    Invalid,
    /// The path of the entry holds something that is not a clone of it.
    Occupied,
}

/// The state of each entry (read-only: nothing is cloned or fetched).
#[tauri::command]
pub async fn repo_group_states(repos: Vec<String>) -> HashMap<String, EntryState> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = home_dir();
        let template = poimen_core::repos::user_repos_dir(home.as_deref());
        let roots = poimen_core::source_roots::user_roots(home.as_deref());
        repos
            .into_iter()
            .map(|r| {
                let state = match r.split_once('/').filter(|_| is_slug(&r)) {
                    None => EntryState::Invalid,
                    Some((owner, name)) => {
                        match poimen_core::repos::locate(
                            home.as_deref(),
                            &template,
                            &roots,
                            owner,
                            name,
                        ) {
                            Ok(Some(_)) => EntryState::Cloned,
                            Ok(None) => EntryState::NotCloned,
                            Err(poimen_core::repos::EnsureError::Occupied(_)) => {
                                EntryState::Occupied
                            }
                            Err(_) => EntryState::Invalid,
                        }
                    }
                };
                (r, state)
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
#[path = "repo_groups_tests.rs"]
mod tests;
