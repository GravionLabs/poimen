//! `terminal.attach` end to end: snapshot, stream, roles, backpressure.
//!
//! Most tests drive POSIX shell scripts (`sh -c`, `printf`, `stty`, `head`) and are Unix-only on
//! purpose; Windows runs the platform-free ones, `terminal.detach` and a `cmd.exe` smoke test.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::protocol::{
    AttachMode, DetachReason, ErrorCode, Event, SetColors, TerminalCreate, decode_bytes,
};
use poimen_client::transport::{self, Conn};
use poimen_client::{Attachment, Client, ClientError};
use poimen_server::{Config, PtyHost, Server};

struct Env {
    dir: ServerDir,
}

impl Env {
    fn new(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-at-{name}-"));
        std::fs::create_dir_all(dir.join("work")).unwrap();
        Self { dir }
    }
}

struct Fixture {
    _env: Env,
    client: Client,
    socket: PathBuf,
    space: String,
}

fn fixture(name: &str) -> Fixture {
    let env = Env::new(name);
    let config = Config {
        socket: env.dir.join("run").join("server.sock"),
        state_file: env.dir.join("state").join("server.json"),
        history_dir: env
            .dir
            .join("state")
            .join("server.json")
            .with_file_name("history"),
        scrollback: 1000,
        home: None,
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    env.dir.serve(server);
    let client = Client::new(&config.socket);
    let work = env.dir.join("work").canonicalize().unwrap();
    let space = client
        .create_space("work", &work.display().to_string())
        .unwrap()
        .id;
    Fixture {
        _env: env,
        client,
        socket: config.socket,
        space,
    }
}

impl Fixture {
    fn create(&self, argv: &[&str]) -> String {
        self.client
            .create_terminal(&TerminalCreate {
                space_id: self.space.clone(),
                command: Some(argv.iter().map(|a| (*a).to_string()).collect()),
                ..Default::default()
            })
            .unwrap()
            .id
    }

    /// A terminal running `script` with `sh -c`.
    #[cfg(unix)]
    fn run(&self, script: &str) -> String {
        self.create(&["sh", "-c", script])
    }

    /// A terminal that prints nothing and runs for 30 s.
    fn idle(&self) -> String {
        if cfg!(windows) {
            self.create(&["cmd.exe", "/d", "/c", "ping -n 30 127.0.0.1 >nul"])
        } else {
            self.create(&["sh", "-c", "sleep 30"])
        }
    }

    /// Attaches; the reads time out after 20 s where the transport has timeouts (not Windows).
    fn attach(&self, id: &str, mode: AttachMode) -> Attachment {
        let a = self.client.attach(id, mode, false).unwrap();
        if transport::TIMEOUTS_SUPPORTED {
            a.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        }
        a
    }

    fn events(&self) -> Receiver<Event> {
        let stream = self.client.subscribe().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for event in stream.flatten() {
                if tx.send(event).is_err() {
                    return;
                }
            }
        });
        rx
    }
}

fn wait_for_event(rx: &Receiver<Event>, pred: impl Fn(&Event) -> bool) -> Event {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let event = rx.recv_timeout(left).expect("event did not arrive");
        if pred(&event) {
            return event;
        }
    }
}

fn snapshot_text(a: &Attachment) -> String {
    String::from_utf8_lossy(&decode_bytes(&a.info.snapshot).unwrap()).into_owned()
}

/// Reads records until `pred` accepts one. `out` collects the output bytes, which `pred` also
/// sees (those read so far).
fn read_until(
    a: &mut Attachment,
    out: &mut Vec<u8>,
    mut pred: impl FnMut(&Event, &[u8]) -> bool,
) -> Event {
    loop {
        let record = a
            .next_record()
            .expect("stream ended before the record came");
        if let Event::TerminalOutput { data, .. } = &record {
            out.extend(decode_bytes(data).unwrap());
        }
        if pred(&record, out) {
            return record;
        }
    }
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    String::from_utf8_lossy(haystack).contains(needle)
}

fn wait_for_snapshot(f: &Fixture, id: &str, needle: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let probe = f.client.attach(id, AttachMode::Observe, false).unwrap();
        if snapshot_text(&probe).contains(needle) {
            return;
        }
        assert!(Instant::now() < deadline, "{needle} never reached the grid");
        thread::sleep(Duration::from_millis(30));
    }
}

#[cfg(unix)]
#[test]
fn output_written_before_attach_is_in_the_snapshot() {
    let f = fixture("before");
    let id = f.run("printf 'written-before'; sleep 30");
    wait_for_snapshot(&f, &id, "written-before");
    let a = f.attach(&id, AttachMode::Observe);
    assert!(snapshot_text(&a).contains("written-before"));
    assert_eq!((a.info.cols, a.info.rows), (80, 24));
}

#[cfg(unix)]
#[test]
fn snapshot_plus_stream_cover_every_line_exactly_once() {
    let f = fixture("cover");
    let id = f.run(
        "i=0; while [ $i -lt 400 ]; do printf 'line%d\\r\\n' $i; i=$((i+1)); sleep 0.005; done; sleep 30",
    );
    wait_for_snapshot(&f, &id, "line20");
    let mut a = f.attach(&id, AttachMode::Observe);
    let snapshot = snapshot_text(&a);
    let mut last_seq = a.info.seq;
    let mut stream = Vec::new();
    read_until(&mut a, &mut stream, |e, out| {
        if let Event::TerminalOutput { seq, .. } = e {
            assert_eq!(
                *seq,
                last_seq + 1,
                "sequence numbers are contiguous from the snapshot"
            );
            last_seq = *seq;
        }
        contains(out, "line399")
    });
    let text = format!("{snapshot}{}", String::from_utf8_lossy(&stream));
    let numbers: Vec<u32> = text
        .split("line")
        .skip(1)
        .filter_map(|rest| {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect();
    assert!(numbers.len() > 20, "{numbers:?}");
    for pair in numbers.windows(2) {
        assert_eq!(pair[1], pair[0] + 1, "lines {pair:?} are not consecutive");
    }
    assert_eq!(*numbers.last().unwrap(), 399);
}

#[cfg(unix)]
#[test]
fn the_snapshot_carries_the_terminal_modes() {
    let f = fixture("modes");
    let id = f.run("printf '\\033[?1049h\\033[?1006h\\033[?2004h\\033]2;build\\007'; sleep 30");
    wait_for_snapshot(&f, &id, "\u{1b}[?1049h");
    let text = snapshot_text(&f.attach(&id, AttachMode::Observe));
    for expected in [
        "\u{1b}[?1049h",
        "\u{1b}[?1006h",
        "\u{1b}[?2004h",
        "\u{1b}]2;build",
    ] {
        assert!(text.contains(expected), "{expected:?} missing in {text:?}");
    }
}

#[cfg(unix)]
#[test]
fn only_the_controller_sends_input_and_sets_the_size() {
    let f = fixture("roles");
    let id = f.run("cat");
    let mut controller = f.attach(&id, AttachMode::Control);
    let mut observer = f.attach(&id, AttachMode::Observe);

    for result in [observer.input("nope\n"), observer.resize(50, 10)] {
        assert!(
            matches!(
                result,
                Err(ClientError::Server {
                    code: ErrorCode::NotController,
                    ..
                })
            ),
            "{result:?}"
        );
    }
    // A short-lived connection may not resize while someone controls.
    assert!(matches!(
        f.client.resize(&id, 50, 10),
        Err(ClientError::Server {
            code: ErrorCode::NotController,
            ..
        })
    ));

    controller.input("hello\n").unwrap();
    controller.resize(100, 30).unwrap();
    // The observer's output is kept across both waits: the echo of "hello" may arrive before
    // the resize record, and a fresh buffer per wait would throw it away.
    let mut controller_out = Vec::new();
    let mut observer_out = Vec::new();
    read_until(&mut controller, &mut controller_out, |e, _| {
        matches!(
            e,
            Event::TerminalResized {
                cols: 100,
                rows: 30,
                ..
            }
        )
    });
    read_until(&mut observer, &mut observer_out, |e, _| {
        matches!(
            e,
            Event::TerminalResized {
                cols: 100,
                rows: 30,
                ..
            }
        )
    });
    let listed = f.client.list_terminals(None).unwrap();
    assert_eq!((listed[0].cols, listed[0].rows), (100, 30));
    // The echo of the controller's input reaches the observer too, the refused input never
    // reached the terminal.
    // The echo may already sit in the buffer from the resize wait; `read_until` only checks
    // the predicate after it reads a record.
    if !contains(&observer_out, "hello") {
        read_until(&mut observer, &mut observer_out, |_, out| {
            contains(out, "hello")
        });
    }
    assert!(!contains(&observer_out, "nope"));
}

#[test]
fn without_a_controller_a_short_lived_connection_may_resize() {
    let f = fixture("noctl");
    let id = f.idle();
    f.client.resize(&id, 90, 20).unwrap();
    let a = f.attach(&id, AttachMode::Observe);
    assert_eq!((a.info.cols, a.info.rows), (90, 20));
}

#[cfg(unix)]
#[test]
fn an_observer_resizes_its_terminal_while_nobody_controls_it() {
    // A split tab's unfocused leaf is an observer; it follows its container while no one
    // controls the terminal, and every observer sees the new size.
    let f = fixture("obsresize");
    let id = f.idle();
    let mut observer = f.attach(&id, AttachMode::Observe);
    observer.resize(90, 20).unwrap();
    let mut out = Vec::new();
    read_until(&mut observer, &mut out, |e, _| {
        matches!(
            e,
            Event::TerminalResized {
                cols: 90,
                rows: 20,
                ..
            }
        )
    });
    let listed = f.client.list_terminals(None).unwrap();
    assert_eq!((listed[0].cols, listed[0].rows), (90, 20));
}

#[cfg(unix)]
#[test]
fn taking_over_the_control_is_explicit_and_reported() {
    let f = fixture("takeover");
    let id = f.run("sleep 30");
    let events = f.events();
    let mut first = f.attach(&id, AttachMode::Control);
    wait_for_event(&events, |e| {
        matches!(e, Event::TerminalControllerAttached { .. })
    });

    match f.client.attach(&id, AttachMode::Control, false) {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::Conflict),
        other => panic!("{:?}", other.map(|a| a.info)),
    }
    let mut second = f.client.attach(&id, AttachMode::Control, true).unwrap();
    second
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();

    let mut out = Vec::new();
    let detached = read_until(&mut first, &mut out, |e, _| {
        matches!(e, Event::TerminalDetached { .. })
    });
    assert_eq!(
        detached,
        Event::TerminalDetached {
            terminal_id: id.clone(),
            reason: DetachReason::TakenOver
        }
    );
    // The old controller lost its rights, the new one has them.
    assert!(first.input("x").is_err());
    second.input("true\n").unwrap();
    wait_for_event(&events, |e| {
        matches!(e, Event::TerminalControllerDetached { .. })
    });
    wait_for_event(&events, |e| {
        matches!(e, Event::TerminalControllerAttached { .. })
    });

    // Closing the controller's connection is reported as a detach.
    drop(second);
    wait_for_event(&events, |e| {
        matches!(e, Event::TerminalControllerDetached { .. })
    });
    assert!(f.client.attach(&id, AttachMode::Control, false).is_ok());
}

#[cfg(unix)]
#[test]
fn an_observer_that_does_not_read_is_thinned_not_detached_while_the_controller_keeps_receiving() {
    let f = fixture("slow");
    // Starts after a second, so both are attached before the flood.
    let id = f.run("sleep 1; yes 0123456789abcdef | head -c 20000000; sleep 30");
    let mut controller = f.attach(&id, AttachMode::Control);
    let mut slow = f.attach(&id, AttachMode::Observe);

    // The controller keeps reading on a thread of its own and signals once it received more
    // than the observer's queue (128 records of at most 32 KiB) and socket buffer can hold, so
    // the observer has overflowed by then.
    let (overflowed, signal) = mpsc::channel();
    let reader = thread::spawn(move || {
        let mut received = 0usize;
        let mut out = Vec::new();
        read_until(&mut controller, &mut out, |e, _| {
            if let Event::TerminalOutput { data, .. } = e {
                received += data.len() / 4 * 3;
            }
            if received >= 6_000_000 {
                let _ = overflowed.send(());
            }
            received >= 20_000_000
        });
        controller
    });
    // The observer must start reading before its writer's blocked write gives up (5 s, then the
    // connection closes without a record), so it waits for the overflow, not for the whole flood.
    signal
        .recv_timeout(Duration::from_secs(30))
        .expect("the controller did not receive the flood");

    // The slow observer is not detached (#976): after what was queued for it, its stream is
    // thinned and a resync (the grid as one output record, starting with RIS) follows.
    let mut ignored = Vec::new();
    let end = read_until(&mut slow, &mut ignored, |e, _| match e {
        Event::TerminalDetached { .. } => true,
        Event::TerminalOutput { data, .. } => {
            decode_bytes(data).is_ok_and(|bytes| bytes.starts_with(b"\x1bc"))
        }
        _ => false,
    });
    match end {
        Event::TerminalOutput { data, .. } => {
            let bytes = decode_bytes(&data).unwrap();
            assert!(bytes.starts_with(b"\x1bc"), "not a resync");
        }
        other => panic!("the observer was detached: {other:?}"),
    }
    // The controller received everything, is still attached and can still type.
    let mut controller = reader.join().unwrap();
    controller.input("\n").unwrap();
}

#[cfg(unix)]
#[test]
fn exit_and_detach_are_distinct_records() {
    let f = fixture("exit");
    let id = f.run("sleep 0.5; printf bye; exit 3");
    let mut a = f.attach(&id, AttachMode::Observe);
    let mut out = Vec::new();
    let end = read_until(&mut a, &mut out, |e, _| {
        matches!(
            e,
            Event::TerminalExited { .. } | Event::TerminalDetached { .. }
        )
    });
    assert_eq!(
        end,
        Event::TerminalExited {
            terminal_id: id.clone(),
            exit_code: Some(3)
        }
    );
    assert!(
        contains(&out, "bye"),
        "the output comes before the exit record"
    );

    // Attaching to an exited terminal gives the final screen and the exit record.
    let mut late = f.attach(&id, AttachMode::Observe);
    assert!(snapshot_text(&late).contains("bye"));
    assert_eq!(
        late.next_record().unwrap(),
        Event::TerminalExited {
            terminal_id: id,
            exit_code: Some(3)
        }
    );
}

#[test]
fn closing_a_terminal_detaches_its_clients() {
    let f = fixture("close");
    let id = f.idle();
    let mut a = f.attach(&id, AttachMode::Observe);
    f.client.close_terminal(&id).unwrap();
    let mut out = Vec::new();
    let end = read_until(&mut a, &mut out, |e, _| {
        matches!(e, Event::TerminalDetached { .. })
    });
    assert_eq!(
        end,
        Event::TerminalDetached {
            terminal_id: id,
            reason: DetachReason::Closed
        }
    );
}

/// A raw connection: lines are written as they are, read on a helper thread so a test never
/// hangs (named pipes have no read timeout).
struct Raw {
    conn: Conn,
    lines: Receiver<Option<String>>,
}

impl Raw {
    fn connect(socket: &std::path::Path) -> Self {
        let conn = Conn::connect(socket).unwrap();
        let reader = conn.clone();
        let (tx, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(reader).lines() {
                let Ok(line) = line else { break };
                if tx.send(Some(line)).is_err() {
                    return;
                }
            }
            let _ = tx.send(None);
        });
        Self { conn, lines }
    }

    fn send(&self, line: &str) {
        let mut w = &self.conn;
        writeln!(w, "{line}").unwrap();
    }

    /// The next line with this response id (stream records are skipped); `None` when the
    /// connection ended first.
    fn response(&self, id: &str) -> Option<serde_json::Value> {
        loop {
            let line = self
                .lines
                .recv_timeout(Duration::from_secs(10))
                .expect("no line within 10 s")?;
            let value: serde_json::Value = serde_json::from_str(&line).unwrap();
            if value["id"] == id {
                return Some(value);
            }
        }
    }

    /// Whether the server ends the connection within 10 s.
    fn ends(&self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while let Ok(line) = self
            .lines
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            if line.is_none() {
                return true;
            }
        }
        false
    }
}

#[test]
fn terminal_detach_answers_and_then_ends_the_connection() {
    let f = fixture("detach");
    let id = f.idle();
    let events = f.events();
    let raw = Raw::connect(&f.socket);
    raw.send(&format!(
        r#"{{"id":"a","method":"terminal.attach","params":{{"terminal_id":"{id}","mode":"control"}}}}"#
    ));
    assert_eq!(raw.response("a").unwrap()["result"]["mode"], "control");
    wait_for_event(&events, |e| {
        matches!(e, Event::TerminalControllerAttached { .. })
    });

    // Another terminal's id is refused and the attachment stays.
    raw.send(r#"{"id":"w","method":"terminal.detach","params":{"terminal_id":"t999"}}"#);
    assert_eq!(
        raw.response("w").unwrap()["error"]["code"],
        "invalid_request"
    );

    raw.send(&format!(
        r#"{{"id":"d","method":"terminal.detach","params":{{"terminal_id":"{id}"}}}}"#
    ));
    assert_eq!(
        raw.response("d").unwrap()["result"],
        serde_json::json!({"detached": true})
    );
    assert!(raw.ends(), "the server did not close the connection");
    assert_eq!(
        wait_for_event(&events, |e| matches!(
            e,
            Event::TerminalControllerDetached { .. }
        )),
        Event::TerminalControllerDetached { terminal_id: id }
    );
}

#[test]
fn terminal_detach_needs_an_attached_connection() {
    let f = fixture("detach-plain");
    let raw = Raw::connect(&f.socket);
    raw.send(r#"{"id":"d","method":"terminal.detach","params":{"terminal_id":"t1"}}"#);
    assert_eq!(
        raw.response("d").unwrap()["error"]["code"],
        "invalid_request"
    );
    raw.send(r#"{"id":"p","method":"ping"}"#);
    assert!(raw.response("p").unwrap()["result"]["pid"].is_number());
}

#[test]
fn attach_errors() {
    let f = fixture("errors");
    match f.client.attach("t999", AttachMode::Observe, false) {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::NotFound),
        other => panic!("{:?}", other.map(|a| a.info)),
    }
    let bad = f.client.request(
        "terminal.attach",
        serde_json::json!({"terminal_id": "t1", "mode": "spectate"}),
    );
    assert!(matches!(
        bad,
        Err(ClientError::Server {
            code: ErrorCode::InvalidParams,
            ..
        })
    ));
}

/// Waits for `file` in the work directory to have the given content.
#[cfg(unix)]
fn wait_for_file(f: &Fixture, name: &str, expected: &str) {
    let path = f._env.dir.join("work").join(name);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let text = std::fs::read(&path).unwrap_or_default();
        if text == expected.as_bytes() {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{name}: got {:?}",
            String::from_utf8_lossy(&text)
        );
        thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
#[test]
fn a_program_without_an_app_gets_answers_to_its_terminal_queries() {
    let f = fixture("queries");
    f.client
        .set_colors(&SetColors {
            foreground: "#c0c0c0".into(),
            background: "#112233".into(),
            cursor: None,
            palette: None,
        })
        .unwrap();
    // 25 bytes: ESC ] 11 ; rgb:1111/2222/3333 ESC \
    f.run(
        "stty raw -echo; printf '\\033]11;?\\033\\\\'; head -c 25 > osc.txt; \
         printf '\\033[c'; head -c 5 > da.txt",
    );
    wait_for_file(&f, "osc.txt", "\x1b]11;rgb:1111/2222/3333\x1b\\");
    wait_for_file(&f, "da.txt", "\x1b[?6c");
}

#[cfg(unix)]
const DETECT: &str = "\x1b]7501;?:states=idle,working,blocked,done,error,clear:kinds=permission,question,auth:tones=warning\x1b\\";

#[cfg(unix)]
#[test]
fn the_osc_7501_query_is_answered_ahead_of_da1_without_a_controller() {
    let f = fixture("detect");
    f.run(&format!(
        "stty raw -echo; printf '\\033]7501;?\\033\\\\\\033[c'; head -c {} > det.txt",
        DETECT.len() + 5
    ));
    wait_for_file(&f, "det.txt", &format!("{DETECT}\x1b[?6c"));
}

#[cfg(unix)]
#[test]
fn the_osc_7501_query_is_answered_once_while_a_controller_is_attached() {
    let f = fixture("detect-controller");
    // The controller attaches during the pause; the query comes after it. (xterm.js is not
    // there, so the DA1 gets no answer and only the 7501 reply arrives.)
    let id = f.run(&format!(
        "stty raw -echo; sleep 1; printf '\\033]7501;?\\033\\\\\\033[c'; head -c {} > det.txt",
        DETECT.len()
    ));
    let _controller = f.attach(&id, AttachMode::Control);
    wait_for_file(&f, "det.txt", DETECT);
}

#[test]
fn set_colors_rejects_a_bad_color_or_palette() {
    let f = fixture("colors-bad");
    let set = |bg: &str, palette: Option<Vec<String>>| {
        f.client.set_colors(&SetColors {
            foreground: "#ffffff".into(),
            background: bg.into(),
            cursor: None,
            palette,
        })
    };
    for result in [
        set("blue", None),
        set("#12345", None),
        set("#000000", Some(vec![])),
    ] {
        match result {
            Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::InvalidParams),
            other => panic!("{other:?}"),
        }
    }
    set("#000000", Some(vec!["#010203".into(); 16])).unwrap();
}

#[cfg(windows)]
#[test]
fn a_cmd_terminal_streams_takes_input_and_detaches_on_close() {
    let f = fixture("cmd");
    let id = f.create(&["cmd.exe", "/d", "/k", "echo marker-before"]);
    wait_for_snapshot(&f, &id, "marker-before");
    let mut a = f.attach(&id, AttachMode::Control);
    let mut writer = a.writer().unwrap();
    // Named pipes have no read timeout: the reader runs on a thread, the test waits with one.
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut out = Vec::new();
        read_until(&mut a, &mut out, |_, out| contains(out, "111105"));
        tx.send("output").unwrap();
        while a.next_record().is_ok() {}
        tx.send("ended").unwrap();
    });
    writer.input("set /a 12345*9\r").unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(20)), Ok("output"));
    writer.close();
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok("ended"));
}
