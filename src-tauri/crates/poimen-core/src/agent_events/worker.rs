//! The worker of a `deliver.worker` event (#1738): the one profile type the run reducer keeps.

use serde::Serialize;
use serde_json::Value;

use super::text;

/// The worker session a `deliver.worker` event names (`data.deliver`, as `recordWorker` of the
/// deliver skill writes it).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Worker {
    pub name: String,
    pub role: String,
    pub handle: String,
    /// The agent session id, once the skill knows it (skills#1527).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// The one profile type the reducer keeps as a row besides the core types.
pub(super) const WORKER_TYPE: &str = "deliver.worker";

/// `(task, step, worker)` of a `deliver.worker` event; `None` without `data.deliver` and its
/// `issue`, `role`, `handle` and `name`. The task id is `issue-<issue>` as in `task.started`.
pub(super) fn worker_of(e: &Value) -> Option<(String, Option<String>, Worker)> {
    let d = e.get("data")?.get("deliver")?.as_object()?;
    let issue = match d.get("issue")? {
        Value::Number(n) => n.to_string(),
        Value::String(s) if !s.is_empty() => s.clone(),
        _ => return None,
    };
    let field = |k: &str| d.get(k).and_then(text);
    let worker = Worker {
        name: field("name")?,
        role: field("role")?,
        handle: field("handle")?,
        session: field("session"),
    };
    Some((format!("issue-{issue}"), field("step"), worker))
}
