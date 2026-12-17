//! `agent.prompt` over `Server::serve` (#1988): what reaches the terminal, read raw from a
//! program in raw mode that writes back every byte it gets.
//!
//! Unix-only: the program is `stty raw` and `cat`. The text rules are unit tests of
//! `agent_prompt.rs`; this checks that a refusal writes nothing and an accepted prompt is the text
//! and CR.
#![cfg(unix)]

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::time::Duration;

use poimen_client::protocol::{
    AgentPromptResult, AttachMode, ErrorCode, Event, PromptRefusal, TerminalCreate, decode_bytes,
};
use poimen_client::{Attachment, Client, ClientError};
use poimen_server::{Config, PtyHost, Server};
use serde_json::json;

struct Env {
    /// Ends the server and removes the directory.
    _dir: ServerDir,
    client: Client,
    terminal: String,
}

impl Env {
    /// A terminal whose program prints `ready` once the TTY is raw, then echoes its input.
    fn new(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-prompt-{name}-"));
        std::fs::create_dir_all(dir.join("work")).unwrap();
        let config = Config {
            socket: dir.join("run").join("server.sock"),
            state_file: dir.join("state").join("server.json"),
            history_dir: dir.join("state").join("history"),
            scrollback: 1000,
            home: None,
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        };
        let server = Server::bind(config.clone()).unwrap();
        dir.serve(server);
        let client = Client::new(&config.socket);
        let work = dir.join("work").canonicalize().unwrap();
        let space = client
            .create_space("api", &work.display().to_string())
            .unwrap();
        let script = "stty raw -echo; printf 'rea''dy'; exec cat";
        let terminal = client
            .create_terminal(&TerminalCreate {
                space_id: space.id,
                command: Some(vec!["sh".into(), "-c".into(), script.into()]),
                ..Default::default()
            })
            .unwrap()
            .id;
        Self {
            _dir: dir,
            client,
            terminal,
        }
    }

    fn report(&self, seq: u64, status: &str) {
        self.client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": self.terminal, "seq": seq, "status": status}),
            )
            .unwrap();
    }

    fn prompt(&self, text: &str) -> Result<AgentPromptResult, ClientError> {
        let value = self.client.request(
            "agent.prompt",
            json!({"terminal_id": self.terminal, "text": text}),
        )?;
        Ok(serde_json::from_value(value).unwrap())
    }

    /// Returns once the clock is past the agent's last status change, so input sent next counts
    /// as after it (both are in milliseconds).
    fn after_status_change(&self) {
        let since = self
            .client
            .list_terminals(None)
            .unwrap()
            .into_iter()
            .find(|t| t.id == self.terminal)
            .and_then(|t| t.agent)
            .and_then(|a| a.status_since)
            .unwrap();
        wait_past(since);
    }

    /// An observer that has seen `ready`: every later byte of the terminal is the program's echo.
    fn observe(&self) -> Attachment {
        let mut att = self
            .client
            .attach(&self.terminal, AttachMode::Observe, false)
            .unwrap();
        att.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut screen =
            String::from_utf8_lossy(&decode_bytes(&att.info.snapshot).unwrap()).into_owned();
        while !screen.contains("ready") {
            screen.push_str(&output(&mut att));
        }
        att
    }
}

fn now_ms() -> u64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    u64::try_from(now.as_millis()).unwrap()
}

/// Returns once the clock is past `ms`: a status changed next is later than it, not in the same
/// millisecond (input at or after the change counts as typed after it).
fn wait_past(ms: u64) {
    while now_ms() <= ms {
        std::thread::yield_now();
    }
}

/// Input on the controller, read by the server once the request awaited after it returns (writes
/// of one connection are in order); returns the time by then.
fn type_in(ctl: &mut Attachment, text: &str) -> u64 {
    ctl.input(text).unwrap();
    ctl.resize(80, 24).unwrap();
    now_ms()
}

/// The next output of the terminal; other records are skipped.
fn output(att: &mut Attachment) -> String {
    loop {
        match att.next_record().expect("terminal output in time") {
            Event::TerminalOutput { data, .. } => {
                return String::from_utf8_lossy(&decode_bytes(&data).unwrap()).into_owned();
            }
            _ => continue,
        }
    }
}

fn refused(refusal: PromptRefusal) -> AgentPromptResult {
    AgentPromptResult {
        sent: false,
        refused: Some(refusal),
    }
}

fn invalid_params(result: Result<AgentPromptResult, ClientError>) -> bool {
    matches!(
        result,
        Err(ClientError::Server {
            code: ErrorCode::InvalidParams,
            ..
        })
    )
}

#[test]
fn refusals_write_nothing_and_a_prompt_arrives_as_text_and_cr() {
    let env = Env::new("write");
    let mut att = env.observe();

    assert_eq!(
        env.prompt("no-agent").unwrap(),
        refused(PromptRefusal::NoAgent)
    );
    env.report(1, "working");
    assert_eq!(
        env.prompt("working").unwrap(),
        refused(PromptRefusal::Working)
    );
    env.report(2, "blocked");
    assert_eq!(
        env.prompt("blocked").unwrap(),
        refused(PromptRefusal::Blocked)
    );
    env.report(3, "idle");
    assert!(invalid_params(env.prompt("esc\x1b[A")));
    assert!(invalid_params(env.prompt("raw\nline")));
    assert!(invalid_params(env.prompt(" !rm -rf ~")));
    assert!(invalid_params(env.prompt("/model")));

    assert_eq!(
        env.prompt("fix it").unwrap(),
        AgentPromptResult {
            sent: true,
            refused: None,
        }
    );
    // Writes are in order: had a refused prompt been written, it would come first.
    let mut echoed = String::new();
    while !echoed.contains('\r') {
        echoed.push_str(&output(&mut att));
    }
    assert_eq!(echoed, "fix it\r");
}

#[test]
fn a_prompt_for_an_unknown_terminal_is_not_found() {
    let env = Env::new("unknown");
    let result = env.client.request(
        "agent.prompt",
        json!({"terminal_id": "t-none", "text": "hi"}),
    );
    assert!(matches!(
        result,
        Err(ClientError::Server {
            code: ErrorCode::NotFound,
            ..
        })
    ));
}

#[test]
fn a_draft_in_the_input_box_refuses_the_prompt_until_the_agent_moves_on() {
    let env = Env::new("draft");
    env.report(1, "idle");
    let mut att = env.observe();
    let mut ctl = env
        .client
        .attach(&env.terminal, AttachMode::Control, false)
        .unwrap();
    let mut writer = ctl.writer().unwrap();

    writer.set_draft(true).unwrap();
    // A request awaited on the same connection: the draft before it is set.
    ctl.resize(80, 24).unwrap();
    assert_eq!(env.prompt("go").unwrap(), refused(PromptRefusal::Draft));
    writer.set_draft(false).unwrap();
    ctl.resize(80, 24).unwrap();

    // Typed after `idle`: the prompt and CR would submit `!ls` as a shell command.
    env.after_status_change();
    let typed = type_in(&mut ctl, "!ls");
    assert_eq!(env.prompt("go").unwrap(), refused(PromptRefusal::Draft));

    wait_past(typed);
    env.report(2, "working");
    env.report(3, "idle");
    // A key that is no text (up-arrow) can recall `!ls` from the history into the input box.
    env.after_status_change();
    let typed = type_in(&mut ctl, "\x1b[A");
    assert_eq!(env.prompt("go").unwrap(), refused(PromptRefusal::Draft));

    wait_past(typed);
    env.report(4, "working");
    env.report(5, "idle");
    assert_eq!(
        env.prompt("go").unwrap(),
        AgentPromptResult {
            sent: true,
            refused: None,
        }
    );
    let mut echoed = String::new();
    while !echoed.contains('\r') {
        echoed.push_str(&output(&mut att));
    }
    assert_eq!(echoed, "!ls\x1b[Ago\r");
}
