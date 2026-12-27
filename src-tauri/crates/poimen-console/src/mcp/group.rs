//! `prompt_agent {to, text}` (#1348): one prompt for a group of agents in the caller's own space.
//! Every prompt goes through the single-terminal `prompt_agent`, so its rules, its announcement
//! and its answer hold per terminal.

use poimen_client::Client;
use poimen_client::protocol::{AgentStatus, Terminal, TerminalStatus};
use serde_json::{Value, json};

use super::prompt::{check_text, prompt_agent};
use super::{Env, Fail, server_error, text_arg};

/// Who of the other agents in the caller's space a `to` address names.
#[derive(Debug, PartialEq, Eq)]
enum Group<'a> {
    All,
    Idle,
    /// The agents of one kind (a harness id), e.g. `codex`.
    Kind(&'a str),
}

impl<'a> Group<'a> {
    fn parse(to: &'a str) -> Option<Self> {
        match to.strip_prefix('@')? {
            "" => None,
            "all" => Some(Group::All),
            "idle" => Some(Group::Idle),
            kind => Some(Group::Kind(kind)),
        }
    }

    /// Whether the agent is addressed. `@idle` addresses every agent and prompts only the free
    /// ones, so the busy ones show as skipped.
    fn names(&self, kind: &str) -> bool {
        match self {
            Group::All | Group::Idle => true,
            Group::Kind(wanted) => kind == *wanted,
        }
    }

    /// Why an addressed agent is not prompted, `None` when it is.
    fn skip(&self, status: AgentStatus, hibernated: bool) -> Option<&'static str> {
        // The agent process of a hibernated terminal is stopped: the text would reach the shell.
        if hibernated {
            return Some("hibernated");
        }
        match status {
            AgentStatus::Working => Some("working"),
            AgentStatus::Blocked => Some("blocked"),
            AgentStatus::Gone => Some("gone"),
            AgentStatus::Error if *self == Group::Idle => Some("error"),
            AgentStatus::Idle | AgentStatus::Done | AgentStatus::Error => None,
        }
    }
}

/// `prompt_agent {to, text, space?}`: prompts every matching agent of the caller's space except
/// the caller, one result per prompted terminal; the others are listed as skipped.
pub(super) fn prompt_group(client: &Client, env: &Env, args: &Value) -> Result<Value, Fail> {
    if args.get("terminal").is_some_and(|t| !t.is_null()) {
        return Err(Fail::Tool("give `terminal` or `to`, not both".into()));
    }
    let to = text_arg(args, "to").unwrap_or_default();
    let group = Group::parse(to).ok_or_else(|| {
        Fail::Tool("`to` must be `@all`, `@idle` or `@<agent kind>`, e.g. `@codex`".into())
    })?;
    let text =
        text_arg(args, "text").ok_or_else(|| Fail::Tool("missing argument `text`".into()))?;
    // Once for the group, so a refused text prompts nobody and lists nobody.
    check_text(text)?;
    let Some(caller) = env.terminal_id.filter(|i| !i.is_empty()) else {
        return Err(Fail::Tool(
            "refused: this agent does not run in a poimen terminal (POIMEN_TERMINAL_ID is not \
             set), so there is no own space with a group to prompt"
                .into(),
        ));
    };
    let terminals = client.list_terminals(None).map_err(server_error)?;
    let space = terminals
        .iter()
        .find(|t| t.id == caller)
        .map(|t| t.space_id.as_str())
        .ok_or_else(|| Fail::Tool(format!("terminal {caller} is not known to the server")))?;
    if args
        .get("space")
        .is_some_and(|s| !s.is_null() && s.as_str() != Some(space))
    {
        return Err(Fail::Tool(format!(
            "refused: a group resolves only in your own space ({space}); prompt a terminal of \
             another space by its id (`terminal`)"
        )));
    }
    let mut results = Vec::new();
    let mut skipped = Vec::new();
    for t in terminals
        .iter()
        .filter(|t| t.space_id == space && t.id != caller && t.status != TerminalStatus::Exited)
    {
        let hibernated = t.hibernated.is_some();
        // Only hook agents are targets: in a terminal whose only status is a program's own report
        // (OSC 7501) the text would run in the shell.
        let Some(kind) = kind_of(t) else { continue };
        let status = t.agent.as_ref().map_or(AgentStatus::Gone, |a| a.status);
        // An agent that ended is no agent any more; a hibernated one is listed.
        if (status == AgentStatus::Gone && !hibernated) || !group.names(kind) {
            continue;
        }
        match group.skip(status, hibernated) {
            Some(reason) => {
                let mut entry = entry(t);
                entry["reason"] = json!(reason);
                skipped.push(entry);
            }
            None => results.push(prompted(client, env, t, text)),
        }
    }
    Ok(json!({"to": to, "space": space, "results": results, "skipped": skipped}))
}

/// The kind of the agent a group can address in the terminal, also of a hibernated one whose
/// process is stopped. The visible `agent` may be a program's report and name something else.
pub(super) fn kind_of(t: &Terminal) -> Option<&str> {
    match &t.hibernated {
        Some(h) => Some(&h.agent),
        None => t.hook_agent_kind(),
    }
}

fn entry(t: &Terminal) -> Value {
    json!({
        "terminal": t.id,
        "name": t.name,
        "agent": kind_of(t),
        "status": t.agent.as_ref().map(|a| a.status),
    })
}

/// The result of one prompt: the answer of the single-terminal call, or why it failed (e.g. the
/// agent started to work meanwhile); a failure does not stop the others.
fn prompted(client: &Client, env: &Env, t: &Terminal, text: &str) -> Value {
    let mut result = entry(t);
    match prompt_agent(client, env, &json!({"terminal": t.id, "text": text})) {
        Ok(answer) => {
            if let (Some(into), Value::Object(from)) = (result.as_object_mut(), answer) {
                into.extend(from);
            }
        }
        Err(e) => {
            result["sent"] = json!(false);
            if let Fail::Tool(message) = e {
                result["error"] = json!(message);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_parse() {
        assert_eq!(Group::parse("@all"), Some(Group::All));
        assert_eq!(Group::parse("@idle"), Some(Group::Idle));
        assert_eq!(Group::parse("@codex"), Some(Group::Kind("codex")));
        assert_eq!(Group::parse("@"), None);
        assert_eq!(Group::parse("t1"), None);
    }

    #[test]
    fn idle_takes_only_done_and_idle() {
        use AgentStatus::*;
        for status in [Idle, Done] {
            assert_eq!(Group::Idle.skip(status, false), None);
        }
        for status in [Working, Blocked, Error, Gone] {
            assert!(Group::Idle.skip(status, false).is_some());
        }
        // As the single prompt, the other groups reach an agent in error.
        assert_eq!(Group::All.skip(Error, false), None);
        assert_eq!(Group::All.skip(Done, true), Some("hibernated"));
    }
}
