//! `agent.transcript` (#698): the agent transcript of a terminal.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Params of `agent.transcript` (#698): the next updates of the agent transcript of a terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTranscript {
    pub terminal_id: String,
    /// Names the reader: the server keeps one position in the transcript per `(terminal_id,
    /// follower)`, so two views of the same terminal each get every update once.
    pub follower: String,
    /// Starts the reader over, so the answer holds everything from the start of the transcript.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restart: bool,
    /// Also the messages of the main agent, as `main_entries` updates (#1844). Switching it
    /// starts the reader over. A server that predates it ignores it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub main_entries: bool,
}

/// What `agent.transcript` found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptState {
    /// The transcript is followed; `updates` holds what it gained.
    Ok,
    /// No agent with a readable transcript (or no session id) is reported in the terminal.
    NoAgent,
    /// The agent reported a session but its transcript file is not there (yet).
    Missing,
    /// The transcript is there but the server cannot read it; `reason` says why.
    Unreadable,
}

/// Result of `agent.transcript`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentTranscriptResult {
    pub state: TranscriptState,
    /// Why the transcript is `unreadable`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The session the updates belong to (`ok` only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The reader for `(terminal_id, follower)` was created by this request (the first one, a
    /// `restart`, or after the server lost it): the updates then start at the transcript's start.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
    /// The updates since the last request, in the shape of the app's `subagents` event (`kind`
    /// `list`, `entries`, `main` or `main_entries`, see "Agent transcripts" in docs/protocol.md).
    #[serde(default)]
    pub updates: Vec<Value>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_request_without_main_entries_has_it_off_and_never_sends_it() {
        let wire = json!({"terminal_id": "t1", "follower": "f1"});
        let p: AgentTranscript = serde_json::from_value(wire.clone()).unwrap();
        assert!(!p.main_entries);
        assert_eq!(serde_json::to_value(p).unwrap(), wire);
    }

    #[test]
    fn main_entries_travels_when_it_is_on() {
        let wire = json!({"terminal_id": "t1", "follower": "f1", "main_entries": true});
        let p: AgentTranscript = serde_json::from_value(wire.clone()).unwrap();
        assert!(p.main_entries);
        assert_eq!(serde_json::to_value(p).unwrap(), wire);
    }

    #[test]
    fn a_server_that_predates_main_entries_ignores_it() {
        /// The request as a server before #1844 reads it.
        #[derive(Deserialize)]
        struct Before {
            terminal_id: String,
            follower: String,
            #[serde(default)]
            restart: bool,
        }
        let sent = serde_json::to_value(AgentTranscript {
            terminal_id: "t1".into(),
            follower: "f1".into(),
            restart: false,
            main_entries: true,
        });
        let p: Before = serde_json::from_value(sent.unwrap()).unwrap();
        assert_eq!((p.terminal_id, p.follower), ("t1".into(), "f1".into()));
        assert!(!p.restart);
    }
}
