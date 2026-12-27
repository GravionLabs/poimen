use super::*;
use poimen_protocol::Channel;
use poimen_protocol::files::{state_file_from, windows_state_file_from};

use poimen_protocol::{Node, SplitDirection};

fn space(id: &str) -> Space {
    Space {
        id: id.into(),
        name: "n".into(),
        cwd: "/x".into(),
        ..Default::default()
    }
}

pub(super) fn layout(spaces: &[&str]) -> Layout {
    Layout::new(spaces.iter().map(|id| space(id)).collect(), Vec::new())
}

/// The state file path in a fresh directory; keep the guard, it removes the directory on drop.
pub(super) fn temp(name: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix(&format!("poimen-store-{name}-"))
        .tempdir()
        .unwrap();
    let path = dir.path().join("server.json");
    (dir, path)
}

#[cfg(unix)]
#[test]
fn the_state_file_is_0600_and_a_new_directory_0700() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, _) = temp("modes");
    let path = dir.path().join("fresh").join("server.json");
    save(&path, &layout(&["s1"]), 2, Vec::new(), Vec::new(), &[]).unwrap();
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(path.parent().unwrap()), 0o700);
}

#[test]
fn save_then_load_round_trips_spaces_tabs_trees_and_the_counter() {
    let (_dir, path) = temp("rt");
    let mut saved = layout(&["s1", "s4"]);
    saved.spaces[0].tabs = vec!["tab5".into()];
    saved.spaces[0].active_tab = Some("tab5".into());
    saved.tabs.push(Tab {
        tab_id: "tab5".into(),
        space_id: "s1".into(),
        name: "dev".into(),
        root: Node::Split {
            split_id: "split7".into(),
            direction: SplitDirection::Down,
            ratio: 0.3,
            children: Box::new([Node::terminal("t2"), Node::terminal("t6")]),
        },
        active_terminal: "t6".into(),
        parent: None,
        place: None,
    });
    save(&path, &saved, 40, Vec::new(), Vec::new(), &[]).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(loaded.layout, saved);
    assert_eq!(loaded.next_id, 40);
}

fn stored(id: &str) -> StoredTerminal {
    StoredTerminal {
        id: id.into(),
        space_id: "s1".into(),
        name: "agent".into(),
        cwd: "/w".into(),
        program: Some("zsh".into()),
        args: vec!["-l".into()],
        cols: 120,
        rows: 40,
        endpoint: PathBuf::from(format!("/run/u/poimen/hosts/{id}")),
        seq: 812,
        agent: Some(AgentInfo {
            reported_at: Some(1_700_000_005_000),
            status_since: Some(1_700_000_000_000),
            silent_since: Some(1_700_000_600_000),
            status: poimen_protocol::AgentStatus::Blocked,
            agent: Some("claude".into()),
            session_id: Some("abc".into()),
            model: Some("claude-opus-5-5".into()),
            message: Some("Allow Bash?".into()),
            message_at: Some(1_700_000_000_000),
            progress: Some(40),
            kind: Some("permission".into()),
            tone: Some("warning".into()),
            title: Some("build".into()),
            ..Default::default()
        }),
        osc: false,
        hook_agent: None,
        records: vec![poimen_protocol::ChildRecord {
            id: "run/a".into(),
            status: poimen_protocol::AgentStatus::Working,
            app: Some("codex".into()),
            message: None,
            message_at: None,
            progress: Some(5),
            kind: None,
            tone: Some("warning".into()),
            title: None,
        }],
        agent_seq: Some(17),
        sandboxed: true,
        access: Some(Default::default()),
        boxed_by: Some("t1".into()),
        sandbox: Some("worktree".into()),
        from_command: true,
        hibernated: Some(poimen_protocol::Hibernated {
            agent: "claude".into(),
            session_id: "abc".into(),
            since: 1_700_000_100_000,
        }),
        started_by: Some("t0".into()),
        run: Some("M001".into()),
        task: Some("744".into()),
        report: None,
        verify: Some(poimen_protocol::verify::Verify {
            status: poimen_protocol::verify::VerifyStatus::Running,
            command: "make check".into(),
            exit_code: None,
            tail: Vec::new(),
            terminal: Some("t4".into()),
            started_at: 1_700_000_000_000,
            ended_at: None,
            timeout_ms: 600_000,
            dispatch: Some("d1".into()),
            send_back: false,
            return_sent_at: Some(1_700_000_000_002),
            returns: 0,
            on_demand: false,
        }),
        dispatch: Some("d1".into()),
        account: Some("work".into()),
        last_agent: Some(LastAgent {
            agent: "claude".into(),
            session_id: "abc".into(),
            cwd: "/w".into(),
        }),
        held: Some(crate::held::HeldCommand {
            command: "claude".into(),
            marker: PathBuf::from("/tmp/poimen-setup-1"),
            since_ms: 1_700_000_000_000,
        }),
        tokens: vec![StoredToken {
            name: "deliver_step".into(),
            value: "review".into(),
            source: "deliver".into(),
            expires_at_ms: Some(1_700_000_060_000),
        }],
    }
}

#[test]
fn the_terminal_list_round_trips_with_endpoint_seq_status_and_tokens() {
    let (_dir, path) = temp("terms");
    save(
        &path,
        &layout(&["s1"]),
        20,
        vec![stored("t9")],
        Vec::new(),
        &[],
    )
    .unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(loaded.terminals, vec![stored("t9")]);
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("\"endpoint\": \"/run/u/poimen/hosts/t9\""),
        "{text}"
    );
    assert!(text.contains("\"agent_seq\": 17"), "{text}");
    assert!(text.contains("\"reported_at\": 1700000005000"), "{text}");
    assert!(text.contains("\"status_since\": 1700000000000"), "{text}");
}

#[test]
fn a_terminal_without_a_held_command_has_no_key_and_loads_as_before() {
    let (_dir, path) = temp("no-held");
    let mut terminal = stored("t9");
    terminal.held = None;
    let spaces = layout(&["s1"]);
    save(&path, &spaces, 20, vec![terminal], Vec::new(), &[]).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("\"held\""), "{text}");
    assert_eq!(load(&path).unwrap().terminals[0].held, None);
}

#[test]
fn the_pull_request_watches_round_trip_and_a_bad_one_costs_only_itself() {
    let (_dir, path) = temp("prw");
    let watch: StoredPrWatch = serde_json::from_value(serde_json::json!({
        "space_id": "s1", "host": "github.com", "repo": "o/r", "number": 7,
        "since_ms": 5, "head": "a1", "ended": "merged",
    }))
    .unwrap();
    let schedules = Persisted {
        pr_watches: vec![watch.clone()],
        ..Persisted::default()
    };
    save(&path, &layout(&["s1"]), 2, Vec::new(), schedules, &[]).unwrap();
    assert_eq!(
        load(&path).unwrap().schedules.pr_watches,
        vec![watch.clone()]
    );

    let mut file: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let list = file["pr_watches"].as_array_mut().unwrap();
    list.insert(
        0,
        serde_json::json!({"space_id": "s1", "ended": "a_newer_reason"}),
    );
    fs::write(&path, file.to_string()).unwrap();
    assert_eq!(load(&path).unwrap().schedules.pr_watches, vec![watch]);

    save(&path, &layout(&["s1"]), 2, Vec::new(), Vec::new(), &[]).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("pr_watches"));
}

#[test]
fn the_notes_of_the_watches_round_trip_and_a_bad_one_costs_only_itself() {
    let (_dir, path) = temp("prn");
    let mut notes = Notes::default();
    notes.add(
        serde_json::from_value(serde_json::json!({
            "seq": 0, "at_ms": 5, "space_id": "s1", "space_name": "s", "host": "github.com",
            "repo": "o/r", "number": 7, "event": "checks", "terminal_id": "t1",
        }))
        .unwrap(),
    );
    let schedules = Persisted {
        pr_watch_notes: notes.clone(),
        ..Persisted::default()
    };
    save(&path, &layout(&["s1"]), 2, Vec::new(), schedules, &[]).unwrap();
    assert_eq!(load(&path).unwrap().schedules.pr_watch_notes, notes);

    let mut file: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let list = file["pr_watch_notes"]["list"].as_array_mut().unwrap();
    list.insert(0, serde_json::json!({"seq": 9, "event": "a_newer_one"}));
    fs::write(&path, file.to_string()).unwrap();
    assert_eq!(load(&path).unwrap().schedules.pr_watch_notes, notes);

    save(&path, &layout(&["s1"]), 2, Vec::new(), Vec::new(), &[]).unwrap();
    assert!(
        !fs::read_to_string(&path)
            .unwrap()
            .contains("pr_watch_notes")
    );
}

#[test]
fn a_file_without_terminals_has_no_terminal_key_and_loads_an_empty_list() {
    let (_dir, path) = temp("noterms");
    save(&path, &layout(&["s1"]), 2, Vec::new(), Vec::new(), &[]).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("terminals"));
    assert!(load(&path).unwrap().terminals.is_empty());
}

#[test]
fn stored_terminal_ids_are_never_given_again() {
    let (_dir, path) = temp("termids");
    fs::write(
        &path,
        r#"{"spaces":[{"id":"s1","name":"a","cwd":"/x"}],"terminals":[{"id":"t41","space_id":"s1","name":"sh","cwd":"/x","cols":80,"rows":24,"endpoint":"/e/t41"}]}"#,
    )
    .unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(loaded.next_id, 42);
    // Fields a server before #604 never wrote take their defaults.
    assert_eq!(loaded.terminals[0].seq, 0);
    assert_eq!(loaded.terminals[0].agent, None);
    assert!(loaded.terminals[0].tokens.is_empty());
}

#[test]
fn a_protocol_3_file_loads_its_spaces_without_tabs() {
    let (_dir, path) = temp("v3");
    fs::write(
        &path,
        r#"{"spaces":[{"id":"s1","name":"api","cwd":"/x"},{"id":"s3","name":"b","cwd":"/y"}]}"#,
    )
    .unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(loaded.layout.spaces.len(), 2);
    assert!(loaded.layout.spaces.iter().all(|s| s.tabs.is_empty()));
    assert!(loaded.layout.tabs.is_empty());
    assert_eq!(loaded.next_id, 4);
}

#[test]
fn ids_continue_after_the_highest_persisted() {
    assert_eq!(next_id([]), 1);
    assert_eq!(next_id(["s2", "s9", "weird", "tab12x"]), 10);
    assert_eq!(next_id(["s2", "tab11", "split14"]), 15);
}

#[test]
fn the_persisted_counter_wins_over_the_ids_left_in_the_file() {
    // A split that was dropped took its id with it; the counter still remembers it.
    let (_dir, path) = temp("counter");
    save(&path, &layout(&["s1"]), 30, Vec::new(), Vec::new(), &[]).unwrap();
    assert_eq!(load(&path).unwrap().next_id, 30);
    save(&path, &layout(&["s50"]), 30, Vec::new(), Vec::new(), &[]).unwrap();
    assert_eq!(load(&path).unwrap().next_id, 51);
}

#[test]
fn state_file_precedence() {
    let stable = Channel::Stable;
    assert_eq!(
        state_file_from(
            Some("/d".into()),
            Some("/x".into()),
            Some("/h".into()),
            stable
        ),
        PathBuf::from("/d/server.json")
    );
    assert_eq!(
        state_file_from(None, Some("/x".into()), Some("/h".into()), stable),
        PathBuf::from("/x/poimen/server.json")
    );
    assert_eq!(
        state_file_from(None, Some("".into()), Some("/h".into()), stable),
        PathBuf::from("/h/.local/state/poimen/server.json")
    );
}

#[test]
fn the_rc_channel_keeps_its_own_state_file() {
    let rc = Channel::Rc;
    assert_eq!(
        state_file_from(None, Some("/x".into()), Some("/h".into()), rc),
        PathBuf::from("/x/poimen-rc/server.json")
    );
    assert_eq!(
        state_file_from(None, None, Some("/h".into()), rc),
        PathBuf::from("/h/.local/state/poimen-rc/server.json")
    );
    // An explicit state dir is taken as it is.
    assert_eq!(
        state_file_from(Some("/d".into()), None, None, rc),
        PathBuf::from("/d/server.json")
    );
}

#[test]
fn windows_state_file_precedence() {
    let local = PathBuf::from(r"C:\Users\u\AppData\Local");
    let home = PathBuf::from(r"C:\Users\u");
    let stable = Channel::Stable;
    assert_eq!(
        windows_state_file_from(
            Some(r"D:\s".into()),
            Some(local.clone().into()),
            Some(home.clone()),
            stable
        ),
        PathBuf::from(r"D:\s").join("server.json")
    );
    assert_eq!(
        windows_state_file_from(
            Some("".into()),
            Some(local.clone().into()),
            Some(home.clone()),
            stable
        ),
        local.join("poimen-server").join("server.json")
    );
    assert_eq!(
        windows_state_file_from(None, None, Some(home.clone()), stable),
        home.join("AppData")
            .join("Local")
            .join("poimen-server")
            .join("server.json")
    );
    assert_eq!(
        windows_state_file_from(None, Some(local.clone().into()), None, Channel::Rc),
        local.join("poimen-server-rc").join("server.json")
    );
    assert_eq!(
        windows_state_file_from(None, None, Some(home.clone()), Channel::Rc),
        home.join("AppData")
            .join("Local")
            .join("poimen-server-rc")
            .join("server.json")
    );
}

/// The names and contents of the files beside `server.json`; a directory has no content.
fn files(path: &Path) -> std::collections::BTreeMap<String, Option<Vec<u8>>> {
    fs::read_dir(path.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name, fs::read(e.path()).ok())
        })
        .collect()
}

fn from_disk(path: &Path) -> io::Result<String> {
    fs::read_to_string(path)
}

/// Loads with real reads and without waiting; the load must be refused as unreadable.
fn refused_as_unreadable(path: &Path, unreadable: &Path) {
    let before = files(path);
    let mut waits = Vec::new();
    let refused = load_with(path, from_disk, |d| waits.push(d)).unwrap_err();
    let Refused::Unreadable { file, cause } = &refused else {
        panic!("{refused:?}");
    };
    assert_eq!(file, unreadable);
    let message = refused.to_string();
    assert!(
        message.contains(&unreadable.display().to_string()),
        "{message}"
    );
    assert!(message.contains(cause.as_str()), "{message}");
    assert!(!message.contains("damaged"), "{message}");
    assert_eq!(waits, vec![read::TRY_AGAIN_AFTER; 4]);
    assert_eq!(files(path), before);
}

#[test]
fn a_state_file_that_cannot_be_read_stays_and_the_load_fails() {
    let (_dir, path) = temp("unreadable");
    // A directory in place of the file: a read error on every platform, also for root.
    fs::create_dir(&path).unwrap();
    fs::write(backup_path(&path), r#"{"spaces":[]}"#).unwrap();
    refused_as_unreadable(&path, &path);
    assert!(path.is_dir());
}

#[test]
fn a_needed_backup_that_cannot_be_read_stays_and_the_load_fails() {
    for main in [None, Some("{ nope")] {
        let (_dir, path) = temp("unreadable-backup");
        if let Some(text) = main {
            fs::write(&path, text).unwrap();
        }
        fs::create_dir(backup_path(&path)).unwrap();
        refused_as_unreadable(&path, &backup_path(&path));
    }
}

#[test]
fn a_backup_that_is_not_needed_does_not_stop_the_start() {
    let (_dir, path) = temp("unneeded-backup");
    fs::write(&path, r#"{"spaces":[],"next_id":7}"#).unwrap();
    fs::create_dir(backup_path(&path)).unwrap();
    assert_eq!(load(&path).unwrap().next_id, 7);
}

#[test]
fn a_read_that_works_at_the_last_try_loads_as_if_nothing_had_happened() {
    for failing in ["server.json", "server.json.bak"] {
        let (_dir, path) = temp("flaky");
        let held = path.with_file_name(failing);
        save(&held, &layout(&["s1"]), 9, Vec::new(), Vec::new(), &[]).unwrap();
        let before = files(&path);
        let mut left = read::TRIES - 1;
        let loaded = load_with(
            &path,
            |file| {
                if file == held && left > 0 {
                    left -= 1;
                    return Err(io::Error::from(io::ErrorKind::PermissionDenied));
                }
                from_disk(file)
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(left, 0);
        assert_eq!(loaded.layout, layout(&["s1"]), "{failing}");
        assert_eq!(loaded.next_id, 9);
        assert!(!loaded.damaged);
        // The fallback to the backup writes its usual line to the log.
        let mut after = files(&path);
        after.remove("server.log");
        assert_eq!(after, before);
    }
}

#[test]
fn a_file_that_is_not_utf8_is_damaged_and_not_tried_again() {
    let (_dir, path) = temp("utf8");
    fs::write(&path, [0xff, 0xfe]).unwrap();
    let loaded = load_with(&path, from_disk, |_| panic!("tried again")).unwrap();
    assert!(loaded.damaged);
    assert!(!path.exists());
}
