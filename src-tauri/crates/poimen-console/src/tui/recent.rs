//! The recently used entries of the palette, kept across restarts in
//! `<home>/.local/state/poimen/console.json` (`poimen-rc` for an rc build). A missing or broken
//! file counts as empty and a failing write is ignored: the list is a convenience.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// As many as the app keeps (`RECENT_COMMANDS_LIMIT`).
const LIMIT: usize = 5;

/// A used entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Used {
    /// `space:new`, `project:<name>`, `preset:<name>`, …
    pub key: String,
    /// For an entry of a project file: the directory of the space it was used in. Only there
    /// can it be seen that the file no longer lists it.
    pub dir: Option<String>,
}

fn path(home: &Path) -> PathBuf {
    let home = Some(home.as_os_str().to_owned());
    poimen_protocol::files::state_file_from(None, None, home, poimen_protocol::CHANNEL)
        .with_file_name("console.json")
}

/// The used entries, last used first.
pub fn load(home: &Path) -> Vec<Used> {
    let root: Value = std::fs::read_to_string(path(home))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let list = root["recentCommands"].as_array();
    list.into_iter()
        .flatten()
        .filter_map(|v| {
            Some(Used {
                key: v["key"].as_str()?.to_owned(),
                dir: v["dir"].as_str().map(str::to_owned),
            })
        })
        .take(LIMIT)
        .collect()
}

/// Puts `used` on top and writes the list. `here` is the directory of the focused space and the
/// keys its palette offers: an entry used there that is not offered anymore is dropped.
pub fn record(home: &Path, used: Used, here: Option<(&str, &[String])>) {
    let mut list = load(home);
    list.retain(|u| {
        let gone =
            here.is_some_and(|(dir, keys)| u.dir.as_deref() == Some(dir) && !keys.contains(&u.key));
        u.key != used.key && !gone
    });
    list.insert(0, used);
    list.truncate(LIMIT);
    let _ = write(&path(home), &list);
}

fn write(path: &Path, list: &[Used]) -> std::io::Result<()> {
    let entries: Vec<Value> = list
        .iter()
        .map(|u| match &u.dir {
            Some(dir) => json!({"key": u.key, "dir": dir}),
            None => json!({"key": u.key}),
        })
        .collect();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, json!({"recentCommands": entries}).to_string())?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use tempfile::TempDir;

    fn home() -> TempDir {
        tempfile::tempdir().unwrap()
    }

    fn used(key: &str) -> Used {
        Used {
            key: key.into(),
            dir: None,
        }
    }

    fn keys(home: &TempDir) -> Vec<String> {
        load(home.path()).into_iter().map(|u| u.key).collect()
    }

    #[test]
    fn the_last_used_is_on_top_once_and_the_list_is_capped() {
        let home = home();
        assert!(keys(&home).is_empty());
        for key in ["a", "b", "c", "d", "e", "f", "c"] {
            record(home.path(), used(key), None);
        }
        assert_eq!(keys(&home), ["c", "f", "e", "d", "b"]);
    }

    #[test]
    fn an_entry_that_its_project_no_longer_lists_is_dropped_on_the_next_write() {
        let home = home();
        let project = |key: &str, dir: &str| Used {
            key: key.into(),
            dir: Some(dir.into()),
        };
        record(home.path(), project("project:old", "/app"), None);
        record(home.path(), project("project:other", "/lib"), None);
        record(home.path(), used("space:close"), None);
        let offered = ["space:new".to_owned()];
        record(home.path(), used("space:new"), Some(("/app", &offered)));
        // Entries of another directory and actions that are only hidden right now stay.
        assert_eq!(keys(&home), ["space:new", "space:close", "project:other"]);
        assert_eq!(load(home.path())[2], project("project:other", "/lib"));
    }

    #[test]
    fn a_broken_file_is_empty_and_a_failing_write_is_ignored() {
        let home = home();
        let file = path(home.path());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{not json").unwrap();
        assert!(keys(&home).is_empty());
        record(home.path(), used("tab:new"), None);
        assert_eq!(keys(&home), ["tab:new"]);
        // A directory in the way of the file: neither readable nor writable.
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        record(home.path(), used("tab:new"), None);
        assert!(keys(&home).is_empty());
        assert_eq!(
            std::fs::read_dir(file.parent().unwrap()).unwrap().count(),
            1
        );
    }
}
