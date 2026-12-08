//! `limits.get`, `limits.changed` (ADR 0033, #1509) and `limits.release` (#1512) with a stubbed
//! source: no network.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
#[cfg(unix)] // Its fake agent is a shell script on a raw terminal.
#[path = "limits/signal.rs"]
mod signal;
#[path = "limits/spend.rs"]
mod spend;

use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{ClientInfo, ClientKind, Event, LimitsSnapshot, TerminalCreate};
use poimen_core::usage::{Login, Window};
use poimen_server::limits::LimitSource;
use poimen_server::report::{Plan, plan};
use poimen_server::{Config, PtyHost, Server};

/// Answers a fixed use per directory and counts the logins it was asked for.
struct Stub {
    asked: Mutex<Vec<Login>>,
    percent: Mutex<f64>,
}

impl LimitSource for Stub {
    fn read(&self, _agent: &str, login: &Login, _home: &Path) -> Result<Vec<Window>, String> {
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
    assert_eq!(work.readings[0].utilization, Some(0.4));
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
    assert_eq!(snap.accounts[2].readings[0].utilization, Some(0.55));
}

/// A 5-hour window at the set use, without a reset time or with a far one.
struct Window5h {
    percent: Mutex<f64>,
    resets_at: Option<&'static str>,
}

impl LimitSource for Window5h {
    fn read(&self, _agent: &str, _login: &Login, _home: &Path) -> Result<Vec<Window>, String> {
        Ok(vec![Window {
            label: "5h".into(),
            used_percent: Some(*self.percent.lock().unwrap()),
            resets_at: self.resets_at.map(str::to_owned),
        }])
    }
}

/// A server with the pause on and two terminals, read once.
struct Paused {
    _dir: ServerDir,
    client: Client,
    sweep: Box<dyn Fn(Instant) + Send + Sync>,
    terminals: [String; 2],
    changed: std::sync::mpsc::Receiver<()>,
}

fn paused_server(source: Arc<Window5h>) -> Paused {
    let dir = ServerDir::new("poimen-release-");
    let home = dir.join("home");
    let config_path = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(config_path.parent().unwrap()).unwrap();
    std::fs::write(&config_path, r#"{"limits":{"pause":{"enabled":true}}}"#).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home.clone()),
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    server.set_limit_source(source);
    let sweep: Box<dyn Fn(Instant) + Send + Sync> = Box::new(server.limits_sweeper());
    dir.serve(server);
    let client = Client::new(&config.socket);
    let space = client
        .create_space("api", &home.display().to_string())
        .unwrap();
    let terminals = [(); 2].map(|()| {
        client
            .create_terminal(&TerminalCreate {
                space_id: space.id.clone(),
                command: Some(vec!["sh".into()]),
                ..Default::default()
            })
            .unwrap()
            .id
    });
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
    sweep(Instant::now());
    changed(&rx);
    Paused {
        _dir: dir,
        client,
        sweep,
        terminals,
        changed: rx,
    }
}

fn changed(rx: &std::sync::mpsc::Receiver<()>) {
    rx.recv_timeout(Duration::from_secs(10))
        .expect("limits.changed");
}

fn decision(client: &Client, terminal_id: &str) -> String {
    let answer = client
        .request(
            "limits.hold",
            serde_json::json!({"terminal_id": terminal_id}),
        )
        .unwrap();
    answer["decision"].as_str().unwrap().to_owned()
}

fn paused(client: &Client, terminal_id: &str) -> bool {
    let all = client.list_terminals(None).unwrap();
    all.iter()
        .find(|t| t.id == terminal_id)
        .unwrap()
        .paused
        .is_some()
}

#[test]
fn a_released_terminal_is_not_held_again_before_the_reset() {
    let source = Arc::new(Window5h {
        percent: Mutex::new(95.0),
        resets_at: Some("2099-06-15T12:00:00Z"),
    });
    let Paused {
        _dir,
        client,
        terminals: [one, two],
        changed: rx,
        ..
    } = paused_server(source);
    for terminal in [&one, &two] {
        assert_eq!(decision(&client, terminal), "hold");
        changed(&rx);
    }

    client.limits_release(&one).unwrap();
    changed(&rx);
    assert!(!paused(&client, &one), "the mark goes with the release");
    assert_eq!(decision(&client, &one), "go");
    assert_eq!(decision(&client, &one), "go");
    assert!(!paused(&client, &one));
    // The other terminal of the account is still held.
    assert_eq!(decision(&client, &two), "hold");
    assert!(paused(&client, &two));

    assert!(client.limits_release("t99").is_err());
}

#[test]
fn a_release_ends_with_the_reset_of_its_window() {
    let source = Arc::new(Window5h {
        percent: Mutex::new(95.0),
        resets_at: None,
    });
    let Paused {
        _dir,
        client,
        sweep,
        terminals: [one, two],
        changed: rx,
    } = paused_server(source.clone());
    // A release of a terminal that is not held does nothing.
    client.limits_release(&two).unwrap();
    assert_eq!(decision(&client, &two), "hold");
    changed(&rx);

    assert_eq!(decision(&client, &one), "hold");
    changed(&rx);
    client.limits_release(&one).unwrap();
    changed(&rx);
    assert_eq!(decision(&client, &one), "go");

    // The window resets.
    *source.percent.lock().unwrap() = 3.0;
    let later = Instant::now() + Duration::from_secs(301);
    sweep(later);
    assert_eq!(decision(&client, &one), "go");

    // At the threshold again: held again.
    *source.percent.lock().unwrap() = 96.0;
    sweep(later + Duration::from_secs(301));
    assert_eq!(decision(&client, &one), "hold");
    assert!(paused(&client, &one));
}

/// 40 % of Claude's 5 hours; of Copilot the set answer.
struct PerHarness(Mutex<Result<Vec<Window>, String>>);

impl LimitSource for PerHarness {
    fn read(&self, agent: &str, _login: &Login, _home: &Path) -> Result<Vec<Window>, String> {
        if agent == "copilot" {
            return self.0.lock().unwrap().clone();
        }
        Ok(vec![Window {
            label: "5h".into(),
            used_percent: Some(40.0),
            resets_at: None,
        }])
    }
}

#[test]
fn the_default_logins_of_claude_and_copilot_are_read_apart() {
    let dir = ServerDir::new("poimen-limits-copilot-");
    let home = dir.join("home");
    std::fs::create_dir_all(home.join(".copilot")).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home),
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    let source = Arc::new(PerHarness(Mutex::new(Ok(vec![Window {
        label: "premium".into(),
        used_percent: Some(85.0),
        resets_at: Some("2099-01-01T00:00:00Z".into()),
    }]))));
    server.set_limit_source(source.clone());
    let sweep = server.limits_sweeper();
    dir.serve(server);
    let client = Client::new(&config.socket);
    // A connected client puts every account in use.
    let _events = client
        .subscribe_as(Some(ClientInfo {
            kind: ClientKind::App,
            pid: std::process::id(),
        }))
        .unwrap();

    let now = Instant::now();
    sweep(now);
    let snap = client.limits().unwrap();
    let agents: Vec<_> = snap
        .accounts
        .iter()
        .map(|a| (a.agent.as_str(), a.account.as_str()))
        .collect();
    assert_eq!(agents, [("claude", "default"), ("copilot", "default")]);
    let copilot = &snap.find("copilot", "default").unwrap().readings[0];
    assert_eq!(copilot.agent, "copilot");
    assert_eq!(copilot.window, "premium_monthly");
    assert_eq!(copilot.utilization, Some(0.85));
    let claude = &snap.find("claude", "default").unwrap().readings[0];
    assert_eq!(claude.utilization, Some(0.4));

    // A failure keeps the last reading with the error, and Claude's is not touched.
    *source.0.lock().unwrap() = Err("gh is not installed".into());
    sweep(now + Duration::from_secs(301));
    let snap = client.limits().unwrap();
    let copilot = snap.find("copilot", "default").unwrap();
    assert_eq!(copilot.error.as_deref(), Some("gh is not installed"));
    assert_eq!(snap.find("claude", "default").unwrap().error, None);
}

#[test]
fn a_report_updates_an_account_until_the_endpoint_is_read_again() {
    let dir = ServerDir::new("poimen-limits-report-");
    let home = dir.join("home");
    let config_path = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(config_path.parent().unwrap()).unwrap();
    std::fs::write(
        &config_path,
        r#"{"accounts":{"claude":[{"name":"work","dir":"~/work"}]}}"#,
    )
    .unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home.clone()),
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    server.set_limit_source(Arc::new(Window5h {
        percent: Mutex::new(40.0),
        resets_at: None,
    }));
    let sweep = server.limits_sweeper();
    dir.serve(server);
    let client = Client::new(&config.socket);
    let space = client
        .create_space("api", &home.display().to_string())
        .unwrap();
    let terminal = client
        .create_terminal(&TerminalCreate {
            space_id: space.id,
            command: Some(vec!["sh".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    client
        .request(
            "terminal.set_account",
            serde_json::json!({"terminal_id": terminal, "agent": "claude", "account": "work"}),
        )
        .unwrap();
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
    changed(&rx);

    // As the CLI sends it, now.
    let report = |args: &[&str], utilization: f64| {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let input = format!(r#"{{"five_hour":{{"utilization":{utilization}}}}}"#);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64;
        let Plan::Call { method, params } = plan(&args, None, nanos, &input).unwrap() else {
            panic!("expected a call");
        };
        client.request(method, params)
    };
    let used = |account: &str| {
        let snap = client.limits().unwrap();
        snap.find("claude", account).unwrap().readings[0].utilization
    };

    report(&["limits", "--terminal", &terminal], 0.9).unwrap();
    changed(&rx);
    assert_eq!((used("work"), used("default")), (Some(0.9), Some(0.4)));
    report(&["limits"], 0.8).unwrap();
    changed(&rx);
    assert_eq!((used("work"), used("default")), (Some(0.9), Some(0.8)));
    // `--account` wins over the terminal.
    report(
        &["limits", "--terminal", &terminal, "--account", "default"],
        0.7,
    )
    .unwrap();
    changed(&rx);
    assert_eq!((used("work"), used("default")), (Some(0.9), Some(0.7)));

    assert!(report(&["limits", "--account", "ghost"], 0.1).is_err());
    assert!(report(&["limits", "--terminal", "t99"], 0.1).is_err());
    assert_eq!(client.limits().unwrap().accounts.len(), 2);
    assert_eq!((used("work"), used("default")), (Some(0.9), Some(0.7)));

    // An old report changes nothing.
    client
        .request(
            "limits.report",
            serde_json::json!({"read_at": 1, "windows": [{"window": "five_hour", "utilization": 0.1}]}),
        )
        .unwrap();
    assert_eq!(used("default"), Some(0.7));

    // The endpoint takes over again.
    sweep(now + Duration::from_secs(301));
    changed(&rx);
    assert_eq!((used("work"), used("default")), (Some(0.4), Some(0.4)));
}
