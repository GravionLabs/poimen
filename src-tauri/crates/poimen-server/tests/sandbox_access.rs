//! What a sandboxed process may ask of the server (ADR 0044): the real `sandbox-run` with an `srt`
//! that restricts nothing, so only the server refuses here.
#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use poimen_client::protocol::sandbox::SandboxWish;
use poimen_client::protocol::{
    AttachMode, ErrorCode, Event, SpaceCreate, Terminal, TerminalCreate, WorktreeCreate,
    decode_bytes,
};
use poimen_client::{Client, ClientError};
use poimen_core::sandbox_runtime::PINNED_VERSION;
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};
use server_dir::ServerDir;

const LONG: Duration = Duration::from_secs(10);

struct Env {
    dir: ServerDir,
    base: PathBuf,
    config: Config,
    /// The server's own socket, as the app has it.
    user: Client,
    space: String,
}

/// A sandboxed process of a terminal: the terminal and the socket it was given.
struct Boxed {
    terminal: String,
    socket: PathBuf,
    client: Client,
}

fn write_script(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn git(dir: &Path, args: &[&str]) {
    let id = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
    let status = Command::new("git")
        .args(id)
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .status();
    assert!(status.unwrap().success(), "git {args:?}");
}

/// Makes the pipe `path` that a started command writes to.
fn pipe(path: &Path) {
    let _ = std::fs::remove_file(path);
    let made = Command::new("mkfifo").arg(path).status();
    assert!(made.unwrap().success());
}

/// What the command writes to the pipe `path`; `None` when it does not in time.
fn heard(path: &Path) -> Option<String> {
    let (tx, rx) = mpsc::channel();
    let path = path.to_owned();
    // Ends with the test process when nobody opens the pipe.
    std::thread::spawn(move || tx.send(std::fs::read_to_string(path).unwrap()));
    rx.recv_timeout(LONG).ok()
}

fn refused<T: std::fmt::Debug>(result: Result<T, ClientError>) -> String {
    match result {
        Err(ClientError::Server {
            code: ErrorCode::NotAllowed,
            message,
        }) => message,
        other => panic!("expected not_allowed, got {other:?}"),
    }
}

impl Env {
    fn new() -> Self {
        let dir = ServerDir::new("pbox-");
        let base = dir.canonicalize().unwrap();
        for name in ["repo", "other", "home", "bin", "srt", "tmp"] {
            std::fs::create_dir_all(base.join(name)).unwrap();
        }
        for repo in ["repo", "other"] {
            git(&base.join(repo), &["init", "-q", "-b", "main"]);
            git(
                &base.join(repo),
                &["commit", "-q", "--allow-empty", "-m", "a"],
            );
        }
        // Keeps the settings of each start and runs the command after `--`.
        let srt = format!(
            "#!/bin/sh\n[ \"$1\" = --version ] && echo {PINNED_VERSION} && exit\n\
             cp \"$2\" '{}'/$$.json\nwhile [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n",
            base.join("srt").display()
        );
        // Where a download is: it comes before any `srt` of this machine.
        let data = base.join("home/data/poimen/srt").join(PINNED_VERSION);
        std::fs::create_dir_all(&data).unwrap();
        write_script(&data.join("srt"), &srt);
        for name in ["bwrap", "socat", "rg"] {
            write_script(&base.join("bin").join(name), "#!/bin/sh\n");
        }
        let program = format!(
            "#!/bin/sh\nexport HOME='{0}/home' XDG_DATA_HOME='{0}/home/data' TMPDIR='{0}/tmp' \
             POIMEN_STATE_DIR='{0}/state' PATH='{0}/bin':\"$PATH\"\nexec '{1}' \"$@\"\n",
            base.display(),
            env!("CARGO_BIN_EXE_poimen-server")
        );
        write_script(&base.join("server"), &program);
        let state = base.join("state");
        let config = Config {
            socket: base.join("run/server.sock"),
            state_file: state.join("server.json"),
            history_dir: state.join("history"),
            scrollback: 1000,
            home: Some(base.join("home")),
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        };
        let user = Client::new(&config.socket);
        let mut env = Self {
            dir,
            base,
            config,
            user,
            space: String::new(),
        };
        env.serve(Server::bind(env.config.clone()).unwrap());
        let repo = env.base.join("repo").display().to_string();
        env.space = env.user.create_space("repo", &repo).unwrap().id;
        env
    }

    fn serve(&self, server: Server) {
        server.set_program(self.base.join("server").display().to_string());
        self.dir.serve(server);
    }

    fn path(&self, name: &str) -> String {
        self.base.join(name).display().to_string()
    }

    /// `sandbox-run` in a terminal of the user; its process says which socket it has and waits.
    fn boxed(&self, cwd: &str) -> Boxed {
        let said = self.base.join(cwd).join("socket");
        pipe(&said);
        let mut command = vec![self.path("server")];
        command.extend(
            [
                "sandbox-run",
                "--profile=worktree",
                "--harness=claude",
                "--",
            ]
            .map(str::to_owned),
        );
        command.extend(tells_socket());
        let terminal = self
            .user
            .create_terminal(&TerminalCreate {
                space_id: self.space.clone(),
                cwd: Some(self.path(cwd)),
                command: Some(command),
                ..Default::default()
            })
            .unwrap();
        self.of(&terminal.id, &said)
    }

    /// The text of a terminal, for the message of a failure.
    fn screen(&self, id: &str) -> String {
        let attached = self.user.attach(id, AttachMode::Observe, false);
        let snapshot = attached.map(|a| a.info.snapshot).unwrap_or_default();
        String::from_utf8_lossy(&decode_bytes(&snapshot).unwrap_or_default()).into_owned()
    }

    fn of(&self, terminal: &str, said: &Path) -> Boxed {
        let text = heard(said).unwrap_or_else(|| panic!("not started: {}", self.screen(terminal)));
        let socket = PathBuf::from(text);
        Boxed {
            terminal: terminal.to_owned(),
            client: Client::new(&socket),
            socket,
        }
    }

    fn terminal(&self, id: &str) -> Option<Terminal> {
        let all = self.user.list_terminals(None).unwrap();
        all.into_iter().find(|t| t.id == id)
    }

    fn create(&self, cwd: &str, command: &[&str]) -> TerminalCreate {
        TerminalCreate {
            space_id: self.space.clone(),
            cwd: Some(self.path(cwd)),
            command: Some(command.iter().map(|s| (*s).to_owned()).collect()),
            ..Default::default()
        }
    }

    /// The settings of all starts through `srt`.
    fn settings(&self) -> Vec<Value> {
        let files = std::fs::read_dir(self.base.join("srt")).unwrap();
        files
            .filter_map(|f| serde_json::from_slice(&std::fs::read(f.ok()?.path()).ok()?).ok())
            .collect()
    }
}

/// Writes `$POIMEN_SOCKET` to `socket` in its directory and stays.
fn tells_socket() -> Vec<String> {
    let script = r#"printf %s "$POIMEN_SOCKET" > socket; exec cat"#;
    ["sh", "-c", script].map(str::to_owned).to_vec()
}

#[test]
fn what_a_sandboxed_process_starts_runs_in_its_sandbox() {
    let env = Env::new();
    let agent = env.boxed("repo");
    assert_ne!(agent.socket, env.config.socket);
    let before = env.settings().len();

    let script = r#"printf '%s %s' "$POIMEN_SOCKET" "$MARK" > out; exec cat"#;
    let out = env.base.join("repo/out");
    pipe(&out);
    let mut start = env.create("repo", &["sh", "-c", script]);
    start.env = BTreeMap::from([("MARK".to_owned(), "a b".to_owned())]);
    start.started_by = Some("t0".into());
    let started = agent.client.create_terminal(&start).unwrap();
    let out = heard(&out).expect("the command runs");
    let (socket, mark) = out.split_once(' ').unwrap();
    assert_eq!(mark, "a b");
    assert_ne!(Path::new(socket), env.config.socket);
    assert_ne!(Path::new(socket), agent.socket, "a sandbox of its own");
    let shown = env.terminal(&started.id).unwrap();
    assert_eq!(shown.sandbox.as_deref(), Some("worktree"));
    assert_eq!(shown.program.as_deref(), Some("sh"));
    assert_eq!(shown.started_by.as_deref(), Some(agent.terminal.as_str()));
    let all = env.settings();
    assert_eq!(all.len(), before + 1);
    let repo = json!(env.path("repo"));
    for settings in &all {
        let write = settings["filesystem"]["allowWrite"].as_array().unwrap();
        assert!(write.contains(&repo), "{settings}");
    }

    // Only where the sandbox may write, whatever the path looks like.
    std::os::unix::fs::symlink(env.path("other"), env.path("repo/link")).unwrap();
    for cwd in ["other", "repo/link", "repo/../other", "home"] {
        let start = env.create(cwd, &["touch", "planted"]);
        refused(agent.client.create_terminal(&start));
        assert!(!env.base.join(cwd).join("planted").exists());
    }
}

#[test]
fn a_start_is_never_looser_than_its_caller_and_keeps_its_harness() {
    let env = Env::new();
    let agent = env.boxed("repo");
    let with = |profile: &str, harness: &str| {
        let mut start = env.create("repo", &["cat"]);
        start.sandbox = Some(SandboxWish {
            profile: profile.into(),
            harness: Some(harness.into()),
        });
        agent.client.create_terminal(&start)
    };
    for (wish, got) in [("none", "worktree"), ("offline", "offline")] {
        let id = with(wish, "claude").unwrap().id;
        assert_eq!(env.terminal(&id).unwrap().sandbox.as_deref(), Some(got));
    }
    assert!(refused(with("worktree", "codex")).contains("codex"));
}

#[test]
fn a_sandboxed_process_reaches_nothing_outside() {
    let env = Env::new();
    let agent = env.boxed("repo");
    let shell = env
        .user
        .create_terminal(&env.create("other", &["sh"]))
        .unwrap()
        .id;
    let own = &agent.terminal;

    // Neither a shell of the user nor its own terminal, where a shell reads after it.
    refused(agent.client.input(&shell, "touch typed\r"));
    refused(agent.client.input(own, "touch typed\r"));
    refused(agent.client.close_terminal(&shell));
    refused((agent.client.attach(&shell, AttachMode::Control, true)).map(drop));
    let request = |method: &str, params: Value| refused(agent.client.request(method, params));
    request("terminal.report_sandbox", json!({"terminal_id": own}));
    request("sandbox.allow", json!({"host": "evil.example.com"}));
    request("server.shutdown", json!({}));
    request(
        "tab.split",
        json!({"terminal_id": own, "direction": "right"}),
    );
    request(
        "terminal.report_agent",
        json!({"terminal_id": shell, "status": "done", "seq": 1}),
    );
    // Not even a question to the user, whose yes would not help.
    let ask = json!({
        "caller_terminal_id": own, "space_id": env.space, "action": "write_terminal",
        "terminal_id": shell, "text": "x", "timeout_ms": 1,
    });
    request("agent.confirm", ask);
    // A layout runs the commands of the project file.
    let layout = SpaceCreate::with_layout("x", env.path("repo"));
    refused(agent.client.create_space_with(&layout));
    let mut hidden = env.create("repo", &["cat"]);
    hidden.sandbox = None;
    let started = agent.client.create_terminal(&hidden).unwrap().id;
    assert!(env.terminal(&started).unwrap().sandbox.is_some());

    assert!(!env.base.join("other/typed").exists());
    assert_eq!(
        env.terminal(own).unwrap().sandbox.as_deref(),
        Some("worktree")
    );
    assert!(env.terminal(&shell).unwrap().agent.is_none());
}

#[test]
fn it_reports_reads_and_drives_what_it_started() {
    let env = Env::new();
    let agent = env.boxed("repo");
    let shell = env
        .user
        .create_terminal(&env.create("other", &["cat"]))
        .unwrap()
        .id;
    agent.client.ping().unwrap();
    assert!(agent.client.list_terminals(None).unwrap().len() >= 2);
    agent
        .client
        .attach(&shell, AttachMode::Observe, false)
        .unwrap();
    let report =
        json!({"terminal_id": agent.terminal, "agent": "claude", "status": "working", "seq": 1});
    agent
        .client
        .request("terminal.report_agent", report)
        .unwrap();
    assert!(env.terminal(&agent.terminal).unwrap().agent.is_some());

    let said = env.base.join("repo/socket");
    pipe(&said);
    let mut start = env.create("repo", &[]);
    start.command = Some(tells_socket());
    let child = agent.client.create_terminal(&start).unwrap().id;
    let child = env.of(&child, &said);
    agent.client.input(&child.terminal, "hello\r").unwrap();
    let mut start = env.create("repo", &["cat"]);
    start.name = Some("below".into());
    let below = child.client.create_terminal(&start).unwrap().id;
    // Down the chain, never up.
    agent.client.input(&below, "hello\r").unwrap();
    refused(child.client.input(&agent.terminal, "hello\r"));
    agent.client.close_terminal(&child.terminal).unwrap();
    assert!(env.terminal(&child.terminal).is_none());
}

#[test]
fn a_worktree_made_for_it_is_open_to_its_agents_and_others_are_not() {
    let env = Env::new();
    git(
        &env.base.join("repo"),
        &["worktree", "add", "-q", "-b", "lead", "../lead"],
    );
    git(
        &env.base.join("repo"),
        &["worktree", "add", "-q", "-b", "mine", ".worktrees/mine"],
    );
    let repo = env.base.join("repo");
    git(&repo, &["branch", "release/next"]);
    git(&repo, &["clone", "-q", "--bare", ".", "../origin.git"]);
    git(&repo, &["remote", "add", "origin", &env.path("origin.git")]);
    let agent = env.boxed("lead");
    let make = |repo: &str, branch: &str| {
        agent.client.worktree_create(&WorktreeCreate {
            repo_dir: env.path(repo),
            branch: Some(branch.to_owned()),
            ..Default::default()
        })
    };
    let made = make("repo", "worker").unwrap();
    assert!(made.created);
    let mut start = env.create("lead", &[]);
    start.command = Some(tells_socket());
    start.cwd = Some(made.path.clone());
    let said = Path::new(&made.path).join("socket");
    pipe(&said);
    let worker = agent.client.create_terminal(&start).unwrap().id;
    env.of(&worker, &said);
    let writes = |s: &Value, dir: &str| {
        let write = s["filesystem"]["allowWrite"].as_array().unwrap();
        write.contains(&json!(dir))
    };
    let lead = env.path("lead");
    let mut all = env.settings().into_iter();
    assert!(all.any(|s| writes(&s, &made.path) && !writes(&s, &lead)));

    // An existing one is the user's, and so is another repository.
    let mine = make("repo", "mine").unwrap();
    assert!(!mine.created);
    start.cwd = Some(mine.path);
    refused(agent.client.create_terminal(&start));
    refused(make("other", "worker"));

    let space = |cwd: &str| {
        let made = agent
            .client
            .create_space_with(&SpaceCreate::empty("w", cwd))?;
        Ok::<_, ClientError>(serde_json::to_value(made).unwrap())
    };
    refused(space(&env.path("other")));
    let made = space(&made.path).unwrap();
    let id = made["space"]["id"].as_str().unwrap();
    agent.client.close_space(id).unwrap();
    refused(agent.client.close_space(&env.space));
}

#[test]
fn the_socket_lives_as_long_as_the_sandbox_also_over_a_restart() {
    let env = Env::new();
    let agent = env.boxed("repo");
    let mut started = env.create("repo", &["cat"]);
    started.name = Some("kept".into());
    let started = agent.client.create_terminal(&started).unwrap().id;
    let stale = env.config.socket.with_file_name("box").join("old");
    std::fs::create_dir_all(&stale).unwrap();

    env.user.shutdown_keeping_terminals().unwrap();
    env.serve(ServerDir::bind_after_restart(&env.config));
    assert!(!stale.exists());
    agent.client.input(&started, "hello\r").unwrap();
    refused(agent.client.input(&agent.terminal, "x"));

    let (tx, events) = mpsc::channel();
    let stream = env.user.subscribe().unwrap();
    std::thread::spawn(move || stream.flatten().all(|e| tx.send(e).is_ok()));
    // `cat` ends, `sandbox-run` reports it.
    env.user.input(&agent.terminal, "\u{4}").unwrap();
    let ended = |e: &Event| matches!(e, Event::TerminalSandboxChanged { profile: None, .. });
    while !ended(&events.recv_timeout(LONG).expect("the end of the sandbox")) {}
    assert!(!agent.socket.exists());
    assert!(agent.client.ping().is_err());
}

#[test]
fn it_collects_the_outputs_of_its_one_run_and_decides_none() {
    let env = Env::new();
    let agent = env.boxed("repo");
    let ask = |method: &str, params| agent.client.request(method, params);
    let run = |id: &str, terminal: &str, dir: &str| {
        json!({"run": id, "terminal_id": terminal, "workflow": "w.md", "repository": "o/r",
            "declared": [], "unsupported": [], "items": [], "triggered": false,
            "dir": env.base.join(dir)})
    };
    let start = "scripts.safe_outputs_start";
    refused(ask(start, run("r0", "t999", "repo")));
    refused(ask(start, run("r0", &agent.terminal, "other")));
    env.user
        .request(start, run("theirs", "t999", "other"))
        .unwrap();
    refused(ask("scripts.safe_outputs_list", json!({"run": "theirs"})));
    ask(start, run("r1", &agent.terminal, "repo")).unwrap();
    let listed = ask("scripts.safe_outputs_list", json!({"run": "r1"})).unwrap();
    assert_eq!(listed[0]["run"], "r1");
    refused(ask("scripts.safe_outputs_list", json!({})));
    refused(ask(
        "scripts.safe_output_add",
        json!({"run": "theirs", "tool": "x", "arguments": {}}),
    ));
    refused(ask(start, run("r2", &agent.terminal, "repo")));
    refused(ask(
        "scripts.safe_output_resolve",
        json!({"run": "r1", "item": "1"}),
    ));
}

/// An agent in the main checkout writes the folder its worktrees go to.
#[test]
fn a_worktree_made_for_it_never_lands_behind_a_link_of_its_own() {
    let env = Env::new();
    let repo = env.base.join("repo");
    git(&repo, &["branch", "release/next"]);
    git(&repo, &["clone", "-q", "--bare", ".", "../origin.git"]);
    git(&repo, &["remote", "add", "origin", &env.path("origin.git")]);
    let agent = env.boxed("repo");
    let make = |branch: &str| {
        agent.client.worktree_create(&WorktreeCreate {
            repo_dir: env.path("repo"),
            branch: Some(branch.to_owned()),
            ..Default::default()
        })
    };
    let folder = repo.join(".worktrees");
    std::os::unix::fs::symlink(env.base.join("other"), &folder).unwrap();
    let why = make("x").unwrap_err().to_string();
    assert!(why.contains("is a link a sandboxed agent"), "{why}");
    assert!(!env.base.join("other/x").exists());
    std::fs::remove_file(&folder).unwrap();
    let made = make("x").unwrap();
    // Known as the agent's before anything starts there.
    let roots = poimen_core::sandbox_roots::load_from(&env.base.join("state/sandbox")).unwrap();
    assert!(roots.write.contains(&PathBuf::from(made.path)));
}
