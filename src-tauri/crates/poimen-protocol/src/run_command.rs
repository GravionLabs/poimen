//! `run.command` (#1600): a command to an agent run on the server's machine. The server writes
//! the command file next to the run file (agent-events ADR 0005, `jsonl-file` binding); whether
//! the run takes it is said by the run's events. Additive: an older server answers
//! `unknown_method`.

use serde::{Deserialize, Serialize};

/// `run.command`: hands `command` to the run `run` (its id, never a path). Answers
/// [`RunCommandResult`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCommand {
    pub run: String,
    pub command: RunCommandKind,
}

/// What the user asked of the run; the rest of the command file (`v`, `id`, `ts`, `run`,
/// `issuer`) is written by the side that writes the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum RunCommandKind {
    /// `when` is `after-task` or `now`.
    #[serde(rename = "run.stop")]
    Stop { when: String },
    #[serde(rename = "attention.answer")]
    Answer {
        attention: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        choice: Option<String>,
    },
}

impl RunCommandKind {
    /// The command type, as a run lists it in `accepts`.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Stop { .. } => "run.stop",
            Self::Answer { .. } => "attention.answer",
        }
    }
}

/// The id of the command that was written; the run's `command.*` events name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCommandResult {
    pub id: String,
}

/// `sandbox.allow` (#2165): adds a host a sandbox refused to the user's list (`sandbox.hosts`
/// of the server's `config.json`, ADR 0044); the next request to it passes. Answers `{}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxAllow {
    /// A host name or address, never a pattern.
    pub host: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{params, parse_request};
    use serde_json::json;

    #[test]
    fn run_command_parses_and_round_trips() {
        for command in [
            json!({"type":"run.stop","when":"after-task"}),
            json!({"type":"attention.answer","attention":"a1","text":"Use B"}),
            json!({"type":"attention.answer","attention":"a1","text":"Use B","choice":"b"}),
        ] {
            let wire = json!({"run":"r1","command":command});
            let line = json!({"id":"1","method":"run.command","params":wire}).to_string();
            let p: RunCommand = params(&parse_request(&line).unwrap()).unwrap();
            assert_eq!(p.run, "r1");
            assert_eq!(p.command.name(), command["type"]);
            assert_eq!(serde_json::to_value(&p).unwrap(), wire);
        }
    }

    #[test]
    fn an_unknown_command_type_and_missing_fields_do_not_parse() {
        for wire in [
            json!({"run":"r1","command":{"type":"deliver.release"}}),
            json!({"run":"r1","command":{"type":"run.stop"}}),
            json!({"run":"r1","command":{"type":"attention.answer","attention":"a1"}}),
            json!({"run":"r1"}),
            json!({"command":{"type":"run.stop","when":"now"}}),
        ] {
            assert!(
                serde_json::from_value::<RunCommand>(wire.clone()).is_err(),
                "{wire}"
            );
        }
    }

    #[test]
    fn the_result_carries_the_command_id() {
        let r: RunCommandResult = serde_json::from_value(json!({"id":"c1","later":1})).unwrap();
        assert_eq!(serde_json::to_value(&r).unwrap(), json!({"id":"c1"}));
    }

    #[test]
    fn sandbox_allow_parses_and_round_trips() {
        let wire = serde_json::json!({"host": "git.corp"});
        let p: super::SandboxAllow = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(p.host, "git.corp");
        assert_eq!(serde_json::to_value(p).unwrap(), wire);
    }
}
