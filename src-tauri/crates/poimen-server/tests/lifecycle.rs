//! The server end to end: a real socket, a real shell in a temp dir, the real client.
//!
//! The shell is `sh` on Unix and `cmd.exe` on Windows. Unix-only on purpose: the directory mode
//! and symlink checks (Windows has no modes; the pipe's DACL protects the server there).

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::protocol::{AgentStatus, ErrorCode, Event, TerminalCreate, TerminalStatus};
use poimen_client::{Client, ClientError};
use poimen_server::{Config, PtyHost, Server, StartError};

struct Env {
    dir: ServerDir,
}

impl Env {
    fn new(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-it-{name}-"));
        std::fs::create_dir_all(dir.join("work")).unwrap();
        Self { dir }
    }

    fn config(&self) -> Config {
        Config {
            socket: self.dir.join("run").join("server.sock"),
            state_file: self.dir.join("state").join("server.json"),
            history_dir: self
                .dir
                .join("state")
                .join("server.json")
                .with_file_name("history"),
            scrollback: 1000,
            home: None,
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        }
    }

    fn work(&self) -> String {
        let work = self.dir.join("work");
        // /tmp may be a symlink (macOS); the shell reports the resolved path. Windows: no
        // canonicalize, its `\\?\` form is not a working directory cmd.exe accepts.
        if cfg!(windows) {
            work.display().to_string()
        } else {
            work.canonicalize().unwrap().display().to_string()
        }
    }
}

fn start(dir: &ServerDir, config: &Config) -> Client {
    let server = ServerDir::bind_after_restart(config);
    dir.serve(server);
    Client::new(&config.socket)
}

fn events(client: &Client) -> Receiver<Event> {
    let stream = client.subscribe().unwrap();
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

fn wait_for_file(path: &Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(text) = std::fs::read_to_string(path)
            && text.ends_with('\n')
        {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "{} never appeared",
            path.display()
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// The platform's shell: `sh`, on Windows `cmd.exe`.
fn sh(space_id: &str) -> TerminalCreate {
    let shell = if cfg!(windows) { "cmd.exe" } else { "sh" };
    TerminalCreate {
        space_id: space_id.into(),
        command: Some(vec![shell.into()]),
        ..Default::default()
    }
}

/// Enter in the terminal: a carriage return through ConPTY, a newline for `sh`.
const ENTER: &str = if cfg!(windows) { "\r" } else { "\n" };

#[test]
fn shutdown_ends_the_terminals_removes_the_socket_and_runs_the_hook() {
    let env = Env::new("shutdown");
    let config = env.config();
    let server = Server::bind(config.clone()).unwrap();
    let (done_tx, done_rx) = mpsc::channel();
    // The hook stands in for the process exit of the binary; the test process must live on.
    server.on_shutdown(move || done_tx.send(()).unwrap());
    env.dir.serve(server);
    let client = Client::new(&config.socket);

    let space = client.create_space("s", &env.work()).unwrap();
    let terminal = client.create_terminal(&sh(&space.id)).unwrap();
    assert_eq!(client.list_terminals(None).unwrap().len(), 1);
    let events = events(&client);

    client.shutdown().unwrap();

    done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    wait_for_event(
        &events,
        |e| matches!(e, Event::TerminalClosed { terminal_id, .. } if *terminal_id == terminal.id),
    );
    #[cfg(unix)]
    assert!(!config.socket.exists());
}

#[test]
fn a_second_shutdown_while_the_first_waits_only_answers() {
    let env = Env::new("shutdown-twice");
    let config = env.config();
    let server = Server::bind(config.clone()).unwrap();
    let (done_tx, done_rx) = mpsc::channel();
    server.on_shutdown(move || done_tx.send(()).unwrap());
    env.dir.serve(server);
    let client = Client::new(&config.socket);

    // The second request arrives while the first waits for its answer to go out: it must not
    // shut down again after the first released the lock (a test guard removes the directory then).
    client.shutdown_keeping_terminals().unwrap();
    client.shutdown().unwrap();

    done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let log = std::fs::read_to_string(config.state_file.with_file_name("server.log")).unwrap();
    assert_eq!(log.matches("shutting down").count(), 1, "{log}");
}

#[test]
fn ping_reports_the_protocol_version() {
    let env = Env::new("ping");
    let client = start(&env.dir, &env.config());
    let ping = client.ping().unwrap();
    assert_eq!(ping.protocol, 19);
    assert_eq!(ping.pid, std::process::id());
}

#[test]
fn a_second_server_on_the_same_socket_is_refused() {
    let env = Env::new("single");
    let config = env.config();
    start(&env.dir, &config);
    assert!(matches!(
        Server::bind(config),
        Err(StartError::AlreadyRunning(_))
    ));
}

/// #2295: another socket path (another `TMPDIR` or `XDG_RUNTIME_DIR`) with the same state.
#[test]
fn a_second_server_on_another_socket_with_the_same_state_is_refused() {
    let env = Env::new("st");
    let config = env.config();
    let client = start(&env.dir, &config);
    let space = client.create_space("work", &env.work()).unwrap();
    let terminal = client.create_terminal(&sh(&space.id)).unwrap();

    let other = Config {
        socket: env.dir.join("run2").join("server.sock"),
        ..env.config()
    };
    let err = match Server::bind(other) {
        Err(e @ StartError::StateInUse { .. }) => e.to_string(),
        Err(e) => panic!("another error: {e}"),
        Ok(_) => panic!("a second server started on the same state"),
    };
    let state_dir = config.state_file.parent().unwrap();
    // Windows locks the bytes of the lock file, so the holder's socket cannot be read there.
    let expected = if cfg!(windows) {
        format!("another poimen-server uses {}", state_dir.display())
    } else {
        format!(
            "another poimen-server uses {} (on {})",
            state_dir.display(),
            config.socket.display()
        )
    };
    assert_eq!(err, expected);
    let ids: Vec<String> = client
        .list_terminals(None)
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ids, [terminal.id]);
}

#[cfg(unix)]
#[test]
fn an_existing_open_socket_directory_is_tightened_to_0700() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new("loosedir");
    let config = env.config();
    let run = config.socket.parent().unwrap();
    std::fs::create_dir_all(run).unwrap();
    std::fs::set_permissions(run, std::fs::Permissions::from_mode(0o777)).unwrap();
    start(&env.dir, &config).ping().unwrap();
    let mode = std::fs::metadata(run).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
}

#[cfg(unix)]
#[test]
fn a_symlinked_socket_directory_is_refused() {
    let env = Env::new("linkdir");
    let config = env.config();
    std::fs::create_dir_all(env.dir.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(env.dir.join("elsewhere"), env.dir.join("run")).unwrap();
    let err = Server::bind(config).err().expect("must be refused");
    assert!(matches!(err, StartError::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied));
}

#[test]
fn a_regular_file_at_the_socket_path_is_not_removed() {
    let env = Env::new("notsock");
    let config = env.config();
    std::fs::create_dir_all(config.socket.parent().unwrap()).unwrap();
    std::fs::write(&config.socket, "precious").unwrap();
    assert!(matches!(
        Server::bind(config.clone()),
        Err(StartError::Io(_))
    ));
    assert_eq!(std::fs::read_to_string(&config.socket).unwrap(), "precious");
}

#[test]
fn a_stale_socket_file_is_replaced() {
    let env = Env::new("stale");
    let config = env.config();
    std::fs::create_dir_all(config.socket.parent().unwrap()).unwrap();
    // A socket entry nobody listens on, as left by a killed server (Unix: the socket file;
    // Windows: the marker file).
    drop(poimen_client::transport::Listener::bind(&config.socket).unwrap());
    start(&env.dir, &config).ping().unwrap();
}

#[test]
fn spaces_persist_across_restarts_and_ended_terminals_do_not_come_back() {
    let env = Env::new("persist");
    let first = env.config();
    let server = Server::bind(first.clone()).unwrap();
    let (done_tx, done_rx) = mpsc::channel();
    server.on_shutdown(move || done_tx.send(()).unwrap());
    env.dir.serve(server);
    let client = Client::new(&first.socket);
    let space = client.create_space("api", &env.work()).unwrap();
    client.create_space("docs", &env.work()).unwrap();
    client.rename_space(&space.id, "api v2").unwrap();
    client.create_terminal(&sh(&space.id)).unwrap();
    // A shutdown without `keep_terminals` ends them (a kept one is adopted, see tests/adopt.rs).
    client.shutdown().unwrap();
    done_rx.recv_timeout(Duration::from_secs(5)).unwrap();

    // A new server (another socket, same state file), as after a restart.
    let second = Config {
        socket: env.dir.join("run2").join("server.sock"),
        ..first
    };
    let client = start(&env.dir, &second);
    let spaces = client.list_spaces().unwrap();
    let names: Vec<_> = spaces.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["api v2", "docs"]);
    assert_eq!(spaces[0].cwd, env.work());
    assert!(client.list_terminals(None).unwrap().is_empty());
    // New ids do not collide with persisted ones.
    let third = client.create_space("new", &env.work()).unwrap();
    assert!(spaces.iter().all(|s| s.id != third.id));
}

#[cfg(unix)]
#[test]
fn a_real_shell_gets_its_environment_input_and_resize() {
    let env = Env::new("shell");
    let client = start(&env.dir, &env.config());
    let rx = events(&client);
    let space = client.create_space("work", &env.work()).unwrap();
    let terminal = client.create_terminal(&sh(&space.id)).unwrap();
    assert_eq!(terminal.name, "sh");
    assert_eq!(terminal.status, TerminalStatus::Running);
    assert_eq!(terminal.cwd, env.work());
    wait_for_event(&rx, |e| matches!(e, Event::TerminalCreated { .. }));

    let out = env.dir.join("work").join("env.txt");
    client
        .input(
            &terminal.id,
            "echo \"$POIMEN_TERMINAL_ID|$POIMEN_SOCKET|$PWD\" > env.txt\n",
        )
        .unwrap();
    assert_eq!(
        wait_for_file(&out).trim_end(),
        format!(
            "{}|{}|{}",
            terminal.id,
            env.config().socket.display(),
            env.work()
        )
    );

    client.resize(&terminal.id, 100, 30).unwrap();
    client
        .input(&terminal.id, "stty size > size.txt\n")
        .unwrap();
    assert_eq!(
        wait_for_file(&env.dir.join("work").join("size.txt")).trim(),
        "30 100"
    );
    let listed = client.list_terminals(Some(&space.id)).unwrap();
    assert_eq!((listed[0].cols, listed[0].rows), (100, 30));
}

#[cfg(unix)]
#[test]
fn a_terminal_gets_the_requested_env_but_cannot_override_poimens_variables() {
    let env = Env::new("extra-env");
    let client = start(&env.dir, &env.config());
    let space = client.create_space("work", &env.work()).unwrap();
    let terminal = client
        .create_terminal(&TerminalCreate {
            env: std::collections::BTreeMap::from([
                ("CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN".into(), "1".into()),
                ("POIMEN_TERMINAL_ID".into(), "forged".into()),
            ]),
            ..sh(&space.id)
        })
        .unwrap();
    client
        .input(
            &terminal.id,
            "echo \"$CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN|$POIMEN_TERMINAL_ID\" > env2.txt\n",
        )
        .unwrap();
    assert_eq!(
        wait_for_file(&env.dir.join("work").join("env2.txt")).trim_end(),
        format!("1|{}", terminal.id)
    );
}

#[cfg(windows)]
#[test]
fn a_real_cmd_gets_its_environment_input_and_resize() {
    let env = Env::new("cmd");
    let client = start(&env.dir, &env.config());
    let space = client.create_space("work", &env.work()).unwrap();
    let terminal = client.create_terminal(&sh(&space.id)).unwrap();
    assert_eq!(terminal.name, "cmd");
    assert_eq!(terminal.status, TerminalStatus::Running);
    assert_eq!(terminal.cwd, env.work());

    let out = env.dir.join("work").join("env.txt");
    client
        .input(
            &terminal.id,
            "echo %POIMEN_TERMINAL_ID%^|%POIMEN_SOCKET%^|%CD%> env.txt\r",
        )
        .unwrap();
    assert_eq!(
        wait_for_file(&out).trim_end(),
        format!(
            "{}|{}|{}",
            terminal.id,
            env.config().socket.display(),
            env.work()
        )
    );

    client.resize(&terminal.id, 100, 30).unwrap();
    let listed = client.list_terminals(Some(&space.id)).unwrap();
    assert_eq!((listed[0].cols, listed[0].rows), (100, 30));
}

#[test]
fn a_terminal_keeps_the_arguments_it_was_created_with() {
    let env = Env::new("args");
    let client = start(&env.dir, &env.config());
    let space = client.create_space("work", &env.work()).unwrap();
    let shell = if cfg!(windows) { "cmd.exe" } else { "sh" };
    let with_args = TerminalCreate {
        command: Some(vec![shell.into(), "-x".into(), "--foo".into()]),
        ..sh(&space.id)
    };
    let created = client.create_terminal(&with_args).unwrap();
    assert_eq!(created.program.as_deref(), Some(shell));
    assert_eq!(created.args, vec!["-x", "--foo"]);
    let listed = client.list_terminals(None).unwrap();
    assert_eq!(listed[0].args, vec!["-x", "--foo"]);
    let bare = client.create_terminal(&sh(&space.id)).unwrap();
    assert!(bare.args.is_empty());
}

#[test]
fn exit_close_and_rename_are_reported() {
    let env = Env::new("exit");
    let client = start(&env.dir, &env.config());
    let rx = events(&client);
    let space = client.create_space("work", &env.work()).unwrap();
    let terminal = client.create_terminal(&sh(&space.id)).unwrap();

    let renamed = client.rename_terminal(&terminal.id, "build").unwrap();
    assert_eq!(renamed.name, "build");
    wait_for_event(&rx, |e| matches!(e, Event::TerminalRenamed { .. }));

    client
        .input(&terminal.id, &format!("exit 3{ENTER}"))
        .unwrap();
    let exited = wait_for_event(&rx, |e| matches!(e, Event::TerminalExited { .. }));
    assert_eq!(
        exited,
        Event::TerminalExited {
            terminal_id: terminal.id.clone(),
            exit_code: Some(3)
        }
    );
    let listed = client.list_terminals(None).unwrap();
    assert_eq!(listed[0].status, TerminalStatus::Exited);
    assert_eq!(listed[0].exit_code, Some(3));
    match client.input(&terminal.id, "x") {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::Exited),
        other => panic!("{other:?}"),
    }

    client.close_terminal(&terminal.id).unwrap();
    wait_for_event(&rx, |e| matches!(e, Event::TerminalClosed { .. }));
    assert!(client.list_terminals(None).unwrap().is_empty());
}

#[test]
fn closing_a_terminal_kills_its_shell_and_closing_a_space_closes_its_terminals() {
    let env = Env::new("close");
    let client = start(&env.dir, &env.config());
    let rx = events(&client);
    let space = client.create_space("work", &env.work()).unwrap();
    let other = client.create_space("other", &env.work()).unwrap();
    client.create_terminal(&sh(&space.id)).unwrap();
    client.create_terminal(&sh(&space.id)).unwrap();
    let kept = client.create_terminal(&sh(&other.id)).unwrap();

    client.close_space(&space.id).unwrap();
    wait_for_event(&rx, |e| matches!(e, Event::SpaceClosed { .. }));
    let left = client.list_terminals(None).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, kept.id);
    assert_eq!(client.list_spaces().unwrap().len(), 1);
}

fn code<T>(r: Result<T, ClientError>) -> ErrorCode {
    match r {
        Err(ClientError::Server { code, .. }) => code,
        Ok(_) => panic!("expected an error"),
        Err(other) => panic!("{other:?}"),
    }
}

#[test]
fn errors_are_typed() {
    let env = Env::new("errors");
    let client = start(&env.dir, &env.config());
    let space = client.create_space("work", &env.work()).unwrap();

    assert_eq!(code(client.close_space("nope")), ErrorCode::NotFound);
    assert_eq!(code(client.close_terminal("nope")), ErrorCode::NotFound);
    assert_eq!(
        code(client.create_terminal(&sh("nope"))),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(client.create_space("  ", "/x")),
        ErrorCode::InvalidParams
    );
    assert_eq!(code(client.resize("t1", 0, 5)), ErrorCode::InvalidParams);
    assert_eq!(
        code(client.request("nope.nope", serde_json::Value::Null)),
        ErrorCode::UnknownMethod
    );
    assert_eq!(
        code(client.request("space.rename", serde_json::json!({"space_id": 5}))),
        ErrorCode::InvalidParams
    );
    let bad = TerminalCreate {
        command: Some(vec!["/definitely/not/a/program".into()]),
        ..sh(&space.id)
    };
    assert_eq!(code(client.create_terminal(&bad)), ErrorCode::SpawnFailed);
    let empty = TerminalCreate {
        command: Some(vec![]),
        ..sh(&space.id)
    };
    assert_eq!(
        code(client.create_terminal(&empty)),
        ErrorCode::InvalidParams
    );
}

#[test]
fn a_bad_line_gets_an_error_and_the_connection_survives() {
    use std::io::{BufRead, BufReader, Write};
    let env = Env::new("raw");
    let config = env.config();
    start(&env.dir, &config);
    let mut stream = poimen_client::transport::Conn::connect(&config.socket).unwrap();
    stream
        .write_all(b"garbage\n{\"id\":\"9\",\"method\":\"ping\"}\n")
        .unwrap();
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    assert!(first.contains("parse_error"), "{first}");
    let mut second = String::new();
    reader.read_line(&mut second).unwrap();
    assert!(
        second.contains(r#""id":"9""#) && second.contains("protocol"),
        "{second}"
    );
}

fn report(id: &str, seq: u64, status: AgentStatus, session: Option<&str>) -> serde_json::Value {
    serde_json::json!({"terminal_id": id, "seq": seq, "status": status, "agent": "claude", "session_id": session})
}

#[test]
fn agent_reports_update_the_terminal_emit_an_event_and_stale_ones_are_dropped() {
    let env = Env::new("agent");
    let client = start(&env.dir, &env.config());
    let space = client.create_space("api", &env.work()).unwrap();
    let term = client.create_terminal(&sh(&space.id)).unwrap();
    let rx = events(&client);
    let send = |seq, status, session| {
        client
            .request(
                "terminal.report_agent",
                report(&term.id, seq, status, session),
            )
            .unwrap()
    };
    let agent = || client.list_terminals(None).unwrap()[0].agent.clone();

    assert_eq!(send(10, AgentStatus::Working, Some("s1"))["accepted"], true);
    let event = wait_for_event(&rx, |e| matches!(e, Event::AgentStatusChanged { .. }));
    assert_eq!(
        event,
        Event::AgentStatusChanged {
            terminal_id: term.id.clone(),
            status: AgentStatus::Working,
            agent: Some("claude".into()),
            session_id: Some("s1".into()),
            message: None,
            message_at: None,
            progress: None,
            kind: None,
            tone: None,
            title: None,
            silent_since: None,
        }
    );
    assert_eq!(agent().unwrap().status, AgentStatus::Working);

    // Stale: lower and equal seq are dropped and change nothing.
    for seq in [9, 10] {
        assert_eq!(
            send(seq, AgentStatus::Blocked, Some("s1"))["accepted"],
            false
        );
    }
    assert_eq!(agent().unwrap().status, AgentStatus::Working);

    send(11, AgentStatus::Gone, None);
    let gone = wait_for_event(&rx, |e| matches!(e, Event::AgentStatusChanged { .. }));
    assert!(matches!(
        gone,
        Event::AgentStatusChanged {
            status: AgentStatus::Gone,
            ..
        }
    ));
    assert!(agent().is_none());
}

#[test]
fn the_notification_text_is_kept_until_the_agent_works_again() {
    let env = Env::new("agent-message");
    let client = start(&env.dir, &env.config());
    let space = client.create_space("api", &env.work()).unwrap();
    let term = client.create_terminal(&sh(&space.id)).unwrap();
    let rx = events(&client);
    let send = |seq: u64, status: AgentStatus, message: Option<&str>| {
        let mut r = report(&term.id, seq, status, None);
        r["message"] = serde_json::json!(message);
        client.request("terminal.report_agent", r).unwrap();
    };
    let agent = || {
        client.list_terminals(None).unwrap()[0]
            .agent
            .clone()
            .unwrap()
    };

    send(1, AgentStatus::Blocked, Some("Allow Bash?\n\u{1b}[0m"));
    let event = wait_for_event(&rx, |e| matches!(e, Event::AgentStatusChanged { .. }));
    let Event::AgentStatusChanged {
        message,
        message_at,
        ..
    } = event
    else {
        unreachable!()
    };
    assert_eq!(message.as_deref(), Some("Allow Bash? [0m"));
    assert!(message_at.is_some());
    assert_eq!(agent().message.as_deref(), Some("Allow Bash? [0m"));

    // A report without text keeps it; `working` clears it.
    send(2, AgentStatus::Done, None);
    assert_eq!(agent().message.as_deref(), Some("Allow Bash? [0m"));
    send(3, AgentStatus::Working, None);
    let cleared = agent();
    assert_eq!((cleared.message, cleared.message_at), (None, None));
}

#[test]
fn reporting_an_unknown_terminal_is_not_found() {
    let env = Env::new("agent-missing");
    let client = start(&env.dir, &env.config());
    let err = client
        .request(
            "terminal.report_agent",
            report("t99", 1, AgentStatus::Idle, None),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        ClientError::Server {
            code: ErrorCode::NotFound,
            ..
        }
    ));
}

fn server_log(config: &Config) -> String {
    std::fs::read_to_string(config.state_file.with_file_name("server.log")).unwrap_or_default()
}

#[test]
fn a_damaged_state_file_leaves_a_line_in_server_log() {
    let env = Env::new("damaged");
    let config = env.config();
    std::fs::create_dir_all(config.state_file.parent().unwrap()).unwrap();
    std::fs::write(&config.state_file, "{ not json").unwrap();
    let client = start(&env.dir, &config);
    client.ping().unwrap();
    let log = server_log(&config);
    assert!(
        log.lines()
            .any(|l| l.contains(" store ") && l.contains("is damaged")),
        "{log}"
    );
}

#[test]
fn start_and_shutdown_are_logged() {
    let env = Env::new("logged");
    let config = env.config();
    let server = Server::bind(config.clone()).unwrap();
    let (done_tx, done_rx) = mpsc::channel();
    server.on_shutdown(move || done_tx.send(()).unwrap());
    env.dir.serve(server);
    let client = Client::new(&config.socket);
    client.ping().unwrap();
    let log = server_log(&config);
    let started = log.lines().find(|l| l.contains(" server started")).unwrap();
    assert!(
        started.contains(&format!("pid {}", std::process::id())),
        "{started}"
    );
    assert!(started.contains("protocol"), "{started}");
    client.shutdown().unwrap();
    done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        server_log(&config).contains(" server shutting down and ending the terminals"),
        "{}",
        server_log(&config)
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(config.state_file.with_file_name("server.log"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn a_state_file_of_a_newer_version_is_refused_and_left_unchanged() {
    let env = Env::new("newer-state");
    let config = env.config();
    std::fs::create_dir_all(config.state_file.parent().unwrap()).unwrap();
    let text = r#"{"version": 99, "spaces": []}"#;
    std::fs::write(&config.state_file, text).unwrap();
    let err = Server::bind(config.clone()).err().expect("refused");
    let message = err.to_string();
    assert!(message.contains("99") && message.contains("1"), "{message}");
    assert!(message.contains("server.json"), "{message}");
    assert_eq!(std::fs::read_to_string(&config.state_file).unwrap(), text);
    assert!(!config.socket.exists(), "no socket was bound");
    let log = std::fs::read_to_string(config.state_file.with_file_name("server.log")).unwrap();
    assert!(log.contains("refusing to start"), "{log}");
}
