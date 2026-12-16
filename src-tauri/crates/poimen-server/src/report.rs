//! `poimen-server report ...`: lets a tool inside a poimen terminal (the deliver loop, a
//! script) show its state in the app. Like the hooks it never breaks the caller: outside a
//! poimen terminal, or with no server answering, it does nothing and exits 0; only a usage
//! error exits 2.
//!
//! - `report tokens [--terminal <id>] [--ttl <s>] [--source <s>] name=value ...`: sets tokens
//!   (`name=` with an empty value removes the token); `--source` defaults to `cli`.
//! - `report clear [--terminal <id>] --source <s>`: removes every token of the source.
//! - `report agent --state working|blocked|idle --source <s> --agent <name> [--terminal <id>]`:
//!   the lifecycle of an agent that has no hooks (`terminal.report_agent`). `--source` names the
//!   reporter in a script's own bookkeeping; the protocol does not carry it.
//! - `report limits [--terminal <id>] [--account <name>]`: one `rate_limit_event` of a Claude
//!   stream-json run, or its `unifiedWindows` object, on stdin (`limits.report`). It needs a server,
//!   not a terminal.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;

use poimen_client::Client;
use poimen_core::rate_limit_event;
use poimen_protocol::{
    AgentStatus, LimitsReport, MAX_TOKENS_PER_REPORT, TerminalClearTokens, TerminalReportAgent,
    TerminalReportTokens, valid_token_name,
};
use serde_json::Value;

/// Source of `report tokens` without `--source`.
pub const DEFAULT_SOURCE: &str = "cli";

/// More than any event; the rest of a longer stdin is not read.
const MAX_INPUT: u64 = 64 * 1024;

pub const USAGE: &str = "usage: poimen-server report tokens [--terminal <id>] [--ttl <s>] \
[--source <s>] name=value ...\n       poimen-server report clear [--terminal <id>] --source <s>\n       \
poimen-server report agent --state working|blocked|idle --source <s> --agent <name> \
[--terminal <id>]\n       \
poimen-server report limits [--terminal <id>] [--account <name>] < event.json";

/// What a `report` command line asks for.
#[derive(Debug, PartialEq)]
pub enum Plan {
    /// Not in a poimen terminal: nothing to do.
    Skip,
    /// Nothing to report, with why.
    Note(&'static str),
    Call {
        method: &'static str,
        params: Value,
    },
}

/// Turns the arguments after `report` into a [`Plan`]; `env_terminal` is `$POIMEN_TERMINAL_ID`,
/// `nanos` the time now (the `seq` of an agent report) and `input` the stdin of `report limits`.
pub fn plan(
    args: &[String],
    env_terminal: Option<String>,
    nanos: u64,
    input: &str,
) -> Result<Plan, String> {
    let Some((kind, rest)) = args.split_first() else {
        return Err("missing subcommand".into());
    };
    let mut terminal = None;
    let mut ttl = None;
    let mut source = None;
    let mut state = None;
    let mut agent = None;
    let mut account = None;
    let mut tokens: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut it = rest.iter();
    let allowed: &[&str] = match kind.as_str() {
        "tokens" => &["--terminal", "--ttl", "--source"],
        "clear" => &["--terminal", "--source"],
        "agent" => &["--terminal", "--source", "--state", "--agent"],
        "limits" => &["--terminal", "--account"],
        other => return Err(format!("unknown subcommand {other}")),
    };
    while let Some(arg) = it.next() {
        if arg.starts_with("--") {
            if !allowed.contains(&arg.as_str()) {
                return Err(format!("unknown option {arg}"));
            }
            let value = it
                .next()
                .ok_or_else(|| format!("{arg} needs a value"))?
                .clone();
            match arg.as_str() {
                "--terminal" => terminal = Some(value),
                "--ttl" => {
                    ttl = Some(
                        value
                            .parse::<u64>()
                            .ok()
                            .filter(|s| *s > 0)
                            .ok_or("--ttl must be a whole number of seconds above 0")?,
                    )
                }
                "--source" => source = Some(value),
                "--state" => state = Some(value),
                "--account" => account = Some(value),
                _ => agent = Some(value),
            }
        } else if kind == "tokens" {
            let (name, value) = arg
                .split_once('=')
                .ok_or_else(|| format!("{arg}: expected name=value"))?;
            if !valid_token_name(name) {
                return Err(format!(
                    "invalid token name {name:?}: 1 to 32 ASCII letters, digits, _ or -"
                ));
            }
            tokens.insert(
                name.to_owned(),
                (!value.is_empty()).then(|| value.to_owned()),
            );
        } else {
            return Err(format!("unexpected argument {arg}"));
        }
    }
    if source.as_deref().is_some_and(|s| s.trim().is_empty()) {
        return Err("--source must not be empty".into());
    }
    let terminal_id = terminal.or(env_terminal).filter(|t| !t.is_empty());
    let params = |v: Result<Value, serde_json::Error>| v.map_err(|e| e.to_string());
    let call = |terminal_id: Option<String>, method, build: &dyn Fn(String) -> Result<Value, _>| {
        match terminal_id {
            Some(id) => Ok(Plan::Call {
                method,
                params: params(build(id))?,
            }),
            None => Ok(Plan::Skip),
        }
    };
    match kind.as_str() {
        "tokens" => {
            if tokens.is_empty() {
                return Err("no name=value given".into());
            }
            if tokens.len() > MAX_TOKENS_PER_REPORT {
                return Err(format!("at most {MAX_TOKENS_PER_REPORT} tokens per report"));
            }
            call(terminal_id, "terminal.report_tokens", &|terminal_id| {
                serde_json::to_value(TerminalReportTokens {
                    terminal_id,
                    tokens: tokens.clone(),
                    ttl_s: ttl,
                    source: source.clone().unwrap_or_else(|| DEFAULT_SOURCE.into()),
                })
            })
        }
        "clear" => {
            let source = source.ok_or("--source is required")?;
            call(terminal_id, "terminal.clear_tokens", &|terminal_id| {
                serde_json::to_value(TerminalClearTokens {
                    terminal_id,
                    source: source.clone(),
                })
            })
        }
        "limits" => {
            if account.as_deref().is_some_and(|a| a.trim().is_empty()) {
                return Err("--account must not be empty".into());
            }
            let event = rate_limit_event::parse(input)?;
            if event.windows.is_empty() {
                return Ok(Plan::Note("the event names no limit window"));
            }
            let report = LimitsReport {
                account,
                terminal_id,
                windows: event.windows,
                read_at: event.written_at.unwrap_or(nanos / 1_000_000),
            };
            Ok(Plan::Call {
                method: "limits.report",
                params: params(serde_json::to_value(report))?,
            })
        }
        _ => {
            let status = match state.as_deref() {
                Some("working") => AgentStatus::Working,
                Some("blocked") => AgentStatus::Blocked,
                Some("idle") => AgentStatus::Idle,
                _ => return Err("--state must be working, blocked or idle".into()),
            };
            source.ok_or("--source is required")?;
            let agent = agent
                .filter(|a| !a.is_empty())
                .ok_or("--agent is required")?;
            call(terminal_id, "terminal.report_agent", &|terminal_id| {
                serde_json::to_value(TerminalReportAgent {
                    terminal_id,
                    seq: nanos,
                    status,
                    agent: Some(agent.clone()),
                    session_id: None,
                    model: None,
                    message: None,
                    message_fallback: false,
                    question: None,
                })
            })
        }
    }
}

/// Runs `report`: the process exit code. A server that does not answer or refuses is a note on
/// stderr, never a failure.
pub fn run(args: &[String], env_terminal: Option<String>, socket: PathBuf, stdin: impl Read) -> u8 {
    let mut input = String::new();
    // Only `limits` reads stdin: the others must not wait for it. Unreadable input does not parse.
    if args.first().is_some_and(|a| a == "limits") {
        let _ = stdin.take(MAX_INPUT).read_to_string(&mut input);
    }
    match plan(args, env_terminal, crate::claude::now_nanos(), &input) {
        Err(message) => {
            eprintln!("poimen-server: {message}\n{USAGE}");
            2
        }
        Ok(Plan::Skip) => 0,
        Ok(Plan::Note(why)) => {
            eprintln!("poimen-server: nothing reported: {why}");
            0
        }
        Ok(Plan::Call { method, params }) => {
            if let Err(e) = Client::new(socket).request(method, params) {
                eprintln!("poimen-server: report failed: {e}");
            }
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn a(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| (*s).to_owned()).collect()
    }

    fn params(args: &[&str], env: Option<&str>) -> Result<Plan, String> {
        plan(&a(args), env.map(str::to_owned), 77, "")
    }

    #[test]
    fn tokens_take_the_terminal_from_the_environment() {
        let plan = params(
            &[
                "tokens",
                "--ttl",
                "30",
                "--source",
                "deliver",
                "deliver_step=build",
                "deliver=",
            ],
            Some("t3"),
        )
        .unwrap();
        assert_eq!(
            plan,
            Plan::Call {
                method: "terminal.report_tokens",
                params: json!({"terminal_id":"t3","ttl_s":30,"source":"deliver",
                    "tokens":{"deliver_step":"build","deliver":null}})
            }
        );
    }

    #[test]
    fn an_explicit_terminal_wins_and_the_source_defaults() {
        let Plan::Call { params, .. } =
            params(&["tokens", "--terminal", "t9", "a=b=c"], Some("t3")).unwrap()
        else {
            panic!("expected a call");
        };
        assert_eq!(
            params,
            json!({"terminal_id":"t9","source":"cli","tokens":{"a":"b=c"}})
        );
    }

    #[test]
    fn outside_a_poimen_terminal_nothing_happens() {
        assert_eq!(params(&["tokens", "a=b"], None).unwrap(), Plan::Skip);
        assert_eq!(params(&["tokens", "a=b"], Some("")).unwrap(), Plan::Skip);
        assert_eq!(
            params(&["clear", "--source", "x"], None).unwrap(),
            Plan::Skip
        );
    }

    #[test]
    fn clear_needs_a_source() {
        assert_eq!(
            params(&["clear", "--source", "deliver"], Some("t1")).unwrap(),
            Plan::Call {
                method: "terminal.clear_tokens",
                params: json!({"terminal_id":"t1","source":"deliver"})
            }
        );
        assert!(params(&["clear"], Some("t1")).is_err());
    }

    #[test]
    fn agent_reports_a_state() {
        assert_eq!(
            params(
                &[
                    "agent", "--state", "blocked", "--source", "s", "--agent", "aider"
                ],
                Some("t1")
            )
            .unwrap(),
            Plan::Call {
                method: "terminal.report_agent",
                params: json!({"terminal_id":"t1","seq":77,"status":"blocked","agent":"aider","session_id":null})
            }
        );
        assert!(
            params(
                &["agent", "--state", "done", "--source", "s", "--agent", "x"],
                Some("t1")
            )
            .is_err()
        );
        assert!(params(&["agent", "--state", "idle", "--agent", "x"], Some("t1")).is_err());
        assert!(params(&["agent", "--state", "idle", "--source", "s"], Some("t1")).is_err());
    }

    const WINDOWS: &str = r#"{"five_hour":{"utilization":0.4}}"#;

    fn limits(args: &[&str], env: Option<&str>, input: &str) -> Result<Plan, String> {
        plan(&a(args), env.map(str::to_owned), 5_000_000, input)
    }

    #[test]
    fn limits_send_the_account_the_terminal_and_the_read_time() {
        let window = json!({"window":"five_hour","utilization":0.4});
        let call = |params| Plan::Call {
            method: "limits.report",
            params,
        };
        assert_eq!(
            limits(&["limits"], Some("t3"), WINDOWS).unwrap(),
            call(json!({"terminal_id":"t3","windows":[window],"read_at":5}))
        );
        assert_eq!(
            limits(
                &["limits", "--terminal", "t9", "--account", "work"],
                Some("t3"),
                WINDOWS
            )
            .unwrap(),
            call(json!({"account":"work","terminal_id":"t9","windows":[window],"read_at":5}))
        );
        // Without a terminal it is still sent, and the event's own time wins.
        let event = r#"{"type":"rate_limit_event","written_at":"1970-01-01T00:00:01Z","rate_limit_info":{"unifiedWindows":{"five_hour":{"utilization":0.4}}}}"#;
        assert_eq!(
            limits(&["limits"], None, event).unwrap(),
            call(json!({"windows":[window],"read_at":1000}))
        );
    }

    #[test]
    fn limits_without_windows_report_nothing_and_bad_input_is_an_error() {
        let status = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed"}}"#;
        assert!(matches!(
            limits(&["limits"], None, status).unwrap(),
            Plan::Note(_)
        ));
        assert!(limits(&["limits"], None, "nope").is_err());
        assert!(limits(&["limits", "--account", ""], None, WINDOWS).is_err());
        assert!(limits(&["limits", "x"], None, WINDOWS).is_err());
        assert!(limits(&["limits", "--source", "s"], None, WINDOWS).is_err());
    }

    #[test]
    fn without_a_server_the_report_exits_zero() {
        let dir = crate::test_dir::TestDir::new("report");
        let socket = dir.join("no-such-server/server.sock");
        assert_eq!(run(&a(&["limits"]), None, socket, WINDOWS.as_bytes()), 0);
    }

    #[test]
    fn usage_errors_are_reported_even_outside_a_terminal() {
        for bad in [
            &["tokens"][..],
            &["tokens", "novalue"],
            &["tokens", "bad name=x"],
            &["tokens", "=x"],
            &["tokens", "--ttl", "0", "a=b"],
            &["tokens", "--ttl", "x", "a=b"],
            &["tokens", "--source", "", "a=b"],
            &["tokens", "--terminal"],
            &["tokens", "--state", "idle", "a=b"],
            &["clear", "a=b", "--source", "s"],
            &["nope"],
            &[],
        ] {
            assert!(params(bad, None).is_err(), "{bad:?}");
        }
        let many: Vec<String> = std::iter::once("tokens".to_owned())
            .chain((0..17).map(|i| format!("k{i}=v")))
            .collect();
        assert!(plan(&many, None, 0, "").is_err());
    }
}
