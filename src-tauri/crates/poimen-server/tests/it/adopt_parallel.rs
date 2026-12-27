//! The adoption rebuilds the history logs of several terminals at the same time (#1194): which
//! rebuild ends first changes neither the order of the list nor another terminal's screen.

use std::path::Path;

use poimen_client::protocol::TerminalStatus;
use poimen_server::history::{History, Limits};
use serde_json::{Value, json};

use crate::adopt::{Env, no_new_host, screen, start};

fn write_log(env: &Env, history: &History, id: &str, lines: usize) {
    for seq in 1..=lines {
        history.output_at(id, format!("line {seq} of {id}\r\n").as_bytes(), seq as u64);
    }
    history.flush();
    assert!(log_of(env, id).is_file(), "no log for {id}");
}

fn log_of(env: &Env, id: &str) -> std::path::PathBuf {
    env.state_file().with_file_name("history").join(id)
}

fn terminal(env: &Env, id: &str, endpoint: &Path) -> Value {
    json!({
        "id": id, "space_id": "s1", "name": id, "cwd": env.work(), "cols": 80, "rows": 24,
        "endpoint": endpoint, "seq": 0,
    })
}

#[test]
fn rebuilt_terminals_keep_the_stored_order_and_a_bad_log_costs_only_its_own() {
    let env = Env::new("parallel");
    std::fs::create_dir_all(env.state_file().parent().unwrap()).unwrap();
    let ids = ["t1", "t2", "t3", "t4", "t5", "t6"];
    let history = History::start(
        env.state_file().with_file_name("history"),
        Limits::default(),
        env.dir.join("history.log"),
    );
    // The first one is the longest, so it ends after those behind it.
    for (id, lines) in ids.iter().zip([2000, 1, 1, 1, 30, 1]) {
        write_log(&env, &history, id, lines);
    }
    drop(history);
    std::fs::remove_file(log_of(&env, "t2")).unwrap();
    std::fs::write(log_of(&env, "t4"), b"not a history log").unwrap();

    let gone = env.dir.join("hosts-gone");
    let state = json!({
        "spaces": [{"id": "s1", "name": "work", "cwd": env.work()}],
        "next_id": 7,
        "terminals": ids.map(|id| terminal(&env, id, &gone.join(id))),
    });
    std::fs::write(env.state_file(), state.to_string()).unwrap();

    let (client, _) = start(&env.dir, &env.config(1, no_new_host()));
    let listed = client.list_terminals(None).unwrap();
    let kept: Vec<_> = listed.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(kept, ["t1", "t3", "t5", "t6"]);
    for t in &listed {
        assert_eq!(t.status, TerminalStatus::Exited);
        let lines = match t.id.as_str() {
            "t1" => 2000,
            "t5" => 30,
            _ => 1,
        };
        let shown = screen(&client, &t.id);
        assert!(
            shown.contains(&format!("line {lines} of {}", t.id)),
            "{shown:?}"
        );
    }
}
