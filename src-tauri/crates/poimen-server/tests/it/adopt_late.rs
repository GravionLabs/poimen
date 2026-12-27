//! A host that answers the adoption later than its timeout is adopted late; only a host that is
//! gone ends its terminal (#2646). The fake host of a second server holds every connection
//! without a `hello` until the test releases it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use poimen_client::Client;
use poimen_client::protocol::host::{ClientMessage, HostMessage, to_line};
use poimen_client::protocol::{
    AgentStatus, AttachMode, Event, Terminal, TerminalCreate, TerminalStatus,
};
use poimen_client::transport::Conn;
use poimen_server::{AdoptTimes, PtyHost};
use serde_json::json;

use crate::adopt::{
    Env, Peer, WAIT, fake, forget_hosts, no_new_host, screen, start, wait_for_screen,
};
use crate::server_dir::ServerDir;

/// What the fake host does with the connections after the first server's.
#[derive(Clone, Copy, PartialEq)]
enum Later {
    /// Held until released, then greeted at this `seq`.
    Held(u64),
    /// The host is gone: nothing listens at its endpoint.
    Gone,
    /// Something other than a `hello`.
    Garbage,
}

struct Late {
    env: Env,
    release: Arc<AtomicBool>,
    /// What the host read from the server that greeted it after the release.
    heard: Receiver<ClientMessage>,
    /// The first server's terminal.
    id: String,
}

/// A first server with one terminal that printed `early `, stopped keeping it.
fn left_running(name: &str, later: Later) -> Late {
    let env = Env::new(name);
    let release = Arc::new(AtomicBool::new(false));
    let (tx, heard) = mpsc::channel();
    let released = Arc::clone(&release);
    let (host, _) = fake(move |listener, start, _| {
        let mut first = Peer::accept(&listener, 0, &start.endpoint);
        first.read();
        first.output(1, "early ");
        match later {
            Later::Gone => while first.read().is_some() {},
            Later::Garbage => loop {
                let conn = listener.accept().unwrap();
                let _ = std::io::Write::write_all(&mut &conn, b"what\n");
            },
            Later::Held(seq) => {
                let mut held: Vec<Conn> = Vec::new();
                loop {
                    let conn = listener.accept().unwrap();
                    if !released.load(Ordering::SeqCst) {
                        held.push(conn);
                        continue;
                    }
                    let (tx, endpoint) = (tx.clone(), start.endpoint.clone());
                    thread::spawn(move || serve(Peer::greet(conn, seq, &endpoint), &endpoint, &tx));
                }
            }
        }
    });
    let (a, a_down) = start(&env.dir, &env.config(1, host));
    let space = a.create_space("work", &env.work()).unwrap().id;
    let id = create(&a, &space, None);
    wait_for_screen(&a, &id, "early");
    a.shutdown_keeping_terminals().unwrap();
    a_down.recv_timeout(WAIT).unwrap();
    if later == Later::Gone {
        forget_hosts(&env.state_file());
    }
    Late {
        env,
        release,
        heard,
        id,
    }
}

fn serve(mut peer: Peer, endpoint: &Path, tx: &mpsc::Sender<ClientMessage>) {
    while let Some(message) = peer.read() {
        match message {
            ClientMessage::Attach { .. } => {
                peer.output(1, "early ");
                peer.output(2, "late");
            }
            ClientMessage::Kill => {
                let exit = HostMessage::Exit {
                    code: Some(0),
                    tree: Default::default(),
                };
                let _ = std::io::Write::write_all(&mut &peer.conn, &to_line(&exit));
                // As a real host, which is what the end of a test waits for.
                let _ = std::fs::remove_file(endpoint);
            }
            _ => {}
        }
        let _ = tx.send(message);
    }
}

fn create(client: &Client, space: &str, started_by: Option<&str>) -> String {
    client
        .create_terminal(&TerminalCreate {
            space_id: space.into(),
            command: Some(vec!["fake-shell".into()]),
            started_by: started_by.map(str::to_owned),
            ..Default::default()
        })
        .unwrap()
        .id
}

/// Short tries that go on for `late_for`.
fn times(late_for: Duration) -> AdoptTimes {
    AdoptTimes {
        hello: Duration::from_millis(100),
        pause: Duration::from_millis(10),
        late_for,
    }
}

/// The next server on the same state, on socket number `n`.
fn restart(dir: &ServerDir, env: &Env, n: u32, times: AdoptTimes) -> (Client, Receiver<()>) {
    let config = env.config(n, no_new_host());
    let server = loop {
        match poimen_server::Server::bind_with(config.clone(), times) {
            Ok(server) => break server,
            // The locks of the server just shut down can be held a moment longer.
            Err(_) => thread::yield_now(),
        }
    };
    let (tx, rx) = mpsc::channel();
    server.on_shutdown(move || {
        let _ = tx.send(());
    });
    dir.serve(server);
    (Client::new(&config.socket), rx)
}

fn listed(client: &Client, id: &str) -> Option<Terminal> {
    let all = client.list_terminals(None).unwrap();
    all.into_iter().find(|t| t.id == id)
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < deadline, "{what} never happened");
        thread::yield_now();
    }
}

/// The next message of `wanted` the released host reads.
fn heard(late: &Late, wanted: impl Fn(&ClientMessage) -> bool) {
    let deadline = Instant::now() + WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let message = late.heard.recv_timeout(left).expect("the host heard it");
        if wanted(&message) {
            return;
        }
    }
}

fn server_log(env: &Env) -> String {
    std::fs::read_to_string(env.state_file().with_file_name("server.log")).unwrap()
}

const LONG: Duration = Duration::from_secs(60);

#[test]
fn a_host_that_answers_late_is_listed_as_running_and_then_adopted() {
    let late = left_running("late", Later::Held(2));
    let (b, _) = restart(&late.env.dir, &late.env, 2, times(LONG));
    let id = late.id.as_str();

    let terminal = listed(&b, id).expect("listed");
    assert_eq!(terminal.status, TerminalStatus::Running);
    assert!(screen(&b, id).contains("early"), "{}", screen(&b, id));
    let refused = b.input(id, "x").unwrap_err().to_string();
    assert!(refused.contains("has not answered yet"), "{refused}");
    let error = b
        .request("terminal.input", json!({"terminal_id": id, "data": "x"}))
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("Internal"),
        "not `exited`: {error:?}"
    );
    assert!(b.resize(id, 100, 30).is_err());
    // A second restart finds the host again.
    let stored = &late.env.state()["terminals"][0];
    assert_eq!(stored["seq"], 1);
    assert!(stored["endpoint"].as_str().unwrap().ends_with(id));

    late.release.store(true, Ordering::SeqCst);
    let text = wait_for_screen(&b, id, "late");
    assert_eq!(text.matches("early").count(), 1, "{text:?}");
    assert!(text.contains("early late"), "{text:?}");
    b.input(id, "ls\r").unwrap();
    heard(&late, |m| matches!(m, ClientMessage::Input { .. }));
    b.resize(id, 100, 30).unwrap();
    heard(&late, |m| matches!(m, ClientMessage::Resize { .. }));
    let terminal = listed(&b, id).unwrap();
    assert!(terminal.survives_restart);
    assert_eq!(terminal.host_version.as_deref(), Some("fake"));
}

#[test]
fn a_log_of_records_the_late_host_never_had_leaves_the_screen() {
    let late = left_running("other-log", Later::Held(0));
    let mut state = late.env.state();
    state["terminals"][0]["seq"] = json!(0);
    std::fs::write(late.env.state_file(), state.to_string()).unwrap();
    let (b, _) = restart(&late.env.dir, &late.env, 2, times(LONG));
    assert!(screen(&b, &late.id).contains("early"));

    late.release.store(true, Ordering::SeqCst);
    let text = wait_for_screen(&b, &late.id, "late");
    assert_eq!(text.matches("early").count(), 1, "{text:?}");
}

#[test]
fn a_host_that_is_gone_or_answers_with_something_else_ends_its_terminal_at_once() {
    for (name, later) in [("gone", Later::Gone), ("garbage", Later::Garbage)] {
        let late = left_running(name, later);
        let (b, _) = restart(&late.env.dir, &late.env, 2, times(LONG));
        // No wait: it was decided when the server bound.
        let terminal = listed(&b, &late.id).expect("kept with its history");
        assert_eq!(terminal.status, TerminalStatus::Exited, "{name}");
        assert!(screen(&b, &late.id).contains("early"), "{name}");
    }
}

/// The events of `client` from now on.
fn events(client: &Client) -> Receiver<Event> {
    let (tx, rx) = mpsc::channel();
    let stream = client.subscribe().unwrap();
    thread::spawn(move || {
        for event in stream.flatten() {
            let _ = tx.send(event);
        }
    });
    rx
}

fn wait_event(events: &Receiver<Event>, wanted: impl Fn(&Event) -> bool) {
    let deadline = Instant::now() + WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if wanted(&events.recv_timeout(left).expect("the event")) {
            return;
        }
    }
}

#[test]
fn a_host_that_never_answers_ends_its_terminal_after_the_last_try() {
    for history in [true, false] {
        let late = left_running(&format!("never-{history}"), Later::Held(2));
        if !history {
            let log = late.env.state_file().with_file_name("history");
            std::fs::remove_file(log.join(&late.id)).unwrap();
        }
        let (b, _) = restart(&late.env.dir, &late.env, 2, times(Duration::from_secs(1)));
        let events = events(&b);
        let id = late.id.clone();
        if history {
            wait_event(
                &events,
                |e| matches!(e, Event::TerminalExited { terminal_id, .. } if *terminal_id == id),
            );
            assert_eq!(listed(&b, &id).unwrap().status, TerminalStatus::Exited);
            assert!(screen(&b, &id).contains("early"));
            assert_eq!(late.env.state()["terminals"][0]["seq"], 0);
        } else {
            wait_event(
                &events,
                |e| matches!(e, Event::TerminalClosed { terminal_id, .. } if *terminal_id == id),
            );
            until("removed", || listed(&b, &id).is_none());
            assert_eq!(b.list_layout().unwrap().tabs.len(), 0);
            let terminals = &late.env.state()["terminals"];
            assert!(
                terminals.as_array().is_none_or(Vec::is_empty),
                "{terminals}"
            );
        }
        let log = server_log(&late.env);
        assert!(
            log.contains("did not answer (no hello) after ") && log.contains(" tries in "),
            "{log}"
        );
        late.release.store(true, Ordering::SeqCst);
    }
}

#[test]
fn closing_a_late_terminal_ends_its_host_when_it_answers() {
    let late = left_running("close", Later::Held(2));
    let (b, _) = restart(&late.env.dir, &late.env, 2, times(LONG));
    b.close_terminal(&late.id).unwrap();
    late.release.store(true, Ordering::SeqCst);
    heard(&late, |m| *m == ClientMessage::Kill);
    assert!(listed(&b, &late.id).is_none(), "it does not come back");
}

#[test]
fn a_shutdown_that_ends_the_terminals_waits_for_the_late_host_and_ends_it() {
    let late = left_running("shutdown", Later::Held(2));
    let (b, down) = restart(&late.env.dir, &late.env, 2, times(LONG));
    b.shutdown().unwrap();
    assert!(
        down.recv_timeout(Duration::from_millis(500)).is_err(),
        "the process stays while the host is late"
    );
    late.release.store(true, Ordering::SeqCst);
    heard(&late, |m| *m == ClientMessage::Kill);
    down.recv_timeout(WAIT).unwrap();
}

#[test]
fn a_second_restart_while_tries_remain_tries_the_host_again() {
    let late = left_running("again", Later::Held(2));
    let (b, b_down) = restart(&late.env.dir, &late.env, 2, times(LONG));
    b.shutdown_keeping_terminals().unwrap();
    b_down.recv_timeout(WAIT).unwrap();
    assert_eq!(late.env.state()["terminals"][0]["seq"], 1);

    let (c, _) = restart(&late.env.dir, &late.env, 3, times(LONG));
    assert_eq!(
        listed(&c, &late.id).unwrap().status,
        TerminalStatus::Running
    );
    late.release.store(true, Ordering::SeqCst);
    assert!(wait_for_screen(&c, &late.id, "late").contains("early late"));
}

#[test]
fn a_shutdown_while_late_writes_no_log_for_a_terminal_without_one() {
    let late = left_running("no-log", Later::Held(2));
    let log = late.env.state_file().with_file_name("history");
    let log = log.join(&late.id);
    std::fs::remove_file(&log).unwrap();
    let (b, b_down) = restart(&late.env.dir, &late.env, 2, times(LONG));
    b.shutdown_keeping_terminals().unwrap();
    b_down.recv_timeout(WAIT).unwrap();
    assert!(!log.exists(), "an empty grid is no history");
    late.release.store(true, Ordering::SeqCst);
}

#[test]
fn a_report_to_a_late_starter_waits_and_a_hibernation_stays() {
    // Both terminals are late: every host of the fake behaves the same.
    let env = Env::new("waits");
    let release = Arc::new(AtomicBool::new(false));
    let (tx, heard_rx) = mpsc::channel();
    let released = Arc::clone(&release);
    let (host, _): (PtyHost, _) = fake(move |listener, start, _| {
        let mut first = Peer::accept(&listener, 0, &start.endpoint);
        first.read();
        first.output(1, "early ");
        let mut held = Vec::new();
        loop {
            let conn = listener.accept().unwrap();
            if !released.load(Ordering::SeqCst) {
                held.push(conn);
                continue;
            }
            let (tx, endpoint) = (tx.clone(), start.endpoint.clone());
            thread::spawn(move || serve(Peer::greet(conn, 2, &endpoint), &endpoint, &tx));
        }
    });
    let (a, a_down) = start(&env.dir, &env.config(1, host));
    let space = a.create_space("work", &env.work()).unwrap().id;
    let starter = create(&a, &space, None);
    let worker = create(&a, &space, Some(&starter));
    let sleeper = create(&a, &space, None);
    for id in [&starter, &worker, &sleeper] {
        wait_for_screen(&a, id, "early");
    }
    a.request(
        "terminal.report_agent",
        json!({"terminal_id": starter, "seq": 1, "status": AgentStatus::Idle, "agent": "claude"}),
    )
    .unwrap();
    a.shutdown_keeping_terminals().unwrap();
    a_down.recv_timeout(WAIT).unwrap();
    let mut state = env.state();
    for terminal in state["terminals"].as_array_mut().unwrap() {
        if terminal["id"] == sleeper.as_str() {
            terminal["hibernated"] = json!({"agent": "claude", "session_id": "s-7", "since": 1});
        }
    }
    std::fs::write(env.state_file(), state.to_string()).unwrap();

    let (b, _) = restart(&env.dir, &env, 2, times(LONG));
    b.request(
        "terminal.report_done",
        json!({"terminal_id": worker, "outcome": "succeeded", "summary": "done"}),
    )
    .unwrap();
    let report = listed(&b, &worker).unwrap().report.unwrap();
    assert!(!report.notified, "nobody could be told yet");
    let control = b.attach(&sleeper, AttachMode::Control, false).unwrap();
    assert!(listed(&b, &sleeper).unwrap().hibernated.is_some());

    release.store(true, Ordering::SeqCst);
    until("the report", || {
        listed(&b, &worker).unwrap().report.unwrap().notified
    });
    let (mut told, mut resumed) = (false, false);
    let deadline = Instant::now() + WAIT;
    while !(told && resumed) {
        let left = deadline.saturating_duration_since(Instant::now());
        let message = heard_rx.recv_timeout(left).expect("the hosts heard both");
        if let ClientMessage::Input { bytes } = message {
            let text = poimen_client::protocol::decode_bytes(&bytes).unwrap();
            let text = String::from_utf8_lossy(&text);
            told |= text.contains("reported succeeded");
            resumed |= text.contains("s-7");
        }
    }
    drop(control);
}

/// Gives the stored terminal a held command, as `setupPolicy: "wait"` leaves it; the marker is
/// empty, which is "the setup still runs".
fn hold_command(late: &Late) -> PathBuf {
    let marker = late.env.dir.join("marker");
    std::fs::write(&marker, "").unwrap();
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let mut state = late.env.state();
    state["terminals"][0]["held"] = json!({
        "command": "run-dev",
        "marker": marker,
        "since_ms": u64::try_from(since.as_millis()).unwrap(),
    });
    std::fs::write(late.env.state_file(), state.to_string()).unwrap();
    marker
}

#[test]
fn a_held_command_is_typed_once_into_a_host_adopted_late() {
    let late = left_running("held", Later::Held(2));
    let marker = hold_command(&late);
    let (b, _) = restart(&late.env.dir, &late.env, 2, times(LONG));
    std::fs::write(&marker, "ok").unwrap();
    late.release.store(true, Ordering::SeqCst);
    let typed = |message| match message {
        ClientMessage::Input { bytes } => {
            let bytes = poimen_client::protocol::decode_bytes(&bytes).unwrap();
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        _ => None,
    };
    let next = || loop {
        let message = late.heard.recv_timeout(WAIT).expect("the host heard it");
        if let Some(text) = typed(message) {
            return text;
        }
    };
    assert!(next().contains("run-dev"));
    assert!(late.env.state()["terminals"][0].get("held").is_none());
    assert!(!marker.exists());
    b.input(&late.id, "end\r").unwrap();
    assert_eq!(next(), "end\r", "typed once");
}

#[test]
fn a_late_host_given_up_with_its_history_drops_the_held_command() {
    let late = left_running("held-never", Later::Held(2));
    let marker = hold_command(&late);
    let (b, _) = restart(&late.env.dir, &late.env, 2, times(Duration::from_secs(1)));
    until("the end", || {
        listed(&b, &late.id).unwrap().status == TerminalStatus::Exited
    });
    until("the marker to go", || !marker.exists());
    assert!(late.env.state()["terminals"][0].get("held").is_none());
    late.release.store(true, Ordering::SeqCst);
}

#[test]
fn a_late_host_of_a_gone_space_drops_the_held_command() {
    let late = left_running("held-space", Later::Held(2));
    let marker = hold_command(&late);
    let mut state = late.env.state();
    state["terminals"][0]["space_id"] = json!("gone");
    std::fs::write(late.env.state_file(), state.to_string()).unwrap();
    let (b, _) = restart(&late.env.dir, &late.env, 2, times(LONG));
    assert!(listed(&b, &late.id).is_none());
    assert!(!marker.exists());
    late.release.store(true, Ordering::SeqCst);
    heard(&late, |m| *m == ClientMessage::Kill);
}
