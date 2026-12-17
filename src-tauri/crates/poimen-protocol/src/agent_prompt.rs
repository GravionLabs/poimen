//! `agent.prompt` (#1988, ADR 0037): the server types a prompt to the agent of a terminal, the one
//! write a paired phone may make. Text the harness would read as terminal input or a command is
//! refused with `invalid_params`; the agent's state refuses with [`PromptRefusal`].
//! `agent.answer` (#1989) answers the open question of an agent with one of its choices.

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

/// `agent.answer`: selects `choice` of the open question `question_id` of the terminal's agent.
/// Answers [`AgentAnswerResult`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentAnswer {
    pub terminal_id: String,
    pub question_id: String,
    pub choice: String,
}

/// Whether the choice was selected; `refused` says why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentAnswerResult {
    pub answered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<AnswerRefusal>,
}

/// Why no answer was typed; nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerRefusal {
    /// No open question has that id: answered, replaced, or the agent left `blocked`; or the
    /// screen does not show its dialog, which closes it (#2060).
    Stale,
    /// Input reached the terminal after the question was asked: the screen may show another
    /// dialog than the question.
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

    #[test]
    fn the_answer_has_the_documented_shape() {
        let refused = AgentAnswerResult {
            answered: false,
            refused: Some(AnswerRefusal::Stale),
        };
        assert_eq!(
            serde_json::to_value(&refused).unwrap(),
            json!({"answered": false, "refused": "stale"})
        );
        let params: AgentAnswer = serde_json::from_value(
            json!({"terminal_id": "t1", "question_id": "q1", "choice": "deny"}),
        )
        .unwrap();
        assert_eq!(params.choice, "deny");
    }
}
