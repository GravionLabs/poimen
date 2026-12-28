//! The pause hook (`poimen-server hook claude-hold`, ADR 0033, #1511) against a real server whose
//! limit readings come from a stub: no network.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use poimen_client::protocol::{Paused, Terminal};
use poimen_core::usage::{Login, Window};
use poimen_server::Dependencies;
use poimen_server::claude_hold;
use poimen_server::hook::{HookEnv, Outcome};
use poimen_server::limits::LimitSource;
use serde_json::{Value, json};

use super::*;

const RESET: &str = "2099-06-15T12:00:00Z";
/// Long enough for a hook that polls every 20 ms to ask many times.
const MANY_POLLS: Duration = Duration::from_millis(400);

/// The 5-hour use per account directory (`.claude` for the default login), in percent; an account
/// without one fails.
#[derive(Default)]
struct Usage(Mutex<HashMap<String, f64>>);

impl LimitSource for Usage {
    fn read(&self, _agent: &str, login: &Login, _home: &Path) -> Result<Vec<Window>, String> {
        let name = match login {
            Login::Dir(dir) => dir.file_name().unwrap().to_string_lossy().into_owned(),
            _ => ".claude".to_owned(),
        };
        let used = self.0.lock().unwrap().get(&name).copied();
        Ok(vec![Window {
            label: "5h".into(),
            used_percent: Some(used.ok_or("no Claude Code login found")?),
            resets_at: Some(RESET.into()),
        }])
    }
}

/// A server with the pause on, the accounts `default` and `work`, and a Claude agent in a terminal
/// of each.
struct Hold {
    env: Env,
    client: Client,
    usage: Arc<Usage>,
    sweep: Box<dyn Fn(Instant) + Send + Sync>,
    default: String,
    work: String,
}

impl Hold {
    fn new(name: &str) -> Self {
        let env = Env::new(name);
        let config = Config {
            home: Some(env.dir.join("home")),
            ..env.config("run")
        };
        let usage = Arc::new(Usage::default());
        let dependencies = Dependencies {
            limit_source: usage.clone(),
            ..Dependencies::default()
        };
        let server = Server::bind_with(config.clone(), dependencies).unwrap();
        let sweep = Box::new(server.limits_sweeper());
        env.dir.serve(server);
        let client = Client::new(&config.socket);
        let space = client.create_space("api", &env.work()).unwrap();
        let (default, work) = (sh(&client, &space.id), sh(&client, &space.id));
        let hold = Self {
            env,
            client,
            usage,
            sweep,
            default,
            work,
        };
        hold.pause(json!({"enabled": true}));
        let client = &hold.client;
        client
            .set_account(&hold.work, "claude", Some("work"))
            .unwrap();
        for id in [&hold.default, &hold.work] {
            let start = r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1"}"#;
            report(&hold.env, &["hook", "claude"], id, start);
        }
        hold
    }

    fn home(&self) -> PathBuf {
        self.env.dir.join("home")
    }

    /// Writes the user config with `limits.pause`.
    fn pause(&self, pause: Value) {
        let path = poimen_core::settings::config_path(&self.home());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let accounts = json!({"claude": [{"name": "work", "dir": "~/work"}]});
        let config = json!({"accounts": accounts, "limits": {"pause": pause}});
        // At once, so that a hook that polls meanwhile never reads half a file.
        let new = path.with_extension("new");
        std::fs::write(&new, config.to_string()).unwrap();
        std::fs::rename(new, path).unwrap();
    }

    /// Sets the use of an account directory and has the server read it.
    fn used(&self, dir: &str, percent: f64) {
        self.usage.0.lock().unwrap().insert(dir.into(), percent);
        self.read_limits();
    }

    fn read_limits(&self) {
        (self.sweep)(Instant::now() + Duration::from_secs(3600));
    }

    fn hook_env(&self, terminal: Option<&str>) -> HookEnv {
        HookEnv {
            terminal_id: terminal.map(str::to_owned),
            in_poimen: terminal.is_some(),
            foreign: false,
            socket: self.env.config("run").socket,
            log: Some(self.env.dir.join("state").join("hooks.log")),
        }
    }

    /// Starts the hook; its outcome arrives once it returns.
    fn hook(&self, terminal: Option<&str>, config_dir: Option<&str>) -> Receiver<Outcome> {
        let (env, dir) = (self.hook_env(terminal), config_dir.map(str::to_owned));
        let (tx, rx) = channel();
        thread::spawn(move || {
            let poll = Duration::from_millis(20);
            let _ = tx.send(claude_hold::run(std::io::empty(), &env, dir, poll));
        });
        rx
    }

    fn default_hook(&self) -> Receiver<Outcome> {
        self.hook(Some(&self.default), None)
    }

    fn terminal(&self, id: &str) -> Terminal {
        let all = self.client.list_terminals(None).unwrap();
        all.into_iter().find(|t| t.id == id).unwrap()
    }

    /// Waits until the terminal of the default account is marked as paused.
    fn until_paused(&self) {
        let paused = until(|| self.terminal(&self.default).paused);
        let expected = Paused {
            window: "five_hour".into(),
            resets_at: Some(RESET.into()),
        };
        assert_eq!(paused, Some(expected));
    }

    /// A hook that holds, with the account at 90 %.
    fn held(&self) -> Receiver<Outcome> {
        self.used(".claude", 90.0);
        let hook = self.default_hook();
        self.until_paused();
        assert!(hook.recv_timeout(MANY_POLLS).is_err(), "the hook holds");
        hook
    }

    /// Asserts that the hook returns, with no mark left on the terminal and nothing logged.
    fn released(&self, hook: &Receiver<Outcome>) {
        assert_eq!(returned(hook), Outcome::Ignored);
        assert_eq!(self.terminal(&self.default).paused, None);
        assert_eq!(self.env.log(), "");
    }
}

fn returned(hook: &Receiver<Outcome>) -> Outcome {
    hook.recv_timeout(Duration::from_secs(10))
        .expect("the hook returns")
}

#[test]
fn an_agent_is_held_at_the_threshold_until_a_newer_reading_is_below_it() {
    let h = Hold::new("hold-reading");
    h.used(".claude", 89.9);
    h.released(&h.default_hook());
    let hook = h.held();
    let agent = h.terminal(&h.default).agent.unwrap();
    assert_eq!(agent.status, AgentStatus::Working, "a hold is no status");
    h.used(".claude", 3.0);
    h.released(&hook);
}

#[test]
fn a_changed_setting_releases_a_held_agent() {
    let h = Hold::new("hold-setting");
    let hook = h.held();
    h.pause(json!({"enabled": true, "fiveHour": 91}));
    h.released(&hook);
    h.pause(json!({"enabled": true}));
    let hook = h.held();
    h.pause(json!({"enabled": false}));
    h.released(&hook);
}

#[test]
fn an_agent_of_another_account_and_one_outside_poimen_are_not_held() {
    let h = Hold::new("hold-account");
    h.used("work", 10.0);
    let held = h.held();
    let work_dir = h.home().join("work").display().to_string();
    let work = || h.hook(Some(&h.work), Some(&work_dir));
    assert_eq!(returned(&work()), Outcome::Ignored);
    // In the terminal of the default account, started by hand with another directory.
    let other = h.hook(Some(&h.default), Some("/elsewhere"));
    assert_eq!(returned(&other), Outcome::Ignored);
    assert_eq!(returned(&h.hook(None, None)), Outcome::Outside);
    assert_eq!(h.env.log(), "");
    assert_eq!(h.terminal(&h.work).paused, None);
    assert!(held.try_recv().is_err(), "the default account still holds");

    // The account itself at its threshold is held.
    h.used("work", 95.0);
    let hook = work();
    assert!(until(|| h.terminal(&h.work).paused).is_some());
    h.pause(json!({"enabled": false}));
    assert_eq!(returned(&hook), Outcome::Ignored);
    h.released(&held);
}

#[test]
fn without_a_valid_reading_or_a_server_the_hook_returns_and_logs_why() {
    let h = Hold::new("hold-open");
    // The request failed, after a reading at the threshold.
    h.used(".claude", 99.0);
    h.usage.0.lock().unwrap().clear();
    h.read_limits();
    let failed = |hook: Receiver<Outcome>, why: &str| {
        let Outcome::Failed(text) = returned(&hook) else {
            panic!("the hook fails open");
        };
        assert!(text.contains(why), "{text}");
        let log = h.env.log();
        let last = log.lines().last().unwrap();
        assert!(
            last.contains("hook claude-hold: not held") && last.contains(why),
            "{log}"
        );
    };
    failed(h.default_hook(), "the last limit reading failed");
    assert_eq!(h.terminal(&h.default).paused, None);

    failed(h.hook(Some("t99"), None), "t99");

    let (tx, rx) = channel();
    let nowhere = HookEnv {
        socket: h.env.dir.join("gone").join("server.sock"),
        ..h.hook_env(Some(&h.default))
    };
    let _ = tx.send(claude_hold::run(
        std::io::empty(),
        &nowhere,
        None,
        claude_hold::POLL,
    ));
    failed(rx, "not reachable");
    assert_eq!(h.env.log().lines().count(), 3);
}

#[test]
fn the_mark_of_a_hook_that_was_killed_goes() {
    let h = Hold::new("hold-killed");
    h.used(".claude", 95.0);
    // The binary as Claude Code runs it.
    let mut hook = crate::test_env::command(HOOK, &h.env.dir)
        .args(["hook", "claude-hold"])
        .env("POIMEN_SOCKET", h.env.config("run").socket)
        .env("POIMEN_STATE_DIR", h.env.dir.join("state"))
        .env("POIMEN_TERMINAL_ID", &h.default)
        .env_remove("CLAUDE_CONFIG_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    h.until_paused();
    assert!(hook.try_wait().unwrap().is_none(), "the hook holds");
    hook.kill().unwrap();
    hook.wait().unwrap();
    (h.sweep)(Instant::now() + Duration::from_secs(60));
    h.until_paused();
    (h.sweep)(Instant::now() + Duration::from_secs(101));
    assert_eq!(h.terminal(&h.default).paused, None);
}

#[test]
fn the_hook_prints_nothing_and_proceeds_below_the_threshold() {
    let h = Hold::new("hold-quiet");
    h.used(".claude", 50.0);
    let socket = h.env.config("run").socket;
    let payload = r#"{"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash"}"#;
    let hook = ["hook", "claude-hold"];
    let (status, stdout, took) =
        h.env
            .hook(&hook, Some(&h.default), &socket, payload, Duration::ZERO);
    assert!(status.success());
    assert_eq!(stdout, "");
    assert!(took < claude_hold::POLL);
}
