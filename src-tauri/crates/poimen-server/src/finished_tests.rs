use super::*;

fn record() -> Record {
    Record {
        id: "w1".into(),
        path: "/r/.worktrees/x".into(),
        branch: Some("x".into()),
        start: "abc".into(),
        pushed: Some("def".into()),
        spaces: vec!["s2".into()],
        workers: vec![Worker {
            terminal: "t1".into(),
            reported: false,
            done_since: None,
        }],
        user_opened: false,
        torn_down: true,
        teardown_failed: None,
    }
}

#[test]
fn the_records_survive_a_restart_and_a_broken_file_forgets_them() {
    let dir = tempfile::tempdir().unwrap();
    let state_file = dir.path().join("server.json");
    let finished = Finished::load(&state_file);
    lock(&finished.state).records.push(record());
    finished.save(&lock(&finished.state)).unwrap();
    let again = Finished::load(&state_file);
    assert_eq!(lock(&again.state).records, vec![record()]);
    std::fs::write(dir.path().join(FILE), "{ half").unwrap();
    assert!(lock(&Finished::load(&state_file).state).records.is_empty());
}

#[test]
fn done_stays_when_the_agent_ends_and_is_dropped_by_new_work() {
    let mut state = State {
        records: vec![record()],
        ..State::default()
    };
    assert!(note_status(&mut state, "t1", AgentStatus::Done, 5));
    assert!(!note_status(&mut state, "t1", AgentStatus::Done, 9));
    assert!(!note_status(&mut state, "t1", AgentStatus::Gone, 9));
    assert_eq!(state.records[0].workers[0].done_since, Some(5));
    assert!(note_status(&mut state, "t1", AgentStatus::Working, 10));
    assert_eq!(state.records[0].workers[0].done_since, None);
    assert!(!state.records[0].torn_down, "new work is torn down again");
    assert!(!note_status(&mut state, "t9", AgentStatus::Done, 11));
}

#[test]
fn what_a_terminal_sends_by_itself_is_not_typing() {
    for sent in ["\u{1b}[I", "\u{1b}[O", "\u{1b}[<0;1;1M", "\u{1b}[?62c"] {
        assert!(!is_typed(sent), "{sent:?}");
    }
    for typed in ["a", "\r", "\u{3}", "\u{1b}[200~text\u{1b}[201~"] {
        assert!(is_typed(typed), "{typed:?}");
    }
}
