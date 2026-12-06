//! The requests of the worktree start rule (ADR 0026, #1554), and the check a worktree start
//! makes against it.

use std::time::Duration;

use poimen_protocol::{
    AgentWorktreeOwned, AgentWorktreeRegister, AgentWorktreeRule, AgentWorktreeRuleAnswer,
    AgentWorktreeRuleAsk, WorktreeRuleState, WorktreeStartMode, worktree_limit_refusal,
};
use serde_json::Value;

use crate::{Client, ClientError, REQUEST_TIMEOUT, to_value};

fn state(method: &str, value: Value) -> Result<WorktreeRuleState, ClientError> {
    serde_json::from_value(value).map_err(|e| ClientError::Protocol(format!("{method}: {e}")))
}

impl Client {
    /// `agent.worktree_rule`: the setting and what counts against the caller's limit.
    pub fn worktree_rule(&self, caller: &str) -> Result<WorktreeRuleState, ClientError> {
        let params = AgentWorktreeRule {
            caller_terminal_id: caller.to_owned(),
        };
        let value = self.request("agent.worktree_rule", to_value(&params))?;
        state("agent.worktree_rule", value)
    }

    /// `agent.worktree_rule_ask`: asks the user once, at most `wait`; also waits for a question
    /// another start has open.
    pub fn ask_worktree_rule(
        &self,
        params: &AgentWorktreeRuleAsk,
        wait: Duration,
    ) -> Result<WorktreeRuleState, ClientError> {
        let mut params = params.clone();
        params.wait_ms = Some(u64::try_from(wait.as_millis()).unwrap_or(u64::MAX));
        let value = self.request_within(
            "agent.worktree_rule_ask",
            to_value(&params),
            wait * 2 + REQUEST_TIMEOUT,
        )?;
        state("agent.worktree_rule_ask", value)
    }

    /// `agent.worktree_rule_answer`: the app's answer.
    pub fn answer_worktree_rule(
        &self,
        answer: &AgentWorktreeRuleAnswer,
    ) -> Result<(), ClientError> {
        self.request("agent.worktree_rule_answer", to_value(answer))
            .map(drop)
    }

    /// `agent.worktree_register`: counts a terminal made for an agent; an error is a refusal.
    pub fn register_worktree_worker(
        &self,
        params: &AgentWorktreeRegister,
    ) -> Result<(), ClientError> {
        self.request("agent.worktree_register", to_value(params))
            .map(drop)
    }

    /// Whether `caller` started `terminal` by the rule; a server that does not say is a no.
    pub fn owns_worktree_worker(&self, caller: &str, terminal: &str) -> bool {
        let params = AgentWorktreeOwned {
            caller_terminal_id: caller.to_owned(),
            terminal_id: terminal.to_owned(),
        };
        self.request("agent.worktree_owned", to_value(&params))
            .is_ok_and(|v| v.get("owned").and_then(Value::as_bool) == Some(true))
    }
}

/// Whether the rule allows the worktree start of `ask` without a question, asking the user the
/// first question when the setting is not chosen yet. `Ok(false)`: ask per call, also when the
/// server does not know the rule. `Err`: over the limit, with the reason; nobody is asked.
pub(super) fn allows_start(
    client: &Client,
    ask: &AgentWorktreeRuleAsk,
    wait: Duration,
) -> Result<bool, String> {
    let Ok(mut state) = client.worktree_rule(&ask.caller_terminal_id) else {
        return Ok(false);
    };
    if state.mode == WorktreeStartMode::Unset {
        let Ok(answered) = client.ask_worktree_rule(ask, wait) else {
            return Ok(false);
        };
        state = answered;
    }
    if state.mode != WorktreeStartMode::Allow {
        return Ok(false);
    }
    if state.running >= state.limit {
        return Err(worktree_limit_refusal(state.limit, state.running));
    }
    Ok(true)
}

/// Whether `agents.crossSpaceStarts` lets the caller start without a question (ADR 0034).
/// `Ok(false)`: ask per call, also when the server does not know the setting. `Err`: an agent
/// start over the shared limit, with the reason; nobody is asked.
pub(super) fn allows_cross_space(
    client: &Client,
    caller: &str,
    agent: bool,
) -> Result<bool, String> {
    let Ok(state) = client.worktree_rule(caller) else {
        return Ok(false);
    };
    if !state.cross_space {
        return Ok(false);
    }
    if agent && state.running >= state.limit {
        return Err(worktree_limit_refusal(state.limit, state.running));
    }
    Ok(true)
}
