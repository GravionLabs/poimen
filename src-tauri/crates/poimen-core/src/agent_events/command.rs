//! The `commands` of the run state: the outcome of each run command (agent-events `SPEC.md`,
//! "Folding rules"), from the `command.*` events of the run.

use serde::Serialize;
use serde_json::Value;

use super::text;

/// The outcome of one run command (`commands` of `run-state.schema.json`): the first `command.*`
/// event of an id sets `status`, only `accepted` moves on to `applied`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CommandState {
    pub command: String,
    /// `accepted`, `applied` or `rejected`.
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// The non-empty strings of the array `key` of an event (`accepts`, `choices`); none when absent.
pub(super) fn strings(e: &Value, key: &str) -> Vec<String> {
    let list = e.get(key).and_then(Value::as_array);
    list.map(|l| l.iter().filter_map(text).collect())
        .unwrap_or_default()
}

/// Folds one `command.accepted`, `command.rejected` or `command.applied` event (`ty`): the first
/// event of an id sets its status, only `accepted` moves on to `applied`; every later event of the
/// id is ignored, and so is `command.applied` for an id that was not accepted.
pub(super) fn fold(commands: &mut Vec<CommandState>, ty: &str, e: &Value) {
    let Some(id) = e.get("command").and_then(text) else {
        return;
    };
    let status = ty.trim_start_matches("command.");
    let (reason, text) = (e.get("reason").and_then(text), e.get("text").and_then(text));
    match commands.iter_mut().find(|c| c.command == id) {
        None if status != "applied" => commands.push(CommandState {
            command: id,
            status: status.to_owned(),
            reason,
            text,
        }),
        Some(c) if status == "applied" && c.status == "accepted" => {
            c.status = "applied".into();
            c.reason = reason;
            c.text = text;
        }
        _ => {}
    }
}
