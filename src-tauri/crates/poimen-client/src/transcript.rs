//! `agent.transcript` (#698) of the [`Client`].

use poimen_protocol::{AgentTranscript, AgentTranscriptResult};

use crate::{Client, ClientError, to_value};

impl Client {
    /// `agent.transcript`: the updates the agent transcript of `terminal_id` gained since the
    /// last call of `follower` (all of them for the first call or with `restart`). A server that
    /// predates it answers `unknown_method`.
    pub fn agent_transcript(
        &self,
        terminal_id: &str,
        follower: &str,
        restart: bool,
    ) -> Result<AgentTranscriptResult, ClientError> {
        self.agent_transcript_with(&AgentTranscript {
            terminal_id: terminal_id.to_owned(),
            follower: follower.to_owned(),
            restart,
            main_entries: false,
        })
    }

    /// [`agent_transcript`](Self::agent_transcript) with every option of the request.
    pub fn agent_transcript_with(
        &self,
        request: &AgentTranscript,
    ) -> Result<AgentTranscriptResult, ClientError> {
        self.typed("agent.transcript", to_value(request), None)
    }
}
