//! `poimen-server stdio` as OpenSSH for Windows runs it (ADR 0035): the command of a PowerShell,
//! version 5.1 and 7, inside a job object that ends its processes when the session ends. The real
//! binary on a pipe in a temp directory, never the user's server.

#![cfg(windows)]
#![allow(clippy::disallowed_methods)] // Test processes of a test run: no GUI app, no window to hide.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use serde_json::{Value, json};

/// Starting PowerShell, compiling the job functions and starting the server takes seconds in CI.
const WAIT: Duration = Duration::from_secs(60);

/// Puts the PowerShell into a job with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` and `BREAKAWAY_OK`
/// (`LimitFlags`, 0x2800, is at offset 16 of the 144 bytes of the extended limits): the end of this
/// PowerShell closes the only handle of the job, as the end of an ssh session does.
const JOB: &str = r#"
$j = Add-Type -PassThru -Namespace Poimen -Name Job -MemberDefinition @'
[DllImport("kernel32.dll")] public static extern IntPtr CreateJobObjectW(IntPtr a, IntPtr n);
[DllImport("kernel32.dll")] public static extern bool SetInformationJobObject(IntPtr j, int c, byte[] i, uint l);
[DllImport("kernel32.dll")] public static extern bool AssignProcessToJobObject(IntPtr j, IntPtr p);
'@
$job = $j::CreateJobObjectW([IntPtr]::Zero, [IntPtr]::Zero)
$limits = New-Object byte[] 144
$limits[17] = 0x28
if (-not $j::SetInformationJobObject($job, 9, $limits, 144)) { exit 90 }
if (-not $j::AssignProcessToJobObject($job, [Diagnostics.Process]::GetCurrentProcess().Handle)) { exit 91 }
"#;

/// A session: the shell with the bridge in it. Ending or dropping it ends the shell, and so its job.
struct Session {
    shell: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
}

impl Session {
    fn start(shell: &str, dir: &ServerDir, socket: &std::path::Path) -> Self {
        let server = env!("CARGO_BIN_EXE_poimen-server");
        let mut shell = Command::new(shell)
            .args(["-NoProfile", "-Command"])
            // The server's files stay in the test directory; the shell itself keeps its own.
            .arg(format!(
                "{JOB}$env:LOCALAPPDATA = $env:USERPROFILE = '{}'; & '{server}' stdio",
                dir.join("local").display()
            ))
            .env("POIMEN_SOCKET", socket)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the shell");
        let stdin = shell.stdin.take().unwrap();
        let stdout = shell.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        // `lines` disconnects at the end of file.
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
                if tx.send(std::mem::take(&mut line)).is_err() {
                    return;
                }
            }
        });
        Self {
            shell,
            stdin,
            lines,
        }
    }

    /// Sends `request` and reads the line that answers it.
    fn ask(&mut self, request: &Value) -> (String, Value) {
        writeln!(self.stdin, "{request}").unwrap();
        self.stdin.flush().unwrap();
        let line = self.lines.recv_timeout(WAIT).expect("no answer");
        let value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line:?}"));
        (line, value)
    }

    fn end(&mut self) {
        let _ = self.shell.kill();
        let _ = self.shell.wait();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.end();
    }
}

/// The bytes pass unchanged, the connection stays, and the server outlives the session, whose output
/// ends with the bridge: sshd closes the connection then, and the app reconnects.
fn bridge_through(shell: &str) {
    let dir = ServerDir::new("poimen-ssh-");
    std::fs::create_dir_all(dir.join("local")).unwrap();
    std::fs::create_dir_all(dir.join("run")).unwrap();
    let socket = dir.join("run").join("server.sock");
    dir.watch(&socket);
    let mut session = Session::start(shell, &dir, &socket);

    // A quiet connection: the shell must not read what is meant for the bridge.
    let (line, pong) = session.ask(&json!({"id": "é ✓", "method": "ping"}));
    assert_eq!(pong["id"], "é ✓");
    assert_eq!(
        pong["result"]["protocol"],
        poimen_protocol::PROTOCOL_VERSION
    );
    assert!(
        line.ends_with('\n') && !line.ends_with("\r\n"),
        "{line:?} was reframed"
    );
    for n in 0..20 {
        let (_, pong) = session.ask(&json!({"id": n.to_string(), "method": "ping"}));
        assert_eq!(pong["id"], n.to_string());
    }

    // A directory of the machine comes back as it was sent.
    let cwd = dir.join("Jörg O'Neil").join("Source").join("app");
    std::fs::create_dir_all(&cwd).unwrap();
    let cwd = cwd.to_str().unwrap();
    let (_, created) = session.ask(&json!({
        "id": "s", "method": "space.create", "params": {"name": "w", "cwd": cwd}
    }));
    assert_eq!(created["result"]["space"]["cwd"], cwd, "{created}");

    // The subscription shows when the bridge is gone: the job has ended its processes by then.
    session.ask(&json!({
        "id": "e", "method": "events.subscribe", "params": {"client": {"kind": "app", "pid": 1}}
    }));
    let client = Client::new(&socket);
    let before = client.ping().unwrap();
    assert_eq!(before.clients.len(), 1, "{before:?}");
    session.end();
    let deadline = Instant::now() + WAIT;
    loop {
        let now = client.ping().expect("the server ended with the session");
        assert_eq!(now.pid, before.pid);
        if now.clients.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "the bridge outlived its session");
        thread::yield_now();
    }
    // Events the subscription got before the end come first.
    let end = loop {
        if let Err(end) = session.lines.recv_timeout(WAIT) {
            break end;
        }
    };
    assert_eq!(
        end,
        RecvTimeoutError::Disconnected,
        "the server holds the output of the session that started it"
    );
    // The end of file came while the server still runs.
    assert_eq!(client.ping().unwrap().pid, before.pid);
    assert_eq!(client.list_spaces().unwrap()[0].cwd, cwd);
}

#[test]
fn windows_powershell_bridges_and_the_server_outlives_the_session() {
    bridge_through("powershell.exe");
}

#[test]
fn powershell_7_bridges_and_the_server_outlives_the_session() {
    bridge_through("pwsh.exe");
}
