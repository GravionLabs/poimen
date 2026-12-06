//! Wire types of the worktree start rule (ADR 0026, #1554): once the user allowed it, `start_agent`
//! of `poimen mcp` on a new worktree needs no confirmation and no grant. The server holds the
//! setting, asks the question once, counts the agents against the limit and knows which workers a
//! terminal may prompt and stop.

use serde::{Deserialize, Serialize};

/// The most agents started by the rule that one terminal runs at once, unless the user set another.
pub const WORKTREE_START_DEFAULT_LIMIT: u32 = 4;

/// What the user chose for worktree starts (`agents.worktreeStarts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeStartMode {
    /// Not chosen yet: the first worktree start of an agent asks.
    #[default]
    Unset,
    /// Worktree starts on a new worktree need no confirmation, up to the limit.
    Allow,
    /// Worktree starts ask per call.
    Ask,
}

/// Result of `agent.worktree_rule` and `agent.worktree_rule_ask`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeRuleState {
    pub mode: WorktreeStartMode,
    pub limit: u32,
    /// The agents counted against the limit of the caller's chain that still run.
    pub running: u32,
    /// `agents.crossSpaceStarts` is `"allow"` (ADR 0034). Absent from an older server: ask.
    #[serde(default)]
    pub cross_space: bool,
}

/// The reason a start over the limit is refused with. The limit counts the agents started without
/// asking on a worktree (ADR 0026) and in another space (ADR 0034).
pub fn worktree_limit_refusal(limit: u32, running: u32) -> String {
    format!(
        "refused: the limit of {limit} agents started without asking is reached \
         ({running} are running; setting agents.worktreeStartLimit); wait for one to finish or \
         close its terminal with stop_terminal"
    )
}

/// Params of `agent.worktree_rule`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentWorktreeRule {
    pub caller_terminal_id: String,
}

/// Params of `agent.worktree_rule_ask`: asks the user, through a connected app, whether worktree
/// starts need no confirmation. Nothing is asked once the setting is chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentWorktreeRuleAsk {
    pub caller_terminal_id: String,
    /// The space whose repository the first start targets.
    pub space_id: String,
    /// The command line of that start, with its prompt, shown as is.
    pub text: String,
    /// Default and cap [`crate::CONFIRM_WAIT_MS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u64>,
}

/// Params of `agent.worktree_rule_answer`: the app's answer to an
/// [`crate::Event::AgentWorktreeRuleRequested`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentWorktreeRuleAnswer {
    pub id: String,
    pub allow: bool,
    /// The limit the user set with a yes; at least 1. Absent keeps the current one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// Params of `agent.worktree_register`: `poimen mcp` names the terminal it made for an agent,
/// before the agent starts. With `by_rule` the start was allowed by the rule: it is refused over
/// the limit, and the caller may then prompt and stop it. Without it the terminal only counts
/// against the limit when the caller itself is a worker of a chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentWorktreeRegister {
    pub caller_terminal_id: String,
    pub terminal_id: String,
    #[serde(default)]
    pub by_rule: bool,
    /// With `by_rule`: the start is under the cross-space setting (ADR 0034, `start_agent` or
    /// `start_shell` without a worktree) and not under the worktree setting.
    #[serde(default)]
    pub cross_space: bool,
    /// With `by_rule`: the terminal is the caller's own to prompt and stop but does not count
    /// against the limit (a shell of `start_shell`).
    #[serde(default)]
    pub uncounted: bool,
}

/// Params of `agent.worktree_owned`: whether the caller started the terminal by the rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentWorktreeOwned {
    pub caller_terminal_id: String,
    pub terminal_id: String,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Event, ServerLine, parse_server_line};

    #[test]
    fn the_state_and_the_params_have_these_shapes() {
        let s: WorktreeRuleState =
            serde_json::from_value(json!({"mode": "unset", "limit": 4, "running": 0})).unwrap();
        assert_eq!(s.mode, WorktreeStartMode::Unset);
        assert!(!s.cross_space, "absent asks");
        let s: WorktreeRuleState = serde_json::from_value(
            json!({"mode": "ask", "limit": 4, "running": 1, "cross_space": true}),
        )
        .unwrap();
        assert!(s.cross_space);
        assert_eq!(
            serde_json::to_value(WorktreeStartMode::Allow).unwrap(),
            "allow"
        );
        assert_eq!(serde_json::to_value(WorktreeStartMode::Ask).unwrap(), "ask");
        let get: AgentWorktreeRule =
            serde_json::from_value(json!({"caller_terminal_id": "t1"})).unwrap();
        assert_eq!(get.caller_terminal_id, "t1");
        let ask: AgentWorktreeRuleAsk = serde_json::from_value(
            json!({"caller_terminal_id": "t1", "space_id": "s1", "text": "claude go"}),
        )
        .unwrap();
        assert_eq!(ask.wait_ms, None);
        let no: AgentWorktreeRuleAnswer =
            serde_json::from_value(json!({"id": "w1", "allow": false})).unwrap();
        assert_eq!(no.limit, None);
        let register: AgentWorktreeRegister =
            serde_json::from_value(json!({"caller_terminal_id": "t1", "terminal_id": "t2"}))
                .unwrap();
        assert!(!register.by_rule, "absent claims nothing");
        assert!(!register.cross_space && !register.uncounted);
        let shell: AgentWorktreeRegister = serde_json::from_value(json!({
            "caller_terminal_id": "t1", "terminal_id": "t2",
            "by_rule": true, "cross_space": true, "uncounted": true
        }))
        .unwrap();
        assert!(shell.by_rule && shell.cross_space && shell.uncounted);
        let owned: AgentWorktreeOwned =
            serde_json::from_value(json!({"caller_terminal_id": "t1", "terminal_id": "t2"}))
                .unwrap();
        assert_eq!(owned.terminal_id, "t2");
    }

    #[test]
    fn the_question_events_parse() {
        let line = json!({"event": "agent.worktree_rule_requested", "data": {
            "id": "w1", "caller_terminal_id": "t1", "caller_name": "lead",
            "space_name": "repo", "repository": "/src/repo", "text": "claude go",
            "limit": 4, "wait_ms": 60000
        }});
        let ServerLine::Event(Event::AgentWorktreeRuleRequested {
            repository, limit, ..
        }) = parse_server_line(&line.to_string()).unwrap()
        else {
            panic!("not the question");
        };
        assert_eq!((repository.as_str(), limit), ("/src/repo", 4));
        let line = json!({"event": "agent.worktree_rule_resolved", "data": {"id": "w1"}});
        assert!(matches!(
            parse_server_line(&line.to_string()).unwrap(),
            ServerLine::Event(Event::AgentWorktreeRuleResolved { .. })
        ));
    }

    #[test]
    fn the_refusal_names_the_limit() {
        assert!(worktree_limit_refusal(4, 4).contains("limit of 4 agents"));
    }
}
