//! The requests of the questions an MCP task polls (#1601, ADR 0021): open a confirmation or a
//! grant request without holding the call, take its answer once, withdraw it.

use std::time::Duration;

use poimen_protocol::{
    AgentConfirm, AgentConfirmOpen, AgentGrantRequest, ConfirmResult, ConfirmTaken, GrantResult,
    GrantTaken, QuestionOpened, QuestionRef, QuestionWithdrawn,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{Client, ClientError, to_value};

fn parse<T: DeserializeOwned>(method: &str, value: Value) -> Result<T, ClientError> {
    serde_json::from_value(value).map_err(|e| ClientError::Protocol(format!("{method}: {e}")))
}

fn millis(wait: Duration) -> Option<u64> {
    Some(u64::try_from(wait.as_millis()).unwrap_or(u64::MAX))
}

impl Client {
    /// `agent.confirm_open`: shows the question in the app for at most `wait` and answers at
    /// once. An older server answers `unknown_method` (see [`ClientError::is_unknown_method`]).
    pub fn open_agent_confirm(
        &self,
        ask: &AgentConfirm,
        context: Value,
        wait: Duration,
    ) -> Result<QuestionOpened<ConfirmResult>, ClientError> {
        let mut ask = ask.clone();
        ask.wait_ms = millis(wait);
        let params = AgentConfirmOpen { ask, context };
        let value = self.request("agent.confirm_open", to_value(&params))?;
        parse("agent.confirm_open", value)
    }

    /// `agent.confirm_take`: the answer of an open confirmation, handed out once.
    pub fn take_agent_confirm(&self, question: &QuestionRef) -> Result<ConfirmTaken, ClientError> {
        let value = self.request("agent.confirm_take", to_value(question))?;
        parse("agent.confirm_take", value)
    }

    /// `agent.confirm_withdraw`: takes the question back from the app.
    pub fn withdraw_agent_confirm(
        &self,
        question: &QuestionRef,
    ) -> Result<QuestionWithdrawn, ClientError> {
        let value = self.request("agent.confirm_withdraw", to_value(question))?;
        parse("agent.confirm_withdraw", value)
    }

    /// `agent.grant_open`: [`Client::request_agent_grant`] that answers at once.
    pub fn open_agent_grant(
        &self,
        params: &AgentGrantRequest,
        wait: Duration,
    ) -> Result<QuestionOpened<GrantResult>, ClientError> {
        let mut params = params.clone();
        params.wait_ms = millis(wait);
        let value = self.request("agent.grant_open", to_value(&params))?;
        parse("agent.grant_open", value)
    }

    /// `agent.grant_take`: the answer of an open grant request, handed out once; a yes makes the
    /// grant.
    pub fn take_agent_grant(&self, question: &QuestionRef) -> Result<GrantTaken, ClientError> {
        let value = self.request("agent.grant_take", to_value(question))?;
        parse("agent.grant_take", value)
    }

    /// `agent.grant_withdraw`: takes the grant request back from the app.
    pub fn withdraw_agent_grant(
        &self,
        question: &QuestionRef,
    ) -> Result<QuestionWithdrawn, ClientError> {
        let value = self.request("agent.grant_withdraw", to_value(question))?;
        parse("agent.grant_withdraw", value)
    }
}
