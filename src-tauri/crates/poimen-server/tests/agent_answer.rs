//! `agent.answer` over `Server::serve` (#1989): what reaches the terminal, read raw from a
//! program in raw mode that writes back every byte it gets.
//!
//! Unix-only: the program is `stty raw` and `cat`, and draws a dialog from a file the way Claude
//! Code draws it, as output and not as input. The mapping of Claude Code's dialogs is a unit
//! test of `claude.rs`; this checks that a refused answer writes nothing, that an accepted one is
//! the one key of its choice, and that a question takes one answer while it is open.
#![cfg(unix)]

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::time::Duration;

use poimen_client::protocol::{
    AgentAnswerResult, AgentQuestion, AnswerRefusal, AttachMode, ErrorCode, Event, TerminalCreate,
    decode_bytes,
};
use poimen_client::{Attachment, Client, ClientError};
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

struct Env {
    /// Ends the server and removes the directory.
    _dir: ServerDir,
    client: Client,
    terminal: String,
    /// The terminal's working directory: the program draws the file `draw` in it.
    work: std::path::PathBuf,
}

impl Env {
    /// A terminal whose program prints `ready` once the TTY is raw, then echoes its input and
    /// prints the file `draw` whenever it appears.
    fn new(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-answer-{name}-"));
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
        let script = "stty raw -echo; printf 'rea''dy'; \
             (while :; do if [ -f draw ]; then cat draw; rm -f draw; fi; sleep 0.02; done) & \
             exec cat"
            .to_owned();
        let terminal = client
            .create_terminal(&TerminalCreate {
                space_id: space.id,
                command: Some(vec!["sh".into(), "-c".into(), script]),
                cwd: Some(work.display().to_string()),
                ..Default::default()
            })
            .unwrap()
            .id;
        Self {
            _dir: dir,
            client,
            terminal,
            work,
        }
    }

    /// Draws `rows` on a cleared screen as the program's output, as Claude Code draws a dialog,
    /// and returns once `att` read it. The last row must be ASCII.
    fn draw(&self, att: &mut Attachment, rows: &[String]) {
        let text = format!("\x1b[2J\x1b[H{}", rows.join("\r\n"));
        let tmp = self.work.join("draw.tmp");
        std::fs::write(&tmp, text).unwrap();
        std::fs::rename(&tmp, self.work.join("draw")).unwrap();
        let last = rows.last().unwrap();
        let mut seen = String::new();
        while !seen.contains(last.as_str()) {
            seen.push_str(&output(att));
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

    fn report_question(&self, seq: u64, question: Option<Value>) {
        let mut params = json!({"terminal_id": self.terminal, "seq": seq, "status": "blocked",
                                "agent": "claude"});
        if let Some(question) = question {
            params["question"] = question;
        }
        self.client
            .request("terminal.report_agent", params)
            .unwrap();
    }

    /// The open question of the terminal's agent.
    fn question(&self) -> Option<AgentQuestion> {
        self.client
            .list_terminals(None)
            .unwrap()
            .into_iter()
            .find(|t| t.id == self.terminal)
            .and_then(|t| t.agent)
            .and_then(|a| a.question)
    }

    fn answer(&self, question: &str, choice: &str) -> Result<AgentAnswerResult, ClientError> {
        let value = self.client.request(
            "agent.answer",
            json!({"terminal_id": self.terminal, "question_id": question, "choice": choice}),
        )?;
        Ok(serde_json::from_value(value).unwrap())
    }

    /// Returns once the clock is past the question's `asked_at`, so input sent next counts as
    /// after it (both are in milliseconds).
    fn after_question(&self) {
        let asked = self.question().unwrap().asked_at;
        while now_ms() <= asked {
            std::thread::yield_now();
        }
    }

    /// A control attachment that types `data` once the clock is past the last question, so the
    /// input counts as after it.
    fn type_after(&self, data: &str) {
        tick();
        let mut ctl = self
            .client
            .attach(&self.terminal, AttachMode::Control, false)
            .unwrap();
        ctl.input(data).unwrap();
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

/// Returns once the clock (milliseconds) has moved on: what comes next is in a later one.
fn tick() {
    let start = now_ms();
    while now_ms() <= start {
        std::thread::yield_now();
    }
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

fn refused(refusal: AnswerRefusal) -> AgentAnswerResult {
    AgentAnswerResult {
        answered: false,
        refused: Some(refusal),
    }
}

const ANSWERED: AgentAnswerResult = AgentAnswerResult {
    answered: true,
    refused: None,
};

fn invalid_params(result: Result<AgentAnswerResult, ClientError>) -> bool {
    matches!(
        result,
        Err(ClientError::Server {
            code: ErrorCode::InvalidParams,
            ..
        })
    )
}

/// Claude Code's dialog of a `Bash` call (2.1.350, see `claude_dialog.rs`).
fn bash_dialog(command: &str) -> Vec<String> {
    let (rule, dash) = ("─".repeat(40), "╌".repeat(40));
    let call = format!(" {command}");
    let rows = [
        &rule,
        " Bash command",
        &dash,
        &call,
        &dash,
        " ❯ 1. Yes",
        "   2. No",
        " esc to cancel",
    ];
    rows.map(str::to_owned).to_vec()
}

/// Claude Code's dialog of [`colors`].
fn colors_dialog() -> Vec<String> {
    let rule = "─".repeat(40);
    let rows = [
        &rule,
        "  Pick a color?",
        "  ❯ 1. Red",
        "    2. /clear",
        "    3. Blue",
        "    4. Type something else",
        "  esc to cancel",
    ];
    rows.map(str::to_owned).to_vec()
}

fn colors() -> Value {
    json!({"kind": "question", "text": "Pick a color?", "choices": ["Red", "/clear", "Blue"]})
}

/// Reads the terminal until `n` bytes came back.
fn echoed(att: &mut Attachment, n: usize) -> String {
    let mut echoed = String::new();
    while echoed.len() < n {
        echoed.push_str(&output(att));
    }
    echoed
}

#[test]
fn refused_answers_write_nothing_and_an_answer_is_the_key_of_its_choice() {
    let env = Env::new("write");
    let mut att = env.observe();

    assert_eq!(
        env.answer("q-none", "Red").unwrap(),
        refused(AnswerRefusal::NoAgent)
    );
    env.draw(&mut att, &colors_dialog());
    env.report_question(1, Some(colors()));
    let question = env.question().unwrap();
    assert_eq!(question.asked.choices, ["Red", "/clear", "Blue"]);
    let id = question.id;

    assert_eq!(
        env.answer("q-other", "Red").unwrap(),
        refused(AnswerRefusal::Stale)
    );
    assert!(invalid_params(env.answer(&id, "Purple")));
    assert!(invalid_params(env.answer(&id, "red")));
    assert!(invalid_params(env.answer(&id, "Red\r")));
    assert!(invalid_params(env.answer(&id, "\u{200b}Red")));

    // The choice `/clear` is its digit: no text of a choice reaches the terminal.
    assert_eq!(env.answer(&id, "/clear").unwrap(), ANSWERED);
    assert_eq!(env.question(), None, "one answer closes the question");
    assert_eq!(
        env.answer(&id, "Red").unwrap(),
        refused(AnswerRefusal::Stale)
    );
    // Writes are in order: had a refused answer been written, it would come first.
    assert_eq!(echoed(&mut att, 1), "2");

    // A permission request: `deny` is Esc. Asked after the clock moved on from the answer, so
    // the answer is input before it.
    env.report(2, "working");
    env.draw(&mut att, &bash_dialog("ls"));
    tick();
    let permission = json!({"kind": "permission", "text": "Bash: ls",
                            "choices": ["allow once", "deny"]});
    env.report_question(3, Some(permission));
    let id = env.question().unwrap().id;
    assert!(invalid_params(env.answer(&id, "allow always")));
    assert_eq!(env.answer(&id, "deny").unwrap(), ANSWERED);
    assert_eq!(echoed(&mut att, 1), "\x1b");
}

#[test]
fn a_question_stays_while_blocked_and_clears_when_the_agent_moves_on() {
    let env = Env::new("open");
    env.report_question(1, Some(colors()));
    let first = env.question().unwrap();
    // A notification of the same wait carries no question; the same question again keeps its id.
    env.report_question(2, None);
    env.report_question(3, Some(colors()));
    assert_eq!(env.question().unwrap(), first);
    // Another question after input at the terminal is a new one: the old id is stale.
    env.type_after("1");
    let other = json!({"kind": "question", "text": "Pick a size?", "choices": ["S", "M"]});
    env.report_question(4, Some(other));
    let second = env.question().unwrap();
    assert_ne!(second.id, first.id);
    assert_eq!(
        env.answer(&first.id, "Red").unwrap(),
        refused(AnswerRefusal::Stale)
    );

    env.report(5, "working");
    assert_eq!(env.question(), None);
    assert_eq!(
        env.answer(&second.id, "S").unwrap(),
        refused(AnswerRefusal::Stale)
    );
}

#[test]
fn a_dialog_reported_out_of_order_closes_the_open_question() {
    let env = Env::new("reordered");
    // Two queued dialogs whose hooks raced: the later one (seq 2) arrives first and opens, then
    // the one on screen (seq 1) arrives stale. The open question may name the wrong dialog.
    env.report_question(2, Some(colors()));
    let later = env.question().unwrap();
    let permission = json!({"kind": "permission", "text": "Bash: rm -rf build",
                            "choices": ["allow once", "deny"]});
    env.report_question(1, Some(permission.clone()));
    assert_eq!(env.question(), None, "the dialog on screen is unknown");
    assert_eq!(
        env.answer(&later.id, "Red").unwrap(),
        refused(AnswerRefusal::Stale)
    );
    // Without input between, the next report opens nothing either.
    env.report_question(3, Some(permission));
    assert_eq!(env.question(), None);
}

#[test]
fn a_second_question_without_input_between_opens_none() {
    let env = Env::new("queued");
    let mut att = env.observe();
    // Two queued dialogs: the harness reports both, the screen shows the first.
    env.report_question(1, Some(colors()));
    let first = env.question().unwrap();
    let permission = json!({"kind": "permission", "text": "Bash: rm -rf build",
                            "choices": ["allow once", "deny"]});
    env.report_question(2, Some(permission.clone()));
    assert_eq!(env.question(), None, "the dialog on screen is unknown");
    assert_eq!(
        env.answer(&first.id, "Red").unwrap(),
        refused(AnswerRefusal::Stale)
    );
    // Reported again, it stays unknown; a notification keeps it so.
    env.report_question(3, Some(permission.clone()));
    env.report_question(4, None);
    assert_eq!(env.question(), None);

    // The user answered at the terminal: the next report is the dialog on screen.
    env.type_after("1");
    assert_eq!(echoed(&mut att, 1), "1");
    env.draw(&mut att, &bash_dialog("rm -rf build"));
    tick();
    env.report_question(5, Some(permission));
    let id = env.question().unwrap().id;
    env.after_question();
    assert_eq!(env.answer(&id, "deny").unwrap(), ANSWERED);
    assert_eq!(echoed(&mut att, 1), "\x1b");
}

#[test]
fn a_lost_report_of_the_dialog_on_screen_refuses_the_answer() {
    let env = Env::new("lost");
    let mut att = env.observe();
    // Two queued dialogs: the hook of the one on screen gave up, only the queued one reported.
    env.draw(&mut att, &bash_dialog("rm -rf build"));
    let queued = json!({"kind": "permission", "text": "Bash: ls",
                        "choices": ["allow once", "deny"]});
    env.report_question(1, Some(queued));
    let id = env.question().unwrap().id;
    env.after_question();
    assert_eq!(
        env.answer(&id, "allow once").unwrap(),
        refused(AnswerRefusal::Stale)
    );
    assert_eq!(env.question(), None, "the question is closed");
    // Nothing was written: the first byte that comes back is typed after the refusal.
    env.type_after("x");
    assert_eq!(echoed(&mut att, 1), "x");
}

#[test]
fn a_question_after_a_dialog_without_one_opens_none() {
    let env = Env::new("unanswerable");
    // A permission request poimen cannot answer (ExitPlanMode): blocked, no question.
    env.client
        .request(
            "terminal.report_agent",
            json!({"terminal_id": env.terminal, "seq": 1, "status": "blocked",
                   "agent": "claude", "message": "ExitPlanMode", "message_fallback": true}),
        )
        .unwrap();
    // The queued dialog behind it: the screen still shows the first one.
    tick();
    env.report_question(2, Some(colors()));
    assert_eq!(env.question(), None, "the dialog on screen is unknown");
    assert_eq!(
        env.answer("q-guess", "Red").unwrap(),
        refused(AnswerRefusal::Stale)
    );
    // Answered at the terminal: the question reported again is the one on screen.
    env.type_after("1");
    tick();
    env.report_question(3, Some(colors()));
    assert!(env.question().is_some());
}

#[test]
fn an_invalid_reported_question_is_not_offered() {
    let env = Env::new("invalid");
    let invalid = [
        json!({"kind": "question", "text": "Pick?", "choices": ["Only"]}),
        json!({"kind": "question", "text": "Pick?", "choices": ["A", "B", "C", "D", "E"]}),
        json!({"kind": "question", "text": "Pick?", "choices": ["A", "A"]}),
        json!({"kind": "question", "text": "Pick?", "choices": ["A", "B\r"]}),
        json!({"kind": "question", "text": "Pick?", "choices": ["A", "\u{200b}B"]}),
        json!({"kind": "question", "text": "Pick\u{1b}[2J?", "choices": ["A", "B"]}),
        json!({"kind": "question", "text": "x".repeat(5000), "choices": ["A", "B"]}),
        json!({"kind": "permission", "text": "Bash: ls", "choices": ["allow always", "deny"]}),
        json!({"kind": "permission", "text": "Bash: ls", "choices": ["deny", "allow once"]}),
    ];
    for (seq, question) in (1..).zip(invalid) {
        env.report(seq * 2, "working");
        env.report_question(seq * 2 + 1, Some(question.clone()));
        assert_eq!(env.question(), None, "{question}");
    }
}

#[test]
fn input_after_the_question_refuses_the_answer() {
    let env = Env::new("draft");
    let mut att = env.observe();
    env.draw(&mut att, &colors_dialog());
    env.report_question(1, Some(colors()));
    let id = env.question().unwrap().id;
    let mut ctl = env
        .client
        .attach(&env.terminal, AttachMode::Control, false)
        .unwrap();
    // The user moved the menu, or answered it and another dialog may be on screen.
    env.after_question();
    ctl.input("\x1b[B").unwrap();
    assert_eq!(echoed(&mut att, 3), "\x1b[B");
    assert_eq!(
        env.answer(&id, "Red").unwrap(),
        refused(AnswerRefusal::Draft)
    );

    // The next question counts from when it was asked.
    env.report(2, "working");
    env.report_question(3, Some(colors()));
    env.after_question();
    let id = env.question().unwrap().id;
    assert_eq!(env.answer(&id, "Blue").unwrap(), ANSWERED);
    assert_eq!(echoed(&mut att, 1), "3");
}

#[test]
fn an_answer_for_an_unknown_terminal_is_not_found() {
    let env = Env::new("unknown");
    let result = env.client.request(
        "agent.answer",
        json!({"terminal_id": "t-none", "question_id": "q", "choice": "deny"}),
    );
    assert!(matches!(
        result,
        Err(ClientError::Server {
            code: ErrorCode::NotFound,
            ..
        })
    ));
}
