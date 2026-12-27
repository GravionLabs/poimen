//! `poimen wait`, `read` and `close` against an in-process poimen-server on a temporary socket
//! (never the user's server), directly and over a `--machine` bridge. Unix-only: the terminals run
//! POSIX shell scripts.
#![cfg(unix)]

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::pipe::{Connector, Pipe};
use poimen_client::protocol::{AgentStatus, TerminalCreate};
use poimen_console::cli::{self, Command, Request, WaitArgs};
use poimen_console::{commands, wait};
use poimen_server::{Config, Server};
use serde_json::{Value, json};

use crate::machine::Bridge;
use crate::server_dir::ServerDir;

struct Fixture {
    _dir: ServerDir,
    client: Client,
    space: String,
}

/// The fixture; with `machine` its client goes through the stdio bridge, as with `--machine`.
fn fixture(name: &str, machine: bool) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-wait-{name}-"));
    std::fs::create_dir_all(dir.join("work")).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: crate::server_dir::pty_host(&dir),
    };
    let server = Server::bind(config.clone()).unwrap();
    dir.serve(server);
    let client = if machine {
        let socket = config.socket.clone();
        Client::with_connector("ssh:box", Arc::new(Bridge { socket }))
    } else {
        Client::new(&config.socket)
    };
    let work = dir.join("work").canonicalize().unwrap();
    let space = client
        .create_space("work", &work.display().to_string())
        .unwrap()
        .id;
    Fixture {
        _dir: dir,
        client,
        space,
    }
}

impl Fixture {
    fn terminal(&self, script: &str) -> String {
        self.client
            .create_terminal(&TerminalCreate {
                space_id: self.space.clone(),
                name: Some("shell".into()),
                command: Some(vec!["sh".into(), "-c".into(), script.into()]),
                ..Default::default()
            })
            .unwrap()
            .id
    }

    fn report(&self, terminal: &str, seq: u64, status: AgentStatus, message: Option<&str>) {
        report(&self.client, terminal, seq, status, message);
    }

    fn listed(&self, terminal: &str) -> bool {
        let all = self.client.list_terminals(None).unwrap();
        all.iter().any(|t| t.id == terminal)
    }

    /// `poimen read|close` and the like: the output or the failure's message.
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let Ok(Command::Request(r)) = parse(args) else {
            panic!("not a request: {args:?}")
        };
        let mut out = Vec::new();
        commands::run(&self.client, &r, commands::PROMPT_WAIT, &mut out).map_err(|f| f.0)?;
        Ok(String::from_utf8(out).unwrap())
    }
}

fn report(client: &Client, terminal: &str, seq: u64, status: AgentStatus, message: Option<&str>) {
    client
        .request(
            "terminal.report_agent",
            json!({"terminal_id": terminal, "seq": seq, "status": status, "agent": "claude",
                "message": message}),
        )
        .unwrap();
}

fn parse(args: &[&str]) -> Result<Command, String> {
    cli::parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

/// The exit code, stdout and stderr of `poimen wait <args>`.
fn waited(client: &Client, args: &[&str]) -> (u8, String, String) {
    let mut all = vec!["wait"];
    all.extend(args);
    let Ok(Command::Wait(a)) = parse(&all) else {
        panic!("not a wait: {args:?}")
    };
    waited_args(client, &a)
}

fn waited_args(client: &Client, a: &WaitArgs) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = wait::run(client, a, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

/// Counts the connections of a client, to act once a wait is under way.
struct Counting {
    bridge: Bridge,
    connects: Arc<AtomicUsize>,
    seen: mpsc::Sender<usize>,
}

impl Connector for Counting {
    fn connect(&self) -> io::Result<Pipe> {
        let pipe = self.bridge.connect();
        let n = self.connects.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.seen.send(n);
        pipe
    }
}

/// Runs `poimen wait` on `terminals` and calls `act` once every one of them is watched: the list
/// of all, a look at each (subscribe and list), then a watch of each (subscribe and list).
fn wait_then(name: &str, terminals: usize, act: fn(&Fixture, &[String])) -> (u8, String, String) {
    let f = fixture(name, false);
    let ids: Vec<String> = (0..terminals)
        .map(|_| f.terminal("read x; exit 3"))
        .collect();
    for id in &ids {
        f.report(id, 1, AgentStatus::Working, None);
    }
    let (tx, rx) = mpsc::channel();
    let counting = Client::with_connector(
        "ssh:box",
        Arc::new(Counting {
            bridge: Bridge {
                socket: f._dir.join("run").join("server.sock"),
            },
            connects: Arc::default(),
            seen: tx,
        }),
    );
    let args = WaitArgs {
        terminals: ids.clone(),
        timeout: Some(30),
        json: false,
    };
    let waiter = thread::spawn(move || waited_args(&counting, &args));
    let under_way = 1 + 4 * terminals;
    while rx
        .recv_timeout(Duration::from_secs(20))
        .expect("the wait does not watch")
        < under_way
    {}
    act(&f, &ids);
    let (code, out, err) = waiter.join().unwrap();
    // The ids are the server's: written out as `first`, `second`.
    let mut out = out.replace(&ids[0], "first");
    if let Some(second) = ids.get(1) {
        out = out.replace(second, "second");
    }
    (code, out, err)
}

#[test]
fn wait_says_done_error_and_blocked_with_their_exit_codes() {
    let f = fixture("states", false);
    let t = f.terminal("sleep 30");
    f.report(&t, 1, AgentStatus::Done, None);
    assert_eq!(
        waited(&f.client, &[&t]),
        (0, format!("{t}  done\n"), String::new())
    );
    f.report(&t, 2, AgentStatus::Error, None);
    assert_eq!(
        waited(&f.client, &[&t]),
        (4, format!("{t}  error\n"), String::new())
    );
    f.report(&t, 3, AgentStatus::Blocked, Some("Allow\u{1b}[2J rm?"));
    assert_eq!(
        waited(&f.client, &[&t]),
        (
            7,
            format!("{t}  blocked\nmessage: Allow [2J rm?\n"),
            String::new()
        )
    );
    let (code, out, _) = waited(&f.client, &[&t, "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(code, 7);
    assert_eq!(
        v,
        json!({"terminal": t, "status": "blocked", "message": "Allow [2J rm?"})
    );
}

#[test]
fn wait_says_gone_for_an_exited_or_closed_terminal() {
    let f = fixture("gone", false);
    // A terminal closed before the wait started.
    assert_eq!(
        waited(&f.client, &["t999"]),
        (8, "t999  gone\n".into(), String::new())
    );
    let (code, out, _) = wait_then("exits", 1, |f, ids| {
        f.client.input(&ids[0], "go\r").unwrap();
    });
    assert_eq!(
        (code, out.as_str()),
        (8, "first  gone\nexit code: 3\n"),
        "exit while waiting"
    );
    let (code, out, _) = wait_then("closes", 1, |f, ids| {
        f.client.close_terminal(&ids[0]).unwrap();
    });
    assert_eq!((code, out.as_str()), (8, "first  gone\n"));
}

#[test]
fn wait_returns_at_the_first_of_several_terminals() {
    let (code, out, err) = wait_then("first", 2, |f, ids| {
        f.report(&ids[1], 2, AgentStatus::Done, None);
    });
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (0, "second  done\n", "")
    );
    // Of several that hold already, the first of the arguments.
    let f = fixture("order", false);
    let (a, b) = (f.terminal("sleep 30"), f.terminal("sleep 30"));
    f.report(&a, 1, AgentStatus::Error, None);
    f.report(&b, 1, AgentStatus::Done, None);
    assert_eq!(waited(&f.client, &[&b, &a]).1, format!("{b}  done\n"));
    assert_eq!(waited(&f.client, &[&a, &b]).1, format!("{a}  error\n"));
}

#[test]
fn wait_ends_at_the_timeout_and_keeps_a_working_agent_and_a_silent_command() {
    let f = fixture("timeout", false);
    let (agent, command) = (f.terminal("sleep 30"), f.terminal("sleep 30"));
    f.report(&agent, 1, AgentStatus::Working, None);
    for timeout in ["0", "1"] {
        let started = Instant::now();
        assert_eq!(
            waited(&f.client, &[&agent, &command, "--timeout", timeout]),
            (9, String::new(), "poimen: timed out\n".into())
        );
        assert!(started.elapsed() >= Duration::from_secs(timeout.parse().unwrap()));
    }
    let (code, out, _) = waited(&f.client, &[&agent, "--timeout", "0", "--json"]);
    assert_eq!(
        (code, out.as_str()),
        (9, "{\"status\":\"timeout\",\"terminal\":null}\n")
    );
}

#[test]
fn wait_fails_for_a_word_that_is_no_terminal_and_without_a_server() {
    let f = fixture("bad", false);
    let t = f.terminal("sleep 30");
    f.report(&t, 1, AgentStatus::Done, None);
    assert_eq!(
        waited(&f.client, &[&t, "nope"]),
        (1, String::new(), "poimen: terminal nope not found\n".into())
    );
    // A relative path that nothing creates.
    let (code, out, err) = waited(&Client::new("poimen-wait-none/x.sock"), &["t1"]);
    assert_eq!((code, out.as_str()), (5, ""));
    assert!(err.contains("not reachable"), "{err}");
}

#[test]
fn read_prints_the_end_of_the_screen() {
    let f = fixture("read", false);
    let t = f.terminal("printf 'one\\ntwo\\n\\033[31mthree\\033[0m\\n'; sleep 30");
    let end = Instant::now() + Duration::from_secs(10);
    while f.run(&["read", &t]).unwrap() != "one\ntwo\nthree\n" {
        assert!(Instant::now() < end, "timed out: the output");
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        f.run(&["read", &t, "--lines", "2"]).unwrap(),
        "two\nthree\n"
    );
    let v: Value = serde_json::from_str(&f.run(&["read", &t, "--json"]).unwrap()).unwrap();
    assert_eq!(v["text"], "one\ntwo\nthree");
    assert_eq!(v["terminal"], t.as_str());
    assert_eq!(
        f.run(&["read", "nope"]).unwrap_err(),
        "terminal nope not found"
    );
    let why = f.run(&["read", &t, "--agent"]).unwrap_err();
    assert!(why.contains("no agent with a readable transcript"), "{why}");
}

#[test]
fn close_needs_yes_only_while_an_agent_runs() {
    let f = fixture("close", false);
    let (plain, agent) = (f.terminal("sleep 30"), f.terminal("sleep 30"));
    f.report(&agent, 1, AgentStatus::Working, None);
    assert_eq!(
        f.run(&["close", &agent]).unwrap_err(),
        format!(
            "refused: terminal `shell` has a running agent (terminal {agent}); \
             use --yes to close it anyway"
        )
    );
    assert!(f.listed(&agent));
    assert_eq!(f.run(&["close", &plain]).unwrap(), "");
    assert!(!f.listed(&plain));
    f.run(&["close", &agent, "--yes"]).unwrap();
    assert!(!f.listed(&agent));
    assert_eq!(
        f.run(&["close", &agent]).unwrap_err(),
        format!("terminal {agent} not found")
    );
}

#[test]
fn wait_read_and_close_work_over_a_machine() {
    for args in [
        &["wait", "t1"][..],
        &["read", "t1", "--agent"],
        &["close", "t1", "--yes"],
    ] {
        let mut all = vec!["--machine", "box"];
        all.extend(args);
        let all: Vec<String> = all.iter().map(|s| s.to_string()).collect();
        let parsed = cli::parse_invocation(&all).unwrap();
        assert_eq!(parsed.machine.as_deref(), Some("box"));
        assert!(matches!(
            parsed.command,
            Command::Wait(_) | Command::Request(Request::Read { .. } | Request::Close { .. })
        ));
    }
    let f = fixture("machine", true);
    let t = f.terminal("echo over-there; sleep 30");
    f.report(&t, 1, AgentStatus::Done, None);
    assert_eq!(waited(&f.client, &[&t]).1, format!("{t}  done\n"));
    let end = Instant::now() + Duration::from_secs(10);
    while f.run(&["read", &t]).unwrap() != "over-there\n" {
        assert!(Instant::now() < end, "timed out: the output");
        thread::sleep(Duration::from_millis(20));
    }
    f.run(&["close", &t, "--yes"]).unwrap();
    assert!(!f.listed(&t));
}
