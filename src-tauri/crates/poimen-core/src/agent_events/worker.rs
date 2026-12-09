//! The worker rows of the run reducer, from the two profile types it keeps: `deliver.worker`
//! (#1738) and `deliver.session` (#1696). A row only: neither changes the run's state, event
//! count or tone.

use poimen_protocol::report::{Worker, WorkerSession};
use serde_json::{Map, Value};

use super::{RunEvent, text};

const WORKER_TYPE: &str = "deliver.worker";
const SESSION_TYPE: &str = "deliver.session";

/// Whether the reducer handles `ty` here.
pub(super) fn is_worker_type(ty: &str) -> bool {
    ty == WORKER_TYPE || ty == SESSION_TYPE
}

/// The row of a worker or session event; `None` when a needed field is missing.
pub(super) fn worker_row(e: &Value, seq: i64, ts: Option<&str>, ty: &str) -> Option<RunEvent> {
    let d = e.get("data")?.get("deliver")?.as_object()?;
    let mut row = RunEvent {
        seq,
        ts: ts.map(str::to_owned),
        kind: ty.to_owned(),
        tone: "neutral".to_owned(),
        task: None,
        step: None,
        outcome: None,
        link: None,
        reason: None,
        text: None,
        subject: None,
        worker: None,
        worker_session: None,
    };
    if ty == SESSION_TYPE {
        row.worker_session = Some(session_of(d)?);
    } else {
        let (task, step, worker) = worker_of(d)?;
        (row.task, row.step, row.worker) = (Some(task), step, Some(worker));
    }
    Some(row)
}

/// `(task, step, worker)` of `data.deliver`; `None` without its `issue`, `role`, `handle` and
/// `name`. The task id is `issue-<issue>` as in `task.started`.
fn worker_of(d: &Map<String, Value>) -> Option<(String, Option<String>, Worker)> {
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

/// `data.deliver = {handle, session: {harness, id, cwd}}`; `None` without handle, harness or id.
fn session_of(d: &Map<String, Value>) -> Option<WorkerSession> {
    let session = d.get("session")?;
    let field = |k: &str| session.get(k).and_then(text);
    Some(WorkerSession {
        handle: d.get("handle").and_then(text)?,
        harness: field("harness")?,
        id: field("id")?,
        cwd: field("cwd").unwrap_or_default(),
    })
}
