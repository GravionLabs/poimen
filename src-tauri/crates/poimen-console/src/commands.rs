//! The single-request commands of `poimen` (`ls`, `status`, `new`, `send`, `prompt`, `read`,
//! `close`, `limits`) over `poimen-client`. Output goes to any `Write`; an error carries the exit code.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use poimen_client::agent::{AgentError, PromptResult};
use poimen_client::protocol::{AgentStatus, Space, Tab, Terminal, TerminalCreate, TerminalStatus};
use poimen_client::{Client, ClientError};
use poimen_core::usage::window_label;
use serde_json::{Value, json};

use crate::cli::Request;

/// How long `prompt` waits for the agent to report `working` or `blocked`.
pub const PROMPT_WAIT: Duration = Duration::from_secs(10);

/// A failed command: the message for stderr and the exit code (1; 2 is for usage errors).
#[derive(Debug)]
pub struct Failure(pub String);

impl From<ClientError> for Failure {
    fn from(e: ClientError) -> Self {
        Failure(e.to_string())
    }
}

impl From<AgentError> for Failure {
    fn from(e: AgentError) -> Self {
        Failure(e.to_string())
    }
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        Failure(e.to_string())
    }
}

/// `poimen limits [--json]` (#1513): the answer of the MCP tool `limit_state`, as JSON or a table.
/// `home` has the thresholds and accounts. A gated account is not a failure.
pub fn limits(
    client: &Client,
    home: Option<&Path>,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let state = crate::mcp::limits::state(client, home, None).map_err(Failure)?;
    if json {
        writeln!(out, "{state}")?;
        return Ok(());
    }
    writeln!(
        out,
        "{:<8} {:<16} {:<8} WINDOWS",
        "AGENT", "ACCOUNT", "GATED"
    )?;
    for a in state["accounts"].as_array().into_iter().flatten() {
        let text = |v: &Value| v.as_str().unwrap_or("").to_owned();
        let gated = match &a["gated"] {
            Value::Bool(true) => "yes",
            Value::Bool(false) => "no",
            _ => "unknown",
        };
        let windows: Vec<String> = a["windows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|w| {
                let label = window_label(w["window"].as_str()?);
                Some(format!(
                    "{label} {:.0} %",
                    w["utilization"].as_f64()? * 100.0
                ))
            })
            .collect();
        let mut line = format!(
            "{:<8} {:<16} {gated:<8} {}",
            text(&a["agent"]),
            text(&a["account"]),
            windows.join(", ")
        );
        if let Some(window) = a["gate"]["window"].as_str() {
            let resets = a["gate"]["resetsAt"]
                .as_str()
                .unwrap_or("at an unknown time");
            line.push_str(&format!(" ({} resets {resets})", window_label(window)));
        }
        if let Some(error) = a["error"].as_str() {
            line.push_str(&format!(" ({error})"));
        }
        writeln!(out, "{}", line.trim_end())?;
    }
    Ok(())
}

/// Runs `request` against the server; `wait` is the `prompt` wait.
pub fn run(
    client: &Client,
    request: &Request,
    wait: Duration,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    match request {
        Request::Ls { json } => ls(client, *json, out),
        Request::SpaceNew { .. }
        | Request::SpaceRename { .. }
        | Request::SpaceClose { .. }
        | Request::TabNew { .. }
        | Request::TabRename { .. }
        | Request::TabClose { .. }
        | Request::TabSplit { .. }
        | Request::TabFocus { .. }
        | Request::Close { .. } => crate::space_tab::run(client, request, out),
        Request::Read {
            terminal,
            lines,
            agent,
            json,
        } => read(client, terminal, *lines, *agent, *json, out),
        Request::Status { terminal, json } => status(client, terminal, *json, out),
        Request::New {
            space,
            name,
            command,
        } => {
            let space = find_space(client, space)?;
            let t = client.create_terminal(&TerminalCreate {
                space_id: space.id,
                name: name.clone(),
                command: command.clone(),
                ..Default::default()
            })?;
            writeln!(out, "{}", t.id)?;
            Ok(())
        }
        Request::Send {
            terminal,
            text,
            enter,
        } => {
            let data = if *enter {
                format!("{text}\r")
            } else {
                text.clone()
            };
            client.input(terminal, &data)?;
            Ok(())
        }
        Request::Prompt { terminal, text } => match client.prompt_agent(terminal, text, wait)? {
            PromptResult::Started(status) => {
                writeln!(out, "started: agent is {}", status_word(status))?;
                Ok(())
            }
            PromptResult::Stalled => {
                writeln!(out, "sent, but the agent did not report any activity yet")?;
                Ok(())
            }
            PromptResult::Working => Err(Failure("refused: the agent is working".into())),
            PromptResult::Blocked => Err(Failure(
                "refused: the agent is blocked, waiting for an answer".into(),
            )),
            PromptResult::NoAgent => Err(Failure(format!(
                "refused: no agent has reported in terminal {terminal}"
            ))),
        },
    }
}

/// A space by id, else by exact name (an ambiguous name is an error).
pub(crate) fn find_space(client: &Client, key: &str) -> Result<Space, Failure> {
    let spaces = client.list_spaces()?;
    if let Some(s) = spaces.iter().find(|s| s.id == key) {
        return Ok(s.clone());
    }
    let mut named = spaces.into_iter().filter(|s| s.name == key);
    match (named.next(), named.next()) {
        (Some(s), None) => Ok(s),
        (None, _) => Err(Failure(format!("space `{key}` not found"))),
        (Some(_), Some(_)) => Err(Failure(format!(
            "several spaces are named `{key}`; use the id"
        ))),
    }
}

pub(crate) fn status_word(s: AgentStatus) -> &'static str {
    match s {
        AgentStatus::Idle => "idle",
        AgentStatus::Working => "working",
        AgentStatus::Blocked => "blocked",
        AgentStatus::Done => "done",
        AgentStatus::Error => "error",
        AgentStatus::Gone => "gone",
    }
}

fn state_word(t: &Terminal) -> String {
    match (t.status, t.exit_code) {
        (TerminalStatus::Running, _) => "running".into(),
        (TerminalStatus::Exited, Some(c)) => format!("exited({c})"),
        (TerminalStatus::Exited, None) if t.from_history && t.hibernated.is_some() => {
            "ended(can resume)".into()
        }
        (TerminalStatus::Exited, None) if t.from_history => "ended(history)".into(),
        (TerminalStatus::Exited, None) => "exited".into(),
    }
}

fn agent_word(t: &Terminal) -> String {
    match &t.agent {
        None => "-".into(),
        Some(a) => format!(
            "{}:{}",
            a.agent.as_deref().unwrap_or("agent"),
            status_word(a.status)
        ),
    }
}

fn ls(client: &Client, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let layout = client.list_layout()?;
    let spaces = layout.spaces;
    let terminals = client.list_terminals(None)?;
    if json {
        let list: Vec<Value> = spaces
            .iter()
            .map(|s| {
                let mut v = serde_json::to_value(s).expect("space serializes");
                let own: Vec<&Terminal> = terminals.iter().filter(|t| t.space_id == s.id).collect();
                v["terminals"] = serde_json::to_value(own).expect("terminal serializes");
                let tabs: Vec<&Tab> = layout.tabs.iter().filter(|t| t.space_id == s.id).collect();
                v["tabs"] = serde_json::to_value(tabs).expect("tab serializes");
                v
            })
            .collect();
        writeln!(out, "{}", json!(list))?;
        return Ok(());
    }
    let line = |out: &mut dyn Write, indent: &str, t: &Terminal| {
        writeln!(
            out,
            "{indent}{}  {}  {}  {}",
            t.id,
            t.name,
            state_word(t),
            agent_word(t)
        )
    };
    for s in &spaces {
        writeln!(out, "{}  {}  {}", s.id, s.name, s.cwd)?;
        let own: Vec<&Terminal> = terminals.iter().filter(|t| t.space_id == s.id).collect();
        let mut shown: Vec<&str> = Vec::new();
        for tab in layout.tabs.iter().filter(|t| t.space_id == s.id) {
            writeln!(out, "  tab {}  {}", tab.tab_id, tab.name)?;
            for id in tab.root.terminal_ids() {
                if let Some(t) = own.iter().find(|t| t.id == id) {
                    line(out, "    ", t)?;
                    shown.push(id);
                }
            }
        }
        // Terminals in no tab (ended ones kept as history).
        for t in own.iter().filter(|t| !shown.contains(&t.id.as_str())) {
            line(out, "  ", t)?;
        }
    }
    Ok(())
}

fn status(client: &Client, id: &str, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let t = client
        .list_terminals(None)?
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| Failure(format!("terminal {id} not found")))?;
    if json {
        writeln!(
            out,
            "{}",
            serde_json::to_value(&t).expect("terminal serializes")
        )?;
    } else {
        writeln!(
            out,
            "{}  {}  {}  {}",
            t.id,
            t.name,
            state_word(&t),
            agent_word(&t)
        )?;
        if let Some(m) = t
            .agent
            .as_ref()
            .and_then(|a| a.message.as_deref())
            .and_then(poimen_protocol::clean_message)
        {
            writeln!(out, "message: {m}")?;
        }
    }
    Ok(())
}

fn read(
    client: &Client,
    terminal: &str,
    lines: Option<usize>,
    agent: bool,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    if !client
        .list_terminals(None)?
        .iter()
        .any(|t| t.id == terminal)
    {
        return Err(Failure(format!("terminal {terminal} not found")));
    }
    let (answer, field) = if agent {
        (crate::mcp::agent_text(client, terminal), "message")
    } else {
        (crate::mcp::screen_text(client, terminal, lines), "text")
    };
    let answer = answer.map_err(Failure)?;
    if json {
        writeln!(out, "{answer}")?;
        return Ok(());
    }
    if let Some(note) = answer["note"].as_str() {
        eprintln!("poimen: {note}");
    }
    let text = printable(answer[field].as_str().unwrap_or_default());
    if !text.is_empty() {
        writeln!(out, "{}", text.trim_end_matches('\n'))?;
    }
    Ok(())
}

/// `text` without the control characters that would steer the reader's terminal; lines and tabs
/// stay. An agent's message is not ours to trust.
fn printable(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

#[cfg(test)]
mod state_word_tests {
    use super::*;

    #[test]
    fn a_read_text_keeps_lines_and_tabs_and_no_other_control() {
        assert_eq!(printable("a\u{1b}]0;x\u{7}\n\tb\r"), "a]0;x\n\tb");
    }

    fn ended(extra: serde_json::Value) -> Terminal {
        let mut t = serde_json::json!({"id":"t1","space_id":"s1","name":"claude","cwd":"/","cols":80,"rows":24,"status":"exited","from_history":true});
        t.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(t).unwrap()
    }

    #[test]
    fn an_ended_terminal_says_whether_it_can_resume() {
        assert_eq!(state_word(&ended(serde_json::json!({}))), "ended(history)");
        let resumable =
            ended(serde_json::json!({"hibernated":{"agent":"claude","session_id":"s","since":1}}));
        assert_eq!(state_word(&resumable), "ended(can resume)");
    }
}
