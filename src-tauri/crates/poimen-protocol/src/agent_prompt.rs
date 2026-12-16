//! `agent.prompt` (#1988, ADR 0037): the server types a prompt to the agent of a terminal, the one
//! write a paired phone may make. Text the harness would read as terminal input or a command is
//! refused with `invalid_params`; the agent's state refuses with [`PromptRefusal`].

use serde::{Deserialize, Serialize};

/// `agent.prompt`: types `text` and Enter (CR) into the terminal when its agent waits for a
/// prompt. Answers [`AgentPromptResult`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentPrompt {
    pub terminal_id: String,
    pub text: String,
}

/// Whether the prompt was typed; `refused` says why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentPromptResult {
    pub sent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<PromptRefusal>,
}

/// Why the agent's state took no prompt; nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptRefusal {
    /// The agent works on a turn.
    Working,
    /// The agent waits at a dialog.
    Blocked,
    /// The input box holds unsent text (a client's draft or typed input) the prompt would submit.
    Draft,
    /// No agent runs in the terminal (none reported, `gone`, or hibernated).
    NoAgent,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_result_has_the_documented_shape() {
        let refused = AgentPromptResult {
            sent: false,
            refused: Some(PromptRefusal::NoAgent),
        };
        assert_eq!(
            serde_json::to_value(&refused).unwrap(),
            json!({"sent": false, "refused": "no_agent"})
        );
        let sent = AgentPromptResult {
            sent: true,
            refused: None,
        };
        assert_eq!(serde_json::to_value(&sent).unwrap(), json!({"sent": true}));
        let params: AgentPrompt =
            serde_json::from_value(json!({"terminal_id": "t1", "text": "hi"})).unwrap();
        assert_eq!(params.text, "hi");
    }
}
