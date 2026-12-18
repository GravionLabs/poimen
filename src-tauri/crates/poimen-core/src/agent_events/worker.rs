//! The worker rows of the run reducer, from the two profile types it keeps: `deliver.worker`
//! (#1738) and `deliver.session` (#1696), and from `sandbox.denied` (#2165). A row only: none
//! changes the run's state, event count or tone.

use poimen_protocol::report::{Worker, WorkerSession};
use serde::Serialize;
use serde_json::{Map, Value};

use super::{RunEvent, links_of, text};

const WORKER_TYPE: &str = "deliver.worker";
const SESSION_TYPE: &str = "deliver.session";
const DENIED_TYPE: &str = "sandbox.denied";

/// A host a sandboxed process was refused.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Denied {
    pub host: String,
    pub port: u16,
    pub profile: String,
}

/// The row of a `sandbox.denied` event; `None` without its host, port and profile.
fn denied_row(e: &Value, mut row: RunEvent) -> Option<RunEvent> {
    let d = e.get("sandbox")?;
    row.denied = Some(Denied {
        host: d.get("host").and_then(text)?,
        port: u16::try_from(d.get("port")?.as_u64()?).ok()?,
        profile: d.get("profile").and_then(text)?,
    });
    row.tone = "warning".to_owned();
    row.text = e.get("text").and_then(text);
    row.link = links_of(e)
        .first()
        .and_then(|l| l.get("url"))
        .and_then(text);
    Some(row)
}

/// Whether the reducer handles `ty` here.
pub(super) fn is_worker_type(ty: &str) -> bool {
    [WORKER_TYPE, SESSION_TYPE, DENIED_TYPE].contains(&ty)
}

/// The row of a profile event; `None` when a needed field is missing.
pub(super) fn worker_row(e: &Value, seq: i64, ts: Option<&str>, ty: &str) -> Option<RunEvent> {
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
        denied: None,
    };
    if ty == DENIED_TYPE {
        return denied_row(e, row);
    }
    let d = e.get("data")?.get("deliver")?.as_object()?;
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
