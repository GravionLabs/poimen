//! The start gate of `start_agent` (ADR 0033, #1510) and `prompt_agent` (#1804) through `poimen mcp` against an in-process
//! poimen-server with a stubbed limit source: no network, no real agent. Unix-only.
#![cfg(unix)]

use crate::server_dir::ServerDir;
use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{AgentStatus, TerminalCreate};
use poimen_console::mcp::{self, Env};
use poimen_core::usage::{Login, Window};
use poimen_server::limits::LimitSource;
use poimen_server::{Config, Server};
use serde_json::{Value, json};

const LATER: &str = "2099-06-15T12:00:00Z";

/// Answers the windows the test set for the default login; a named account is at 3 %.
struct Usage(Mutex<Result<Vec<Window>, String>>);

impl LimitSource for Usage {
    fn read(&self, _agent: &str, login: &Login, _home: &Path) -> Result<Vec<Window>, String> {
        match login {
            Login::Default => self.0.lock().unwrap().clone(),
            Login::Dir(_) => window("5h", 3.0, LATER),
        }
    }
}

struct Fixture {
    _guard: ServerDir,
    config: Config,
    client: Client,
    lead: String,
    usage: Arc<Usage>,
    sweep: Box<dyn Fn(Instant)>,
}

/// A server whose harnesses `claude`, `copilot`, `opencode` and `other` are scripts that report themselves idle, with
/// the `limits` settings; the lead is a terminal with a Claude agent, so the server reads its
/// account.
fn fixture(name: &str, limits: Value) -> Fixture {
    let guard = ServerDir::new(&format!("poimen-mcplg-{name}-"));
    let dir = guard.canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("own")).unwrap();
    for program in ["claude", "copilot", "other", "opencode"] {
        let path = dir.join(program);
        let text = "#!/bin/sh\nprintf '\\033]7501;state=idle:app=w\\007'\nexec sleep 60\n";
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    }
    let home = dir.join("home");
    let file = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let settings = json!({
        "harnesses": {
            "claude": {"command": [dir.join("claude")], "accountEnv": "CLAUDE_CONFIG_DIR"},
            "copilot": {"command": [dir.join("copilot")]},
            "other": {"command": [dir.join("other")]},
            "opencode": {"command": [dir.join("opencode")], "modelArgs": ["--model", "{model}"]},
        },
        "limits": limits,
        "accounts": {"claude": [{"name": "work", "dir": dir.join("work")}]},
    });
    std::fs::write(file, settings.to_string()).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home),
        pty_host: crate::server_dir::pty_host(&dir),
    };
    let server = Server::bind(config.clone()).unwrap();
    let usage = Arc::new(Usage(Mutex::new(Err("not set".into()))));
    server.set_limit_source(usage.clone());
    let sweep = Box::new(server.limits_sweeper());
    guard.serve(server);
    let client = Client::new(&config.socket);
    let space = client
        .create_space("own", &dir.join("own").display().to_string())
        .unwrap()
        .id;
    let lead = client
        .create_terminal(&TerminalCreate {
            space_id: space,
            name: Some("lead".into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    Fixture {
        _guard: guard,
        config,
        client,
        lead,
        usage,
        sweep,
    }
}

impl Fixture {
    /// The server reads this answer for the account of the lead, whatever it read last.
    fn read(&self, answer: Result<Vec<Window>, String>) {
        self.read_as("claude", answer);
    }

    /// As [`Self::read`] with a lead that runs `agent`.
    fn read_as(&self, agent: &str, answer: Result<Vec<Window>, String>) {
        self.client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": self.lead, "seq": 1, "status": AgentStatus::Working,
                    "agent": agent}),
            )
            .unwrap();
        *self.usage.0.lock().unwrap() = answer;
        (self.sweep)(Instant::now() + Duration::from_secs(3600));
    }

    /// An idle `kind` agent in the lead's space, with `account`.
    fn agent(&self, kind: &str, account: Option<&str>) -> String {
        let space_id = self.client.list_terminals(None).unwrap()[0]
            .space_id
            .clone();
        let id = self
            .client
            .create_terminal(&TerminalCreate {
                space_id,
                command: Some(vec!["cat".into()]),
                ..Default::default()
            })
            .unwrap()
            .id;
        if let Some(name) = account {
            self.client.set_account(&id, kind, Some(name)).unwrap();
        }
        self.client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": id, "seq": 1, "status": AgentStatus::Idle, "agent": kind}),
            )
            .unwrap();
        id
    }

    fn start(&self, harness: &str) -> Value {
        self.call("start_agent", json!({"harness": harness}))
    }

    fn call(&self, tool: &str, arguments: Value) -> Value {
        let env = Env {
            terminal_id: Some(&self.lead),
            home: self.config.home.clone(),
            confirm_wait: Duration::from_secs(3),
            events_dir: None,
        };
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": tool, "arguments": arguments}});
        let mut out = Vec::new();
        mcp::serve_with(
            &self.client,
            &env,
            Cursor::new(format!("{msg}\n")),
            &mut out,
        )
        .unwrap();
        let line = String::from_utf8(out).unwrap();
        serde_json::from_str::<Value>(line.lines().next().unwrap()).unwrap()["result"].clone()
    }

    fn starts(&self, harness: &str) {
        let before = self.client.list_terminals(None).unwrap().len();
        let r = self.start(harness);
        assert_eq!(r["isError"], Value::Null, "{r}");
        assert_eq!(self.client.list_terminals(None).unwrap().len(), before + 1);
    }

    /// The start is refused with `why` and leaves no terminal.
    fn refuses(&self, harness: &str, why: &str) {
        let before = self.client.list_terminals(None).unwrap().len();
        let r = self.start(harness);
        assert_eq!(r["isError"], true, "{r}");
        let text = r["content"][0]["text"].as_str().unwrap_or("");
        assert!(text.contains(why), "`{why}` not in: {text}");
        assert_eq!(self.client.list_terminals(None).unwrap().len(), before);
    }
}

fn window(label: &str, percent: f64, resets_at: &str) -> Result<Vec<Window>, String> {
    Ok(vec![Window {
        label: label.into(),
        used_percent: Some(percent),
        resets_at: Some(resets_at.into()),
    }])
}

#[test]
fn claude_is_refused_from_the_threshold_on_until_a_newer_reading_is_below_it() {
    let f = fixture("edges", json!({}));
    f.read(window("5h", 79.9, LATER));
    f.starts("claude");
    f.read(window("5h", 80.0, LATER));
    f.refuses("claude", "Claude 5h at 80 %, resets 2099-06-1");
    // Another harness has no account with readings.
    f.starts("other");
    f.read(window("5h", 3.0, LATER));
    f.starts("claude");
    f.read(window("5h", 99.0, LATER));
    f.refuses("claude", "Claude 5h at 99 %");
    // The window reset since it was read.
    f.read(window("5h", 99.0, "2020-01-01T00:00:00Z"));
    f.starts("claude");
}

#[test]
fn a_start_without_a_valid_reading_is_allowed() {
    let f = fixture("unknown", json!({}));
    f.starts("claude");
    f.read(window("5h", 99.0, LATER));
    f.refuses("claude", "Claude 5h at 99 %");
    f.read(Err("no Claude Code login found".into()));
    f.starts("claude");
}

#[test]
fn the_threshold_of_the_user_settings_holds() {
    let f = fixture("settings", json!({"startGate": {"sevenDay": 40}}));
    f.read(window("7d Opus", 39.0, LATER));
    f.starts("claude");
    f.read(window("7d Opus", 40.0, LATER));
    f.refuses("claude", "Claude 7d Opus at 40 %, resets 2099-06-1");
}

#[test]
fn copilot_is_refused_from_the_threshold_of_its_monthly_quota_on() {
    let f = fixture("copilot", json!({}));
    f.read_as("copilot", window("premium", 84.9, LATER));
    f.starts("copilot");
    f.read_as("copilot", window("premium", 85.0, LATER));
    f.refuses("copilot", "Copilot premium at 85 %, resets 2099-06-1");
    // Claude's default account has no reading of its own here.
    f.starts("claude");
}

#[test]
fn prompt_agent_is_refused_at_the_threshold_before_anything_is_typed() {
    let f = fixture("prompt", json!({}));
    let target = f.agent("claude", None);
    f.read(window("5h", 80.0, LATER));
    for text in ["fix it", "/compact"] {
        let r = f.call("prompt_agent", json!({"terminal": target, "text": text}));
        assert_eq!(r["isError"], true, "{r}");
        let message = r["content"][0]["text"].as_str().unwrap_or("");
        assert!(
            message.contains("limit for new agents: Claude 5h at 80 %"),
            "{message}"
        );
    }
    // A text that is never typed is refused for itself, before the gate (#2521).
    let r = f.call("prompt_agent", json!({"terminal": target, "text": "!ls"}));
    let message = r["content"][0]["text"].as_str().unwrap_or("");
    assert!(message.contains("starts with `!`"), "{message}");
    let listed = f.client.list_terminals(None).unwrap();
    assert_eq!(
        listed.iter().find(|t| t.id == target).unwrap().dispatch,
        None
    );
    f.read(window("5h", 3.0, LATER));
    let r = f.call(
        "prompt_agent",
        json!({"terminal": target, "text": "/compact"}),
    );
    assert_eq!(r["isError"], Value::Null, "{r}");
}

#[test]
fn a_group_prompt_reports_the_refusal_per_member_and_prompts_other_accounts() {
    let f = fixture("group", json!({}));
    let default = f.agent("claude", None);
    let work = f.agent("claude", Some("work"));
    // The default account is at 90 %, the account `work` is not.
    f.read(window("5h", 90.0, LATER));
    let r = f.call("prompt_agent", json!({"to": "@claude", "text": "/compact"}));
    let answer: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    let result = |id: &str| {
        let results = answer["results"].as_array().unwrap();
        results
            .iter()
            .find(|e| e["terminal"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(result(&default)["sent"], false, "{answer}");
    let error = result(&default)["error"].as_str().unwrap().to_owned();
    assert!(error.contains("Claude 5h at 90 %"), "{error}");
    assert_eq!(result(&work)["sent"], true, "{answer}");
}

#[test]
fn opencode_is_refused_at_the_budget_of_the_provider_of_its_model() {
    let budgets = json!([{"provider": "anthropic", "amount": 10, "period": "month"}]);
    let f = fixture("opencode", json!({"budgets": budgets}));
    let spend = |id: &str, cost: f64| {
        let completed_at = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
        let params = json!({"message_id": id, "provider": "anthropic", "cost": cost,
                            "completed_at": completed_at});
        f.client.request("limits.spend", params).unwrap();
    };
    let start = |model: Value| {
        f.call(
            "start_agent",
            json!({"harness": "opencode", "model": model}),
        )
    };
    spend("m1", 8.4);
    let r = start(json!("anthropic/claude"));
    assert_eq!(r["isError"], Value::Null, "{r}");

    spend("m2", 0.1);
    let before = f.client.list_terminals(None).unwrap().len();
    let r = start(json!("anthropic/claude"));
    assert_eq!(r["isError"], true, "{r}");
    let text = r["content"][0]["text"].as_str().unwrap_or("");
    let why = "limit for new agents: opencode anthropic month budget at 85 %, resets ";
    assert!(text.contains(why), "{text}");
    assert_eq!(f.client.list_terminals(None).unwrap().len(), before);

    // A provider without a budget, and a start without a model.
    let r = start(json!("openai/gpt"));
    assert_eq!(r["isError"], Value::Null, "{r}");
    f.starts("opencode");
}
