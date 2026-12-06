//! Wire types of the questions an MCP task waits on (#1601, ADR 0021): `agent.confirm_open` and
//! `agent.grant_open` ask like `agent.confirm` and `agent.grant_request` but answer at once with
//! the id of the open question. The server keeps the question, its answer and a used mark:
//! `*_take` hands the answer out once, `*_withdraw` takes the question back from the app.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{AgentConfirm, ConfirmResult, GrantResult};

/// Params of `agent.confirm_open`: the question of `agent.confirm`, and what the asker runs once
/// it takes the answer (`context`, kept by the server as is and handed back by `agent.confirm_take`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentConfirmOpen {
    #[serde(flatten)]
    pub ask: AgentConfirm,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub context: Value,
}

/// Result of `agent.confirm_open` and `agent.grant_open`: the id of the open question, or the
/// answer when there is nothing to wait for (no app, so `no_app`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(deserialize = "R: Deserialize<'de>"))]
pub struct QuestionOpened<R> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<R>,
}

/// Params of `agent.confirm_take`, `agent.confirm_withdraw`, `agent.grant_take` and
/// `agent.grant_withdraw`: the question, and the terminal that asked it. Any other terminal gets
/// `not_found`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionRef {
    pub id: String,
    pub caller_terminal_id: String,
}

/// Where a kept question is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionState {
    /// Nobody answered yet and the wait is not over.
    Pending,
    /// Answered (or timed out); this take hands out the answer, the only one that does.
    Answered,
    /// A take handed out the answer before: it is never applied again.
    Used,
    /// The asker withdrew the question; it has no answer.
    Withdrawn,
}

/// Result of `agent.confirm_take`. `result`, `asked` and `context` are set only with `answered`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfirmTaken {
    pub state: QuestionState,
    /// When the question was asked and when its wait ends, milliseconds since the epoch.
    pub created_ms: u64,
    pub due_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<ConfirmResult>,
    /// The question as it was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<AgentConfirm>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub context: Value,
}

/// Result of `agent.grant_take`. `result` is set only with `answered`; a yes made the grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantTaken {
    pub state: QuestionState,
    pub created_ms: u64,
    pub due_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<GrantResult>,
}

/// Result of `agent.confirm_withdraw` and `agent.grant_withdraw`: `withdrawn`, or `used` when
/// the answer was handed out already (it stays applied).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionWithdrawn {
    pub state: QuestionState,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AgentWriteAction, ConfirmReason};
    use serde_json::json;

    #[test]
    fn confirm_open_carries_the_question_and_its_context() {
        let open: AgentConfirmOpen = serde_json::from_value(json!({
            "caller_terminal_id": "t1", "action": "start_shell", "space_id": "s2",
            "text": "make", "wait_ms": 5, "context": {"tool": "start_shell"}
        }))
        .unwrap();
        assert_eq!(open.ask.action, AgentWriteAction::StartShell);
        assert_eq!(open.ask.wait_ms, Some(5));
        assert_eq!(open.context["tool"], "start_shell");
        let back = serde_json::to_value(&open).unwrap();
        assert_eq!(back["space_id"], "s2");
        assert_eq!(back["context"]["tool"], "start_shell");
    }

    #[test]
    fn opened_and_taken_parse() {
        let opened: QuestionOpened<ConfirmResult> =
            serde_json::from_value(json!({"pending": "confirm-1"})).unwrap();
        assert_eq!(opened.pending.as_deref(), Some("confirm-1"));
        assert!(opened.result.is_none());
        let settled: QuestionOpened<ConfirmResult> =
            serde_json::from_value(json!({"result": {"approved": false, "reason": "no_app"}}))
                .unwrap();
        assert_eq!(settled.result.unwrap().reason, ConfirmReason::NoApp);

        let taken: ConfirmTaken = serde_json::from_value(json!({
            "state": "answered", "created_ms": 1, "due_ms": 2,
            "result": {"approved": true, "reason": "approved"},
            "asked": {"caller_terminal_id": "t1", "action": "stop_terminal", "space_id": "s2", "text": "x"},
            "context": {"tool": "stop_terminal"}
        }))
        .unwrap();
        assert_eq!(taken.state, QuestionState::Answered);
        assert!(taken.result.unwrap().approved);
        assert_eq!(taken.asked.unwrap().action, AgentWriteAction::StopTerminal);

        let used: GrantTaken =
            serde_json::from_value(json!({"state": "used", "created_ms": 1, "due_ms": 2})).unwrap();
        assert_eq!(used.state, QuestionState::Used);
        let gone: QuestionWithdrawn =
            serde_json::from_value(json!({"state": "withdrawn"})).unwrap();
        assert_eq!(gone.state, QuestionState::Withdrawn);
        let r: QuestionRef =
            serde_json::from_value(json!({"id": "grant-1", "caller_terminal_id": "t1"})).unwrap();
        assert_eq!(r.id, "grant-1");
    }
}
