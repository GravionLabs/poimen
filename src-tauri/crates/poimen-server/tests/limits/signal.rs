//! The signal stage (ADR 0033, #1628) against a fake agent: a raw terminal that records its input.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use poimen_client::protocol::TerminalStatus;
use serde_json::{Value, json};

use super::*;

const ESC: &str = "\u{1b}";
const RESET: &str = "2099-06-15T12:00:00Z";
const DUE: Duration = Duration::from_secs(301);

/// The answer per login: the directory's name, `claude` or `copilot` for a default one. Without
/// one the use is 1 %.
#[derive(Default)]
struct Usage(Mutex<HashMap<String, Result<Window, String>>>);

impl LimitSource for Usage {
    fn read(&self, agent: &str, login: &Login, _home: &Path) -> Result<Vec<Window>, String> {
        let name = match login {
            Login::Dir(dir) => dir.file_name().unwrap().to_string_lossy().into_owned(),
            Login::Default => agent.to_owned(),
        };
        let answer = self.0.lock().unwrap().get(&name).cloned();
        answer
            .unwrap_or_else(|| Ok(window("5h", 1.0, None)))
            .map(|w| vec![w])
    }
}

fn window(label: &str, percent: f64, resets_at: Option<&str>) -> Window {
    Window {
        label: label.into(),
        used_percent: Some(percent),
        resets_at: resets_at.map(str::to_owned),
    }
}

struct Env {
    dir: ServerDir,
    home: PathBuf,
    client: Client,
    usage: Arc<Usage>,
    sweep: Box<dyn Fn(Instant) + Send + Sync>,
    space: String,
    start: Instant,
    /// How often the limits were read; each reading is [`DUE`] after the last.
    reads: AtomicU64,
    /// Counts up: the marks of [`Env::typed`] and the `seq` of the reports.
    count: AtomicU64,
}

impl Env {
    fn new(limits: Value) -> Self {
        Self::with(limits, json!({}))
    }

    fn with(limits: Value, harnesses: Value) -> Self {
        let dir = ServerDir::new("poimen-signal-");
        let home = dir.join("home");
        let path = poimen_core::settings::config_path(&home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let accounts = json!({"claude": [{"name": "work", "dir": "~/work"}]});
        let user = json!({"limits": limits, "harnesses": harnesses, "accounts": accounts});
        std::fs::write(path, user.to_string()).unwrap();
        // The transcript of the session `s1` is in the default directory, of `s2` in `work`.
        for (dir, session) in [(".claude", "s1"), ("work", "s2")] {
            let project = home.join(dir).join("projects").join("-some-repo");
            std::fs::create_dir_all(&project).unwrap();
            std::fs::write(project.join(format!("{session}.jsonl")), "").unwrap();
        }
        let config = Config {
            socket: dir.join("run").join("server.sock"),
            state_file: dir.join("state").join("server.json"),
            history_dir: dir.join("state").join("history"),
            scrollback: 1000,
            home: Some(home.clone()),
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        };
        let start = Instant::now();
        let server = Server::bind(config.clone()).unwrap();
        let usage = Arc::new(Usage::default());
        server.set_limit_source(usage.clone());
        let sweep = Box::new(server.limits_sweeper());
        dir.serve(server);
        let client = Client::new(&config.socket);
        let space = client
            .create_space("api", &home.display().to_string())
            .unwrap()
            .id;
        Self {
            dir,
            home,
            client,
            usage,
            sweep,
            space,
            start,
            reads: AtomicU64::new(0),
            count: AtomicU64::new(0),
        }
    }

    fn next(&self) -> u64 {
        self.count.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// A terminal that records its input, ready to.
    fn terminal(&self) -> String {
        let log = self.dir.join(format!("input-{}", self.next()));
        let id = self
            .client
            .create_terminal(&TerminalCreate {
                space_id: self.space.clone(),
                command: Some(vec![
                    "sh".into(),
                    "-c".into(),
                    format!("stty raw -echo; exec cat > '{}'", log.display()),
                ]),
                ..Default::default()
            })
            .unwrap()
            .id;
        // The shell opens the file after `stty`.
        until("the fake agent", || log.exists());
        std::fs::write(self.home.join(&id), log.display().to_string()).unwrap();
        id
    }

    fn report(&self, id: &str, agent: &str, session: &str, status: &str) {
        let params = json!({"terminal_id": id, "seq": self.next(), "status": status,
                            "agent": agent, "session_id": session});
        self.client
            .request("terminal.report_agent", params)
            .unwrap();
    }

    /// A working Claude agent on the default login.
    fn claude(&self) -> String {
        let id = self.terminal();
        self.report(&id, "claude", "s1", "working");
        id
    }

    /// Sets the 5-hour use of `login` and has the server read it.
    fn used(&self, login: &str, percent: f64) {
        self.answer(login, Ok(window("5h", percent, Some(RESET))));
    }

    fn answer(&self, login: &str, answer: Result<Window, String>) {
        self.usage.0.lock().unwrap().insert(login.into(), answer);
        self.read();
    }

    fn read(&self) {
        let n = u32::try_from(self.reads.fetch_add(1, Ordering::SeqCst)).unwrap() + 1;
        (self.sweep)(self.start + DUE * n + Duration::from_secs(60 * u64::from(n)));
    }

    /// What the agent got so far, without the marks this writes behind it: once the mark is in
    /// the file, everything typed before it is too.
    fn typed(&self, id: &str) -> String {
        let log = std::fs::read_to_string(self.home.join(id)).unwrap();
        let mark = format!("<{}>", self.next());
        self.client.input(id, &mark).unwrap();
        let read = || std::fs::read_to_string(&log).unwrap();
        until("the mark", || read().ends_with(&mark));
        let text = read();
        text.split('<')
            .map(|part| part.split_once('>').map_or(part, |(_, rest)| rest))
            .collect()
    }

    fn runs(&self, id: &str) -> bool {
        let all = self.client.list_terminals(None).unwrap();
        let t = all.iter().find(|t| t.id == id).unwrap();
        t.status == TerminalStatus::Running && t.agent.is_some()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("state").join("server.log")).unwrap_or_default()
    }
}

fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ok() {
        assert!(Instant::now() < deadline, "{what} never happened");
        std::thread::yield_now();
    }
}

fn on() -> Value {
    json!({"signal": {"enabled": true}})
}

#[test]
fn a_working_agent_at_the_hard_threshold_is_interrupted_once() {
    let env = Env::new(on());
    let id = env.claude();
    env.used("claude", 97.9);
    assert_eq!(env.typed(&id), "");

    env.used("claude", 98.0);
    assert_eq!(env.typed(&id), ESC);
    assert!(env.runs(&id), "the process and the terminal stay");
    let expected = format!(
        "interrupted the agent in {id}: the claude account default is at the hard threshold of \
         5h (resets {RESET})"
    );
    assert!(env.log().contains(&expected), "{}", env.log());

    // The user goes on: not again before the reset, whose time the endpoint gives inexactly.
    env.report(&id, "claude", "s1", "done");
    env.report(&id, "claude", "s1", "working");
    let later = "2099-06-15T12:00:00.4Z";
    env.answer("claude", Ok(window("5h", 99.0, Some(later))));
    assert_eq!(env.typed(&id), ESC);

    // Another window is another limit.
    env.answer("claude", Ok(window("7d", 98.9, Some(RESET))));
    assert_eq!(env.typed(&id), ESC);
    env.answer("claude", Ok(window("7d", 99.0, Some(RESET))));
    assert_eq!(env.typed(&id), ESC.repeat(2));
}

#[test]
fn after_the_reset_of_its_window_it_is_interrupted_again() {
    let env = Env::new(on());
    let id = env.claude();
    let read = |percent| env.answer("claude", Ok(window("5h", percent, None)));
    read(99.0);
    read(99.5);
    assert_eq!(env.typed(&id), ESC);
    read(3.0);
    read(99.0);
    assert_eq!(env.typed(&id), ESC.repeat(2));
}

#[test]
fn it_is_off_by_default() {
    let env = Env::new(json!({}));
    let id = env.claude();
    env.used("claude", 100.0);
    assert_eq!(env.typed(&id), "");
}

#[test]
fn an_agent_that_does_not_work_is_not_interrupted() {
    let env = Env::new(on());
    let id = env.claude();
    for status in ["done", "blocked", "idle"] {
        env.report(&id, "claude", "s1", status);
        env.used("claude", 100.0);
        assert_eq!(env.typed(&id), "", "{status}");
    }
    env.report(&id, "claude", "s1", "working");
    env.read();
    assert_eq!(env.typed(&id), ESC);
}

#[test]
fn an_agent_the_pause_hook_holds_is_not_interrupted() {
    let env = Env::new(json!({"signal": {"enabled": true}, "pause": {"enabled": true}}));
    let (held, free) = (env.claude(), env.claude());
    let reading = Ok(window("5h", 100.0, Some(RESET)));
    env.usage.0.lock().unwrap().insert("claude".into(), reading);
    // A server that just started does not know yet which agents are held.
    let now = Instant::now();
    (env.sweep)(now);
    assert_eq!(env.typed(&free), "");
    assert_eq!(decision(&env.client, &held), "hold");
    (env.sweep)(now + Duration::from_secs(60));
    assert_eq!(env.typed(&held), "");
    assert_eq!(env.typed(&free), ESC);
}

#[test]
fn an_agent_of_another_account_is_not_interrupted() {
    let env = Env::new(on());
    let default = env.claude();
    let work = env.terminal();
    env.client
        .set_account(&work, "claude", Some("work"))
        .unwrap();
    env.report(&work, "claude", "s2", "working");
    // Started by hand with the directory of `work`, in a terminal without an account.
    let by_hand = env.terminal();
    env.report(&by_hand, "claude", "s2", "working");

    env.used("claude", 100.0);
    assert_eq!(env.typed(&default), ESC);
    assert_eq!(env.typed(&work), "");
    assert_eq!(env.typed(&by_hand), "");

    env.used("work", 100.0);
    assert_eq!(env.typed(&default), ESC);
    assert_eq!(env.typed(&work), ESC);
    assert_eq!(env.typed(&by_hand), "");
}

#[test]
fn an_unmapped_agent_is_not_interrupted_and_copilot_at_its_quota_is() {
    let copilot = json!({"command": ["copilot"], "interruptInput": "stop"});
    let env = Env::with(on(), json!({"copilot": copilot}));
    let codex = env.terminal();
    env.report(&codex, "codex", "s1", "working");
    let copilot = env.terminal();
    env.report(&copilot, "copilot", "c1", "working");
    env.used("claude", 100.0);
    env.answer("copilot", Ok(window("premium", 99.0, Some(RESET))));
    assert_eq!(env.typed(&codex), "");
    assert_eq!(env.typed(&copilot), "stop");
}

#[test]
fn the_harness_says_what_is_typed_and_without_it_nothing_is() {
    let mine = |input: Value| json!({"claude": input});
    let env = Env::with(on(), mine(json!({"command": ["claude"]})));
    let id = env.claude();
    env.used("claude", 100.0);
    assert_eq!(env.typed(&id), "");

    let own = json!({"command": ["claude"], "interruptInput": "stop"});
    let env = Env::with(on(), mine(own));
    let id = env.claude();
    env.used("claude", 100.0);
    assert_eq!(env.typed(&id), "stop");
}

#[test]
fn without_a_valid_reading_nothing_is_typed() {
    let env = Env::new(on());
    env.used("claude", 100.0);
    // A failure keeps the last reading, with the error.
    env.answer("claude", Err("no Claude Code login found".into()));
    let id = env.claude();
    env.read();
    assert_eq!(env.typed(&id), "");
    env.used("claude", 100.0);
    assert_eq!(env.typed(&id), ESC);
}

/// The signal on, a monthly budget of 10 dollars for `anthropic` and an interrupt input for
/// opencode, which has none of its own.
fn budgeted(signal: bool) -> Env {
    let budgets = json!([{"provider": "anthropic", "amount": 10, "period": "month"}]);
    let opencode = json!({"command": ["opencode"], "interruptInput": "stop"});
    Env::with(
        json!({"signal": {"enabled": signal}, "budgets": budgets}),
        json!({"opencode": opencode}),
    )
}

impl Env {
    /// A message of `cost` dollars of the opencode in `id`.
    fn spend(&self, id: &str, provider: &str, cost: f64) {
        let completed_at = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
        let params = json!({"message_id": format!("m{}", self.next()), "provider": provider,
                            "cost": cost, "completed_at": completed_at, "terminal_id": id});
        self.client.request("limits.spend", params).unwrap();
        self.read();
    }
}

#[test]
fn a_working_opencode_over_the_budget_of_its_provider_is_interrupted_once() {
    let env = budgeted(true);
    let (id, silent) = (env.terminal(), env.terminal());
    env.report(&id, "opencode", "o1", "working");
    env.report(&silent, "opencode", "o2", "working");
    env.spend(&id, "anthropic", 9.8);
    assert_eq!(env.typed(&id), "");

    env.spend(&id, "anthropic", 0.1);
    assert_eq!(env.typed(&id), "stop");
    env.spend(&id, "anthropic", 5.0);
    assert_eq!(env.typed(&id), "stop");
    // It reported no message: nothing says which provider it uses.
    assert_eq!(env.typed(&silent), "");

    // It is on the provider of its last message.
    env.spend(&silent, "anthropic", 0.0);
    assert_eq!(env.typed(&silent), "stop");
    let other = env.terminal();
    env.report(&other, "opencode", "o3", "working");
    env.client
        .request(
            "limits.spend",
            json!({"message_id": "x", "provider": "openai", "cost": 1.0, "completed_at": 1,
                   "terminal_id": other}),
        )
        .unwrap();
    env.read();
    assert_eq!(env.typed(&other), "");
}

#[test]
fn a_new_opencode_in_the_terminal_is_unmapped_until_its_first_message() {
    let env = budgeted(true);
    let id = env.terminal();
    env.report(&id, "opencode", "o1", "done");
    env.spend(&id, "anthropic", 10.0);
    env.report(&id, "opencode", "o1", "gone");
    env.report(&id, "opencode", "o2", "idle");
    env.report(&id, "opencode", "o2", "working");
    env.read();
    assert_eq!(env.typed(&id), "");
}

#[test]
fn an_opencode_over_its_budget_is_left_alone_without_the_signal() {
    let env = budgeted(false);
    let id = env.terminal();
    env.report(&id, "opencode", "o1", "working");
    env.spend(&id, "anthropic", 20.0);
    assert_eq!(env.typed(&id), "");
}
