//! Long waits as MCP tasks (#1301, ADR 0021, extension `io.modelcontextprotocol/tasks`).
//!
//! A request that declares the extension gets a task handle for `wait_agent` and `wait_any`
//! instead of a held call. `poimen mcp` keeps no task store: the task id is the hex of a JSON
//! document with the tool, its arguments and the times of the wait, so any `poimen mcp` process
//! answers `tasks/get` for it. A poll runs the synchronous tool with `timeout_s: 0` (the state the
//! server owns now): a result that did not time out, or any result after the deadline, is
//! `completed`, a tool error `failed`; else the task is `working`. With no store, `tasks/cancel` answers with the Task
//! `cancelled` under a new id (the same document with `cancelled: true`); `tasks/get` of that id
//! answers `cancelled` and runs nothing. It never touches a terminal or sends input. The tasks of
//! confirmations and grant requests are `confirm_task.rs` (#1601).

use super::{Env, WAIT_DEFAULT_S, WAIT_MAX_S, call, error, result, tool_ok};
use poimen_client::Client;
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) const EXTENSION: &str = "io.modelcontextprotocol/tasks";
const CAPABILITIES_META: &str = "io.modelcontextprotocol/clientCapabilities";
/// `MissingRequiredClientCapability`.
const MISSING_CAPABILITY: i64 = -32021;
const POLL_MS: u64 = 2000;
const PREFIX: &str = "wait1-";

/// The tools that can run as a task.
pub(super) fn is_task_tool(name: &str) -> bool {
    matches!(name, "wait_agent" | "wait_any")
}

/// Whether the request declares the extension in its `_meta`.
pub(super) fn declared(params: &Value) -> bool {
    params
        .get("_meta")
        .and_then(|m| m.get(CAPABILITIES_META))
        .and_then(|c| c.get("extensions"))
        .and_then(|e| e.get(EXTENSION))
        .is_some()
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// `1970-01-01T00:00:00Z` form of a unix time in milliseconds.
pub(super) fn iso(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rest) = ((secs / 86400) as i64, secs % 86400);
    // Civil date from days since the epoch (Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The fields of a Task; `ttlMs` is the wait's deadline (ADR 0021).
pub(super) fn task_fields(status: &str, created: u64, due: u64, now: u64) -> Value {
    json!({
        "status": status,
        "createdAt": iso(created),
        "lastUpdatedAt": iso(now),
        "ttlMs": due.saturating_sub(created),
        "pollIntervalMs": POLL_MS,
    })
}

/// The `CreateTaskResult` for `tools/call` of a wait tool.
pub(super) fn create(id: Value, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    let seconds = args
        .get("timeout_s")
        .and_then(Value::as_f64)
        .filter(|s| s.is_finite() && *s >= 0.0)
        .unwrap_or(WAIT_DEFAULT_S)
        .min(WAIT_MAX_S);
    let now = now_ms();
    let due = now + (seconds * 1000.0) as u64;
    let doc = json!({
        "tool": name,
        "arguments": args,
        "created": now,
        "due": due,
    });
    let mut v = task_fields("working", now, due, now);
    v["resultType"] = json!("task");
    v["taskId"] = json!(encode(&doc));
    result(id, v)
}

struct Decoded {
    tool: String,
    arguments: Value,
    created: u64,
    due: u64,
    cancelled: bool,
}

fn encode(doc: &Value) -> String {
    format!("{PREFIX}{}", hex(doc.to_string().as_bytes()))
}

fn decode(task_id: &str) -> Option<Decoded> {
    let bytes = unhex(task_id.strip_prefix(PREFIX)?)?;
    let doc: Value = serde_json::from_slice(&bytes).ok()?;
    let tool = doc.get("tool")?.as_str()?.to_string();
    is_task_tool(&tool).then_some(())?;
    Some(Decoded {
        tool,
        arguments: doc.get("arguments")?.clone(),
        created: doc.get("created")?.as_u64()?,
        due: doc.get("due")?.as_u64()?,
        cancelled: doc
            .get("cancelled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn task_of(id: &Value, params: &Value) -> Result<Decoded, Value> {
    if !declared(params) {
        return Err(error(
            id.clone(),
            MISSING_CAPABILITY,
            "the request must declare the extension `io.modelcontextprotocol/tasks`",
        ));
    }
    params
        .get("taskId")
        .and_then(Value::as_str)
        .and_then(decode)
        .ok_or_else(|| {
            error(
                id.clone(),
                -32602,
                "Failed to retrieve task: Task not found",
            )
        })
}

/// `tasks/get`: `working` until the wait would have returned, then `completed` with its result, or
/// `failed` when the synchronous call is a tool error.
pub(super) fn get(client: &Client, env: &Env, id: Value, params: &Value) -> Value {
    let task = match task_of(&id, params) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let now = now_ms();
    if task.cancelled {
        let mut v = task_fields("cancelled", task.created, task.due, now);
        v["resultType"] = json!("complete");
        v["taskId"] = params["taskId"].clone();
        return result(id, v);
    }
    let mut args = task.arguments.clone();
    args["timeout_s"] = json!(0);
    let outcome = call(client, env, &task.tool, &args, &super::NEVER);
    let (value, fired) = match outcome {
        Ok(v) => {
            let timed_out = v.get("timed_out").and_then(Value::as_bool).unwrap_or(false);
            (tool_ok(&v), !timed_out)
        }
        // ADR 0021: what is a tool error of the synchronous call (unknown terminal, lost server,
        // a bad argument) makes the task `failed`, with the reason.
        Err(super::Fail::Tool(m)) => return failed(id, params, &task, now, &m),
        Err(super::Fail::Unknown | super::Fail::Pending(_)) => {
            return failed(id, params, &task, now, "unknown tool");
        }
    };
    if !fired && now < task.due {
        let mut v = task_fields("working", task.created, task.due, now);
        v["resultType"] = json!("complete");
        v["taskId"] = params["taskId"].clone();
        return result(id, v);
    }
    let mut v = task_fields("completed", task.created, task.due, now);
    v["resultType"] = json!("complete");
    v["taskId"] = params["taskId"].clone();
    v["result"] = value;
    result(id, v)
}

/// The Task `failed`: the reason as `statusMessage` and as the JSON-RPC `error` of the extension.
fn failed(id: Value, params: &Value, task: &Decoded, now: u64, message: &str) -> Value {
    let mut v = task_fields("failed", task.created, task.due, now);
    v["resultType"] = json!("complete");
    v["taskId"] = params["taskId"].clone();
    v["statusMessage"] = json!(message);
    v["error"] = json!({ "code": -32603, "message": message });
    result(id, v)
}

/// `tasks/cancel`: the Task `cancelled`, under a new id that `tasks/get` answers as `cancelled`
/// (no store records the cancel, so the id changes). No wait is held, so nothing else is ended; a
/// terminal is never ended and no input is sent.
pub(super) fn cancel(id: Value, params: &Value) -> Value {
    let task = match task_of(&id, params) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let doc = json!({
        "tool": task.tool,
        "arguments": task.arguments,
        "created": task.created,
        "due": task.due,
        "cancelled": true,
    });
    let mut v = task_fields("cancelled", task.created, task.due, now_ms());
    v["resultType"] = json!("complete");
    v["taskId"] = json!(encode(&doc));
    result(id, v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        assert_eq!(unhex(&hex("a/ü".as_bytes())).unwrap(), "a/ü".as_bytes());
        assert!(unhex("abc").is_none());
        assert!(unhex("zz").is_none());
    }

    #[test]
    fn iso_formats_known_times() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_796_515_200_000), "2026-12-06T00:00:00Z");
    }

    #[test]
    fn a_foreign_id_is_not_a_task() {
        assert!(decode("nope").is_none());
        assert!(decode(&format!("{PREFIX}{}", hex(b"{}"))).is_none());
    }
}
