//! The [`AgentBackend`] of the poimen-server backend.

use super::*;
use crate::backend::AgentBackend;

impl AgentBackend for PoimenBackend {
    fn mark_seen(&self, terminal_id: &str) -> Result<(), String> {
        self.client.mark_seen(terminal_id).map_err(text)
    }

    /// Runs the agent in the terminal (`agent_start.rs`); a name renames the terminal, without one
    /// the terminal keeps its name.
    fn agent_start(
        &self,
        terminal_id: &str,
        kind: &str,
        name: Option<&str>,
        args: &[String],
        account: Option<&crate::backend::AccountChoice>,
        under: &str,
    ) -> Result<(), String> {
        agent_start::start(self, terminal_id, kind, args, account, under)?;
        match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(name) => self.agent_rename(terminal_id, Some(name)),
            None => Ok(()),
        }
    }

    /// The agent's name is the name of its terminal; a blank name restores the default.
    fn agent_rename(&self, target: &str, name: Option<&str>) -> Result<(), String> {
        self.rename_terminal(target, name)
    }

    fn agent_prompt(&self, target: &str, text: &str) -> PromptOutcome {
        let failed = |message: &str| PromptOutcome::Failed {
            message: message.into(),
        };
        match self.client.prompt_agent(target, text, agent::PROMPT_WAIT) {
            Ok(PromptResult::Started(status)) => PromptOutcome::Started {
                status: status_name(status).into(),
            },
            Ok(PromptResult::Stalled) => PromptOutcome::Stalled,
            Ok(PromptResult::Blocked) => PromptOutcome::Blocked,
            Ok(PromptResult::Working) => failed("the agent is working; wait until it is idle"),
            Ok(PromptResult::NoAgent) => agent_start::prompt_unreported(self, target, text),
            Err(e) => failed(&e.to_string()),
        }
    }

    fn agent_answer(
        &self,
        target: &str,
        question_id: &str,
        choice: &str,
    ) -> Result<wire::AgentAnswerResult, String> {
        self.client
            .answer_agent(target, question_id, choice)
            .map_err(crate::space_status::error_text)
    }

    fn agent_confirm_answer(&self, id: &str, approve: bool) -> Result<(), String> {
        self.client.answer_agent_confirm(id, approve).map_err(text)
    }

    fn agent_grant_answer(&self, answer: &wire::AgentGrantAnswer) -> Result<(), String> {
        self.client.answer_agent_grant(answer).map_err(text)
    }

    fn agent_grant_revoke(&self, id: &str) -> Result<(), String> {
        let revoke = wire::AgentGrantRevoke {
            id: Some(id.to_owned()),
            caller_terminal_id: None,
        };
        self.client
            .revoke_agent_grant(&revoke)
            .map(drop)
            .map_err(text)
    }

    fn agent_grants(&self) -> Result<wire::AgentGrants, String> {
        self.client.agent_grants().map_err(text)
    }

    fn agent_session(&self, terminal_id: &str) -> Result<Option<AgentSession>, String> {
        let terminals = self.client.list_terminals(None).map_err(text)?;
        Ok(terminals
            .iter()
            .find(|t| t.id == terminal_id)
            .and_then(|t| {
                let agent = t.agent.as_ref()?;
                // Behind a program's own status (OSC 7501) the hooks name the agent (#1896).
                crate::agent_session::session_of(
                    t.hook_agent_kind(),
                    agent.session_id.as_deref(),
                    &t.cwd,
                )
            }))
    }

    fn agent_transcript(
        &self,
        request: &wire::AgentTranscript,
    ) -> Result<wire::AgentTranscriptResult, String> {
        self.client.agent_transcript_with(request).map_err(text)
    }
}
