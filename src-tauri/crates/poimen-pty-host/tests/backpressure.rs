//! `poimen-pty-host` under a flood with a client that stops reading (#1882): the host stops
//! reading the PTY until the client catches up, so the client still gets every record, and
//! input, resize and kill of the terminal go on while the host waits. Scripted `sh` children
//! only (never a user session).

#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // Test processes of a test run: no GUI app, no window to hide.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::transport::Conn;
use poimen_protocol::host::{
    ClientMessage, HostMessage, HostStart, SpawnSpec, parse_host_line, to_line,
};

/// More than the host's client queue (1024 records of at most 16 KiB) and its 1 MiB ring.
const FLOOD: usize = 24 * 1024 * 1024;
/// How long the client does not read: the host's queue fills, but its write timeout (5 s) does
/// not pass.
const STALL: Duration = Duration::from_secs(2);
const WAIT: Duration = Duration::from_secs(60);

struct Host {
    _dir: ServerDir,
    endpoint: PathBuf,
    process: Child,
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// Starts the host binary with `sh -c script`; returns once it printed its `hello`.
fn start(name: &str, script: &str) -> Host {
    let dir = ServerDir::new(&format!("ph-{name}-"));
    let endpoint = dir.join("h.sock");
    let start = HostStart {
        endpoint: endpoint.clone(),
        spawn: SpawnSpec {
            argv: vec!["sh".into(), "-c".into(), script.into()],
            cwd: dir.display().to_string(),
            env: BTreeMap::new(),
            cols: 80,
            rows: 24,
        },
        orphan_timeout_ms: 60_000,
        ring_bytes: 1024 * 1024,
        exit_linger_ms: 10_000,
    };
    let mut process = Command::new(env!("CARGO_BIN_EXE_poimen-pty-host"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = process.stdin.take().unwrap();
    stdin.write_all(&to_line(&start)).unwrap();
    drop(stdin);
    let mut line = String::new();
    BufReader::new(process.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(
        matches!(parse_host_line(&line), Ok(HostMessage::Hello { .. })),
        "{line:?}"
    );
    Host {
        _dir: dir,
        endpoint,
        process,
    }
}

/// What a client read: the output bytes, the `seq`s in order, gaps, the exit.
#[derive(Default)]
struct Read {
    bytes: Vec<u8>,
    seqs: Vec<u64>,
    gaps: usize,
    child_pid: Option<u32>,
    exit: bool,
}

struct Client {
    conn: Conn,
    reader: Option<BufReader<Conn>>,
}

impl Client {
    fn attach(host: &Host) -> (Self, Read) {
        let conn = Conn::connect(&host.endpoint).unwrap();
        let mut client = Self {
            reader: Some(BufReader::new(conn.clone())),
            conn,
        };
        client.send(&ClientMessage::Attach { since: 0 });
        let read = client.read_while(|r| !String::from_utf8_lossy(&r.bytes).contains("ready"));
        (client, read)
    }

    fn send(&self, message: &ClientMessage) {
        (&self.conn).write_all(&to_line(message)).unwrap();
    }

    fn input(&self, text: &str) {
        self.send(&ClientMessage::Input {
            bytes: poimen_protocol::encode_bytes(text.as_bytes()),
        });
    }

    /// Reads while `more` holds, or to the end of the stream; on a thread, so a test never
    /// hangs on a read.
    fn read_while(&mut self, more: impl Fn(&Read) -> bool + Send + 'static) -> Read {
        let mut reader = self.reader.take().expect("a read is running");
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut read = Read::default();
            let mut line = String::new();
            while more(&read) && reader.read_line(&mut line).is_ok_and(|n| n > 0) {
                match parse_host_line(&line).unwrap() {
                    HostMessage::Output { seq, bytes } => {
                        read.seqs.push(seq);
                        read.bytes
                            .extend(poimen_protocol::decode_bytes(&bytes).unwrap());
                    }
                    HostMessage::Gap { .. } => read.gaps += 1,
                    HostMessage::Hello { child_pid, .. } => read.child_pid = child_pid,
                    HostMessage::Exit { .. } => read.exit = true,
                    _ => {}
                }
                line.clear();
            }
            let _ = tx.send((reader, read));
        });
        let (reader, read) = rx.recv_timeout(WAIT).expect("the read did not end in time");
        self.reader = Some(reader);
        read
    }
}

fn alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

/// The child floods the PTY with exactly `FLOOD` bytes (no echo, no output processing) once it
/// reads a line, then prints the next line it reads and the PTY size.
fn flood_script() -> String {
    format!(
        "stty -echo -opost; echo ready; read go; yes 0123456789abcdef | head -c {FLOOD}; \
         read x; echo; echo \"got-$x\"; stty size; echo end"
    )
}

/// #1882: before, a full queue dropped the client and the records past the ring were lost.
#[test]
fn a_client_that_stops_reading_still_gets_every_record_and_input_and_resize_go_on() {
    let host = start("flood", &flood_script());
    let (mut client, before) = Client::attach(&host);
    client.input("go\n");
    thread::sleep(STALL);
    // The host waits for this client now; input and a resize still reach the terminal.
    client.input("later\n");
    client.send(&ClientMessage::Resize {
        cols: 100,
        rows: 30,
    });
    let after = client.read_while(|r| !r.exit);

    assert!(after.exit, "the stream ended without exit");
    assert_eq!(before.gaps + after.gaps, 0);
    let seqs: Vec<u64> = before.seqs.iter().chain(&after.seqs).copied().collect();
    assert!(seqs.windows(2).all(|w| w[1] == w[0] + 1), "seqs skip");
    let mut bytes = before.bytes;
    bytes.extend(after.bytes);
    let text = String::from_utf8_lossy(&bytes);
    let start = text.find("ready\n").unwrap() + "ready\n".len();
    let flood = &bytes[start..start + FLOOD];
    let expected = b"0123456789abcdef\n".iter().copied().cycle().take(FLOOD);
    assert!(flood.iter().copied().eq(expected), "the flood is not whole");
    assert!(
        text[start + FLOOD..].ends_with("\ngot-later\n30 100\nend\n"),
        "{:?}",
        &text[start + FLOOD..]
    );
}

#[test]
fn kill_ends_the_terminal_while_the_host_waits_for_its_client() {
    let host = start("floodkill", &flood_script());
    let (client, read) = Client::attach(&host);
    let child = read.child_pid.expect("child pid");
    client.input("go\n");
    thread::sleep(STALL);
    client.send(&ClientMessage::Kill);
    let started = Instant::now();
    while alive(child) && started.elapsed() < Duration::from_secs(10) {
        thread::sleep(Duration::from_millis(50));
    }
    assert!(!alive(child), "the child outlived the kill");
}
