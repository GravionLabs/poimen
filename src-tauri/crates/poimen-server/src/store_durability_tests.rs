//! The tests of the durability of `server.json`: the backup, the damaged files, the version (#967).

use std::fs;
use std::path::{Path, PathBuf};

use super::tests::{layout, temp};
use super::*;

/// A fresh directory, so files of an earlier run do not count; keep the guard, it removes it on drop.
fn fresh(name: &str) -> (tempfile::TempDir, PathBuf) {
    temp(name)
}

fn damaged_files(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("server.json.damaged-"))
        .collect();
    names.sort();
    names
}

fn ids(stored: &Stored) -> Vec<&str> {
    stored.layout.spaces.iter().map(|s| s.id.as_str()).collect()
}

#[test]
fn nothing_on_disk_gives_no_spaces() {
    let (_dir, path) = fresh("missing");
    let loaded = load(&path).unwrap();
    assert!(loaded.layout.spaces.is_empty());
    assert_eq!(loaded.next_id, 1);
    assert!(damaged_files(&path).is_empty());
}

#[test]
fn a_damaged_file_is_set_aside_and_the_backup_is_loaded() {
    let (_dir, path) = fresh("bad-bak");
    save(&path, &layout(&["s1"]), 5, Vec::new(), Vec::new(), &[]).unwrap();
    save(
        &path,
        &layout(&["s1", "s2"]),
        6,
        Vec::new(),
        Vec::new(),
        &[],
    )
    .unwrap();
    fs::write(&path, "{ nope").unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(ids(&loaded), ["s1"]);
    let aside = damaged_files(&path);
    assert_eq!(aside.len(), 1);
    assert_eq!(
        fs::read_to_string(path.with_file_name(&aside[0])).unwrap(),
        "{ nope"
    );
    assert!(!path.exists(), "the damaged file is moved, not rewritten");
    // The next save writes a new main file and keeps the damaged copy.
    save(
        &path,
        &loaded.layout,
        loaded.next_id,
        Vec::new(),
        Vec::new(),
        &[],
    )
    .unwrap();
    assert_eq!(damaged_files(&path), aside);
}

#[test]
fn a_damaged_file_without_a_backup_starts_empty_and_is_kept() {
    let (_dir, path) = fresh("bad-nobak");
    fs::write(&path, "{ nope").unwrap();
    let loaded = load(&path).unwrap();
    assert!(loaded.layout.spaces.is_empty());
    assert_eq!(loaded.next_id, 1);
    assert_eq!(damaged_files(&path).len(), 1);
    assert!(!path.exists());
}

#[test]
fn a_missing_file_loads_the_backup() {
    let (_dir, path) = fresh("missing-bak");
    save(&path, &layout(&["s1"]), 5, Vec::new(), Vec::new(), &[]).unwrap();
    save(
        &path,
        &layout(&["s1", "s2"]),
        6,
        Vec::new(),
        Vec::new(),
        &[],
    )
    .unwrap();
    fs::remove_file(&path).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(ids(&loaded), ["s1"]);
    assert!(damaged_files(&path).is_empty());
}

#[test]
fn a_damaged_backup_is_set_aside_too() {
    let (_dir, path) = fresh("bad-bak-only");
    fs::write(backup_path(&path), "[").unwrap();
    assert!(load(&path).unwrap().layout.spaces.is_empty());
    assert!(!backup_path(&path).exists());
    assert_eq!(
        damaged_files(&path).len(),
        0,
        "only server.json.* names count"
    );
    let dir = path.parent().unwrap();
    assert!(fs::read_dir(dir).unwrap().flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .starts_with("server.json.bak.damaged-")
    }));
}

#[test]
fn at_most_three_damaged_files_are_kept_and_the_oldest_goes() {
    let (_dir, path) = fresh("cap");
    let dir = path.parent().unwrap();
    for secs in [100, 200, 300] {
        fs::write(dir.join(format!("server.json.damaged-{secs}")), "x").unwrap();
    }
    fs::write(&path, "{ nope").unwrap();
    load(&path).unwrap();
    let names = damaged_files(&path);
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(!names.contains(&"server.json.damaged-100".to_string()));
    assert!(names.contains(&"server.json.damaged-200".to_string()));
}

#[test]
fn a_newer_version_is_refused_and_the_file_stays_untouched() {
    let (_dir, path) = fresh("newer");
    let text = r#"{"version":2,"spaces":[],"future":{"x":1}}"#;
    fs::write(&path, text).unwrap();
    let newer = load(&path).unwrap_err();
    assert!(
        matches!(newer, Refused::Newer { found: 2, .. }),
        "{newer:?}"
    );
    assert!(newer.to_string().contains("version 2"), "{newer}");
    assert!(newer.to_string().contains("server.json"), "{newer}");
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    assert!(damaged_files(&path).is_empty());
    assert!(!backup_path(&path).exists());
}

#[test]
fn a_file_without_a_version_is_read_and_written_with_one() {
    let (_dir, path) = fresh("noversion");
    fs::write(&path, r#"{"spaces":[{"id":"s1","name":"a","cwd":"/x"}]}"#).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(ids(&loaded), ["s1"]);
    save(
        &path,
        &loaded.layout,
        loaded.next_id,
        Vec::new(),
        Vec::new(),
        &[],
    )
    .unwrap();
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .contains("\"version\": 1")
    );
}

#[test]
fn a_save_keeps_the_previous_file_as_backup() {
    let (_dir, path) = fresh("bak");
    save(&path, &layout(&["s1"]), 2, Vec::new(), Vec::new(), &[]).unwrap();
    assert!(!backup_path(&path).exists());
    save(&path, &layout(&["s2"]), 3, Vec::new(), Vec::new(), &[]).unwrap();
    assert_eq!(ids(&load(&path).unwrap()), ["s2"]);
    let previous = fs::read_to_string(backup_path(&path)).unwrap();
    assert!(previous.contains("\"s1\""), "{previous}");
    assert!(!path.with_extension("json.tmp").exists());
}

/// A process that reads `server.json` while the server saves it (a scheduled run copies it at its
/// start) always finds a file: the save replaces it, never moves it away first.
#[test]
fn server_json_is_there_during_every_save() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (_dir, path) = fresh("reader");
    save(&path, &layout(&["s1"]), 2, Vec::new(), Vec::new(), &[]).unwrap();
    let done = AtomicBool::new(false);
    let misses = std::thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let mut misses = 0;
            while !done.load(Ordering::SeqCst) {
                // Only a missing file: Windows may refuse a read during the replace for a moment.
                if fs::read(&path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
                    misses += 1;
                }
            }
            misses
        });
        for n in 0..300 {
            save(&path, &layout(&["s1"]), n, Vec::new(), Vec::new(), &[]).unwrap();
        }
        done.store(true, Ordering::SeqCst);
        reader.join().unwrap()
    });
    assert_eq!(misses, 0);
}

#[cfg(unix)]
#[test]
fn a_damaged_file_that_cannot_be_moved_aside_refuses_the_start_and_keeps_the_backup() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, path) = fresh("stuck");
    save(&path, &layout(&["s1"]), 2, Vec::new(), Vec::new(), &[]).unwrap();
    save(
        &path,
        &layout(&["s1", "s2"]),
        3,
        Vec::new(),
        Vec::new(),
        &[],
    )
    .unwrap();
    fs::write(&path, "{ nope").unwrap();
    let dir = path.parent().unwrap();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o500)).unwrap();
    let result = load(&path);
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    if fs::write(dir.join("probe"), "").is_ok() && result.is_ok() {
        return; // privileged user: permissions do not apply
    }
    let refused = result.unwrap_err();
    assert!(
        refused.to_string().contains("could not be moved aside"),
        "{refused}"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "{ nope");
    assert!(
        fs::read_to_string(backup_path(&path))
            .unwrap()
            .contains("\"s1\"")
    );
}

fn grant(id: &str) -> StoredGrant {
    StoredGrant {
        id: id.into(),
        lead: "t1".into(),
        spaces: vec!["s1".into()],
        tools: vec![AgentWriteAction::StartAgent, AgentWriteAction::StopTerminal],
        max_agents: 3,
        worktrees: id.starts_with("grant1"),
        expires_at: 1_900_000_000_000,
        ended: id.starts_with("grant2").then_some(GrantEndReason::Revoked),
    }
}

#[test]
fn a_file_with_grants_round_trips_them() {
    let (_dir, path) = fresh("grants");
    let grants = [grant("grant1-ab"), grant("grant2-cd")];
    save(&path, &layout(&["s1"]), 2, Vec::new(), Vec::new(), &grants).unwrap();
    assert_eq!(load(&path).unwrap().grants, grants);
}

#[test]
fn a_file_without_grants_has_no_grant_key_and_loads_none() {
    let (_dir, path) = fresh("no-grants");
    save(&path, &layout(&["s1"]), 2, Vec::new(), Vec::new(), &[]).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("grants"));
    assert!(load(&path).unwrap().grants.is_empty());
}

#[test]
fn one_grant_that_does_not_parse_drops_all_grants_but_keeps_the_spaces() {
    let (_dir, path) = fresh("bad-grant");
    let good = serde_json::to_value(grant("grant1-ab")).unwrap();
    let mut newer = serde_json::to_value(grant("grant2-cd")).unwrap();
    newer["narrowed_by"] = serde_json::json!("a field this server does not know");
    let file = serde_json::json!({
        "version": VERSION,
        "spaces": [{"id": "s1", "name": "a", "cwd": "/x"}],
        "grants": [good, newer],
    });
    fs::write(&path, file.to_string()).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(ids(&loaded), ["s1"]);
    assert!(loaded.grants.is_empty(), "never a part of them");
    assert!(damaged_files(&path).is_empty());
}

#[test]
fn the_grants_of_a_backup_are_never_loaded() {
    let (_dir, path) = fresh("bak-grants");
    save(
        &path,
        &layout(&["s1"]),
        2,
        Vec::new(),
        Vec::new(),
        &[grant("g1-a")],
    )
    .unwrap();
    save(
        &path,
        &layout(&["s1"]),
        3,
        Vec::new(),
        Vec::new(),
        &[grant("g1-a")],
    )
    .unwrap();
    fs::write(&path, "{ nope").unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(ids(&loaded), ["s1"]);
    assert!(loaded.grants.is_empty());
    fs::remove_file(&path).ok();
    save(
        &path,
        &layout(&["s1"]),
        3,
        Vec::new(),
        Vec::new(),
        &[grant("g1-a")],
    )
    .unwrap();
    save(
        &path,
        &layout(&["s1"]),
        3,
        Vec::new(),
        Vec::new(),
        &[grant("g1-a")],
    )
    .unwrap();
    fs::remove_file(&path).unwrap();
    assert!(
        load(&path).unwrap().grants.is_empty(),
        "missing file, backup used"
    );
}

/// Two spaces with a tab and a terminal each: `s1`/`tab3`/`t5` and `s2`/`tab4`/`t6`.
fn two_spaces() -> Value {
    let space = |id: &str, name: &str, tab: &str| serde_json::json!({"id": id, "name": name, "cwd": format!("/{name}"), "tabs": [tab], "active_tab": tab});
    let tab = |id: &str, space: &str, terminal: &str| {
        serde_json::json!({
            "tab_id": id, "space_id": space, "name": "dev", "active_terminal": terminal,
            "root": {"kind": "terminal", "terminal_id": terminal},
        })
    };
    let terminal = |id: &str, space: &str| {
        serde_json::json!({
            "id": id, "space_id": space, "name": "sh", "cwd": "/w", "cols": 80, "rows": 24,
            "endpoint": format!("/e/{id}"), "agent": {"status": "working"},
        })
    };
    serde_json::json!({
        "version": 1,
        "spaces": [space("s1", "api", "tab3"), space("s2", "web", "tab4")],
        "tabs": [tab("tab3", "s1", "t5"), tab("tab4", "s2", "t6")],
        "terminals": [terminal("t5", "s1"), terminal("t6", "s2")],
    })
}

fn terminal_ids(stored: &Stored) -> Vec<&str> {
    stored.terminals.iter().map(|t| t.id.as_str()).collect()
}

fn tab_ids(stored: &Stored) -> Vec<&str> {
    let tabs = stored.layout.tabs.iter();
    tabs.map(|t| t.tab_id.as_str()).collect()
}

fn log_of(path: &Path) -> String {
    fs::read_to_string(crate::log::path(path)).unwrap()
}

#[test]
fn a_file_whose_entries_all_parse_is_not_damaged() {
    let (_dir, path) = fresh("entries-good");
    fs::write(&path, two_spaces().to_string()).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(ids(&loaded), ["s1", "s2"]);
    assert_eq!(terminal_ids(&loaded), ["t5", "t6"]);
    assert!(!loaded.damaged);
    assert!(damaged_files(&path).is_empty());
}

#[test]
fn one_bad_terminal_entry_costs_only_that_terminal() {
    let (_dir, path) = fresh("bad-terminal");
    let mut state = two_spaces();
    state["terminals"][1]["agent"]["status"] = "daydreaming".into();
    let text = state.to_string();
    fs::write(&path, &text).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(ids(&loaded), ["s1", "s2"]);
    assert_eq!(tab_ids(&loaded), ["tab3", "tab4"]);
    assert_eq!(terminal_ids(&loaded), ["t5"]);
    assert!(loaded.damaged);
    assert_eq!(loaded.next_id, 7, "the id of the dropped terminal is taken");
    let log = log_of(&path);
    assert!(log.contains("terminal t6 of"), "{log}");
    assert!(log.contains("daydreaming"), "{log}");
    // The file is set aside before a save replaces it, and stays in place until then.
    let aside = damaged_files(&path);
    assert_eq!(aside.len(), 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    let next = loaded.next_id;
    save(&path, &loaded.layout, next, Vec::new(), Vec::new(), &[]).unwrap();
    assert_eq!(damaged_files(&path), aside);
    let kept = fs::read_to_string(path.with_file_name(&aside[0])).unwrap();
    assert_eq!(kept, text);
}

#[test]
fn a_bad_space_entry_drops_its_tabs_and_keeps_its_terminal_in_a_bare_space() {
    let (_dir, path) = fresh("bad-space");
    let mut state = two_spaces();
    state["spaces"][1]["status_order"] = "first".into();
    fs::write(&path, state.to_string()).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(tab_ids(&loaded), ["tab3"]);
    assert_eq!(terminal_ids(&loaded), ["t5", "t6"]);
    assert_eq!(ids(&loaded), ["s1", "s2"]);
    let bare = &loaded.layout.spaces[1];
    assert_eq!((bare.name.as_str(), bare.cwd.as_str()), ("web", "/web"));
    assert!(bare.tabs.is_empty());
    assert_eq!(bare.active_tab, None);
    assert!(loaded.damaged);
    let log = log_of(&path);
    assert!(log.contains("space s2 of"), "{log}");
    assert!(log.contains("tab tab4 is dropped"), "{log}");
}

#[test]
fn a_bad_space_entry_without_a_terminal_is_gone() {
    let (_dir, path) = fresh("bad-empty-space");
    let mut state = two_spaces();
    state["spaces"][1]["name"] = 7.into();
    state["terminals"].as_array_mut().unwrap().pop();
    fs::write(&path, state.to_string()).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(ids(&loaded), ["s1"]);
    assert_eq!(tab_ids(&loaded), ["tab3"]);
}

#[test]
fn a_space_entry_without_a_readable_id_still_keeps_its_terminal() {
    let (_dir, path) = fresh("no-space-id");
    let mut state = two_spaces();
    state["spaces"][1] = "garbage".into();
    fs::write(&path, state.to_string()).unwrap();
    let loaded = load(&path).unwrap();
    let bare = &loaded.layout.spaces[1];
    assert_eq!(
        (bare.id.as_str(), bare.name.as_str(), bare.cwd.as_str()),
        ("s2", "recovered", "/w")
    );
    assert_eq!(terminal_ids(&loaded), ["t5", "t6"]);
}

#[test]
fn a_bad_tab_entry_leaves_its_space_and_terminal() {
    let (_dir, path) = fresh("bad-tab");
    let mut state = two_spaces();
    state["tabs"][1]["root"]["kind"] = "hologram".into();
    fs::write(&path, state.to_string()).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(tab_ids(&loaded), ["tab3"]);
    assert_eq!(terminal_ids(&loaded), ["t5", "t6"]);
    let space = &loaded.layout.spaces[1];
    assert_eq!((space.name.as_str(), space.tabs.len()), ("web", 0));
    assert_eq!(space.active_tab, None);
}

#[test]
fn bad_schedule_entries_cost_only_themselves() {
    let (_dir, path) = fresh("bad-schedule");
    let mut state = two_spaces();
    let schedule =
        |key: &str| serde_json::json!({"key": key, "dir": "/x", "mode": "m", "handled_ms": 1});
    state["schedules"] = serde_json::json!([schedule("good"), {"key": "bad"}]);
    state["script_schedules"] = serde_json::json!([
        {"root": "/r", "path": "a.ts", "sha256": "ab", "handled_ms": 1},
        {"root": "/r", "path": "b.ts"},
    ]);
    state["schedule_alerts"] = serde_json::json!({"seq": 9, "list": [{"key": "bad"}]});
    fs::write(&path, state.to_string()).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(ids(&loaded), ["s1", "s2"]);
    let keys: Vec<&str> = (loaded.schedules.list.iter())
        .map(|s| s.key.as_str())
        .collect();
    assert_eq!(keys, ["good"]);
    let scripts: Vec<&str> = (loaded.schedules.scripts.iter())
        .map(|s| s.path.as_str())
        .collect();
    assert_eq!(scripts, ["a.ts"]);
    // The counter of the alerts goes on, so an app does not take a new alert for a seen one.
    assert_eq!(
        serde_json::to_value(&loaded.schedules.alerts).unwrap(),
        serde_json::json!({"seq": 9, "list": []})
    );
    assert!(loaded.damaged);
}

#[test]
fn a_file_and_a_backup_with_a_bad_entry_each_keep_the_rest() {
    let (_dir, path) = fresh("both-bad");
    let mut state = two_spaces();
    state["terminals"][1]["agent"]["status"] = "daydreaming".into();
    let mut older = state.clone();
    older["spaces"][0]["name"] = "older".into();
    fs::write(&path, state.to_string()).unwrap();
    fs::write(backup_path(&path), older.to_string()).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(ids(&loaded), ["s1", "s2"]);
    assert_eq!(
        loaded.layout.spaces[0].name, "api",
        "the file, not the backup"
    );
    assert_eq!(terminal_ids(&loaded), ["t5"]);
    // Without a readable file the backup is used the same way, and set aside too.
    fs::remove_file(&path).unwrap();
    fs::write(&path, "{ nope").unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(loaded.layout.spaces[0].name, "older");
    assert_eq!(terminal_ids(&loaded), ["t5"]);
    assert!(loaded.damaged);
    let dir = path.parent().unwrap();
    assert!(fs::read_dir(dir).unwrap().flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .starts_with("server.json.bak.damaged-")
    }));
}

#[test]
fn a_file_with_invalid_content_counts_as_damaged_and_a_missing_one_does_not() {
    let (_dir, path) = fresh("damaged-flag");
    assert!(!load(&path).unwrap().damaged);
    fs::write(&path, "{ nope").unwrap();
    assert!(load(&path).unwrap().damaged);
}
