//! `limits.get` and `limits.changed` (ADR 0033, #1509) with a stubbed source: no network.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{ClientInfo, ClientKind, Event, LimitsSnapshot};
use poimen_core::usage::{Login, Window};
use poimen_server::limits::LimitSource;
use poimen_server::{Config, PtyHost, Server};

/// Answers a fixed use per directory and counts the logins it was asked for.
struct Stub {
    asked: Mutex<Vec<Login>>,
    percent: Mutex<f64>,
}

impl LimitSource for Stub {
    fn read(&self, login: &Login, _home: &Path) -> Result<Vec<Window>, String> {
        self.asked.lock().unwrap().push(login.clone());
        if matches!(login, Login::Dir(d) if d.ends_with("broken")) {
            return Err("no Claude Code login found".into());
        }
        Ok(vec![Window {
            label: "5h".into(),
            used_percent: Some(*self.percent.lock().unwrap()),
            resets_at: Some("2026-12-06T20:00:00Z".into()),
        }])
    }
}

#[test]
fn the_readings_of_every_account_are_answered_and_a_change_is_announced() {
    let dir = ServerDir::new("poimen-limits-");
    let home = dir.join("home");
    let config_path = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(config_path.parent().unwrap()).unwrap();
    std::fs::write(
        &config_path,
        r#"{"accounts":{"claude":[{"name":"work","dir":"~/work"},{"name":"broken","dir":"~/broken"}],"codex":[{"name":"other","dir":"~/o"}]}}"#,
    )
    .unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home),
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    let stub = Arc::new(Stub {
        asked: Mutex::default(),
        percent: Mutex::new(40.0),
    });
    server.set_limit_source(stub.clone());
    let sweep = server.limits_sweeper();
    dir.serve(server);
    let client = Client::new(&config.socket);

    let empty: LimitsSnapshot =
        serde_json::from_value(client.request("limits.get", serde_json::json!({})).unwrap())
            .unwrap();
    assert!(empty.accounts.is_empty());

    // A client that said what it is gets the event.
    let events = client
        .subscribe_as(Some(ClientInfo {
            kind: ClientKind::App,
            pid: std::process::id(),
        }))
        .unwrap();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for event in events.flatten() {
            if event == (Event::LimitsChanged {}) {
                let _ = tx.send(());
            }
        }
    });

    let now = Instant::now();
    sweep(now);
    rx.recv_timeout(Duration::from_secs(10))
        .expect("limits.changed");
    let snap: LimitsSnapshot =
        serde_json::from_value(client.request("limits.get", serde_json::json!({})).unwrap())
            .unwrap();
    let names: Vec<_> = snap.accounts.iter().map(|a| a.account.as_str()).collect();
    assert_eq!(names, ["broken", "default", "work"]);
    let work = &snap.accounts[2];
    assert_eq!(work.readings[0].window, "five_hour");
    assert_eq!(work.readings[0].utilization, Some(40.0));
    assert_eq!(work.error, None);
    assert!(snap.accounts[0].readings.is_empty());
    assert_eq!(
        snap.accounts[0].error.as_deref(),
        Some("no Claude Code login found")
    );
    assert_eq!(
        stub.asked.lock().unwrap().len(),
        3,
        "the codex account is not read"
    );

    // Not due yet: nothing is asked and nothing is announced.
    sweep(now + Duration::from_secs(60));
    assert_eq!(stub.asked.lock().unwrap().len(), 3);
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());

    // Due, and the use moved.
    *stub.percent.lock().unwrap() = 55.0;
    sweep(now + Duration::from_secs(301));
    rx.recv_timeout(Duration::from_secs(10))
        .expect("limits.changed");
    let snap: LimitsSnapshot =
        serde_json::from_value(client.request("limits.get", serde_json::json!({})).unwrap())
            .unwrap();
    assert_eq!(snap.accounts[2].readings[0].utilization, Some(55.0));
}
