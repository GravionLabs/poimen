//! `prompt_agent` (#615) and `wait_agent` (#979): give an agent an assignment and wait for it.
//! Each assignment has a dispatch id (#1347) that both answers name.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::agent::{self, PromptResult, Watched};
use poimen_client::protocol::AgentWriteAction;
use poimen_client::protocol::prompt_text::hidden_char;
use serde_json::{Value, json};

use super::write::own_allowance;
use super::{
    Env, Fail, WAIT_DEFAULT_S, WAIT_MAX_S, agent_error, announce, authorize, group, is_final,
    limit_gate, owns, report, runs, server_error, status_of, text_arg,
};

/// Why `wait_agent` or `wait_any` right after a stalled prompt may still see the previous turn.
const STALLED: &str = "the prompt was typed, but the agent started no turn in time: its status is \
     still that of the previous turn; check with read_terminal whether the text waits in its input";

/// Refuses a `text` that must not be typed for an agent (#2521): one with a character a reader
/// cannot see (`prompt_text`; newline and tab are allowed) or a shell-mode line. A leading `/`
/// stays allowed. Called before anything else is checked, asked or typed.
pub(super) fn check_text(text: &str) -> Result<(), Fail> {
    if let Some(hidden) = hidden_char(text) {
        let kind = match hidden.is_control() {
            true => "control character",
            false => "invisible format character",
        };
        return Err(Fail::Tool(format!(
            "refused: `text` holds the {kind} U+{:04X} at position {}; send the text again without \
             it",
            u32::from(hidden.ch),
            hidden.position
        )));
    }
    if text.trim_start().starts_with('!') {
        return Err(Fail::Tool(
            "refused: `text` starts with `!`, which a harness runs as a shell command; send a \
             prompt that does not start with it"
                .into(),
        ));
    }
    Ok(())
}

/// `prompt_agent {terminal, text}`: types the prompt into the agent of the terminal, refused for a
/// text `check_text` refuses and while that agent is working or blocked.
pub(super) fn prompt_agent(client: &Client, env: &Env, args: &Value) -> Result<Value, Fail> {
    let terminal = text_arg(args, "terminal")
        .ok_or_else(|| Fail::Tool("missing argument `terminal`".into()))?;
    let text =
        text_arg(args, "text").ok_or_else(|| Fail::Tool("missing argument `text`".into()))?;
    check_text(text)?;
    let terminals = client.list_terminals(None).map_err(server_error)?;
    let target = terminals
        .iter()
        .find(|t| t.id == terminal)
        .ok_or_else(|| Fail::Tool(format!("terminal {terminal} not found")))?;
    let space_id = target.space_id.clone();
    // Before the user is asked and before anything is typed, slash commands included (#1804).
    if let Some(kind) = group::kind_of(target) {
        let argv = [kind.to_owned()];
        limit_gate::check(client, env, &argv, target.account.as_deref())?;
    }
    let allowed = if owns(client, env, terminal) {
        own_allowance(client, env, &space_id)?
    } else {
        authorize(
            client,
            env,
            &space_id,
            AgentWriteAction::PromptAgent,
            Some(terminal),
            text,
            false,
        )?
    };
    // The dispatch is made only once the agent can take the prompt: a refused prompt leaves the
    // running assignment current. A slash command is typed as it is and is no assignment.
    let mut dispatch = None;
    let result = client
        .prompt_agent_with(terminal, crate::commands::PROMPT_WAIT, || {
            if text.trim_start().starts_with('/') {
                return Ok(text.to_owned());
            }
            let (id, typed) = report::dispatched(client, terminal, text, " ")?;
            dispatch = Some(id);
            Ok(typed)
        })
        .map_err(agent_error)?;
    match result {
        PromptResult::Started(status) => {
            announce(
                client,
                env,
                &space_id,
                AgentWriteAction::PromptAgent,
                Some(terminal),
                text,
                allowed.clone(),
            );
            Ok(
                json!({"terminal": terminal, "sent": true, "started": true, "status": status, "dispatch": dispatch}),
            )
        }
        PromptResult::Stalled => {
            announce(
                client,
                env,
                &space_id,
                AgentWriteAction::PromptAgent,
                Some(terminal),
                text,
                allowed.clone(),
            );
            Ok(json!({
                "terminal": terminal,
                "sent": true,
                "started": false,
                "status": null,
                "dispatch": dispatch,
                "note": STALLED,
            }))
        }
        PromptResult::Working => Err(Fail::Tool(
            "refused: the agent is working; prompt it when it is idle".into(),
        )),
        PromptResult::Blocked => Err(Fail::Tool(
            "refused: the agent is blocked at a dialog; the user must answer it".into(),
        )),
        PromptResult::NoAgent => Err(Fail::Tool(
            "refused: no agent reported in that terminal".into(),
        )),
    }
}

fn wait_result(terminal: &str, watched: &Watched) -> Value {
    let status = status_of(watched.status, watched.running);
    let mut v = json!({"terminal": terminal, "status": status, "timed_out": watched.timed_out});
    if let (Some(m), Some(o)) = (&watched.message, v.as_object_mut()) {
        o.insert("message".into(), json!(m));
    }
    if let (Some(code), Some(o)) = (watched.exit_code, v.as_object_mut()) {
        o.insert("exit_code".into(), json!(code));
    }
    v
}

/// `wait_agent {terminal, timeout_s?}`: returns when the agent is done, blocked, in error or gone
/// (also: the terminal is closed or its process ended), or at the timeout. A terminal started with
/// a command is waited for until it exits while it reports no agent status (#2304). It subscribes to the
/// server's events before it reads the status, so no change is missed, and never polls. A set
/// `cancel` ends it with an error, before the report counts as read.
pub(super) fn wait_agent(
    client: &Client,
    args: &Value,
    cancel: &AtomicBool,
) -> Result<Value, Fail> {
    runs::only_keys(args, &["terminal", "timeout_s"])?;
    let terminal = text_arg(args, "terminal")
        .ok_or_else(|| Fail::Tool("missing argument `terminal`".into()))?;
    let seconds = args
        .get("timeout_s")
        .and_then(Value::as_f64)
        .filter(|s| s.is_finite() && *s >= 0.0)
        .unwrap_or(WAIT_DEFAULT_S)
        .min(WAIT_MAX_S);
    let deadline = Instant::now() + Duration::from_secs_f64(seconds);
    // The assignment current when the wait starts is the one waited for (#1347).
    let dispatch = client
        .list_terminals(None)
        .map_err(server_error)?
        .into_iter()
        .find(|t| t.id == terminal)
        .and_then(|t| t.dispatch);
    let watched = agent::watch_exit_until(client, terminal, Some(deadline), cancel, is_final)
        .map_err(server_error)?
        .ok_or_else(|| Fail::Tool(format!("terminal {terminal} not found")))?;
    if cancel.load(Ordering::Relaxed) {
        return Err(Fail::Tool("the wait was cancelled".into()));
    }
    let mut answer = wait_result(terminal, &watched);
    answer["dispatch"] = json!(dispatch);
    Ok(answer)
}
