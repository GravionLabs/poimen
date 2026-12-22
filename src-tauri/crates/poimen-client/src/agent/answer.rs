//! `agent.answer` (#1989): one of the choices of an agent's open question.

use poimen_protocol::{AgentAnswer, AgentAnswerResult};

use crate::{Client, ClientError, to_value};

impl Client {
    /// Selects `choice` of the open question `question_id` of the terminal's agent. A refusal
    /// (`stale`, `draft`, `no_agent`) is a result, not an error; an older server answers
    /// `unknown_method` (see [`ClientError::is_unknown_method`]).
    pub fn answer_agent(
        &self,
        terminal_id: &str,
        question_id: &str,
        choice: &str,
    ) -> Result<AgentAnswerResult, ClientError> {
        let params = to_value(&AgentAnswer {
            terminal_id: terminal_id.to_owned(),
            question_id: question_id.to_owned(),
            choice: choice.to_owned(),
        });
        self.typed("agent.answer", params, None)
    }
}
