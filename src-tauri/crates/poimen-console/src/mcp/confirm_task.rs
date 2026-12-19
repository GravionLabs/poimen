//! Confirmations and grant requests as MCP tasks (#1601, ADR 0021, extension
//! `io.modelcontextprotocol/tasks`).
//!
//! A `tools/call` that declares the extension runs a write tool or `request_grant` as usual until
//! it would wait for the user: then the question is opened (`agent.confirm_open`,
//! `agent.grant_open`) and the call answers a task at once. The server keeps the question, the tool
//! call (`context`), the answer and a used mark; `poimen mcp` keeps no task store: the task id is
//! `confirm1-` or `grant1-` plus the id of the server's question, so any `poimen mcp` process of
//! the same terminal answers `tasks/get`. The first `tasks/get` after the answer takes it (the
//! server hands it out once): a yes runs the tool call the server kept, with that answer for its
//! question; a refusal or a timeout is `completed` with the refusal as without a task. A later
//! `tasks/get` finds the answer used and never applies it again. `tasks/cancel` withdraws the
//! question in the app; it ends no terminal and sends no input. A server without these requests
//! (`unknown_method`) gets the held call of before.

use std::cell::RefCell;
use std::time::Duration;

use poimen_client::Client;
use poimen_client::agent::{WriteError, confirm_refusal};
use poimen_client::protocol::{
    AgentConfirm, AgentGrantRequest, ConfirmReason, ConfirmResult, GrantResult, QuestionRef,
    QuestionState,
};
use serde_json::{Value, json};

use super::tasks::{now_ms, task_fields};
use super::{Env, Fail, call, error, result, stateless, tool_error, tool_ok};

const CONFIRM_PREFIX: &str = "confirm1-";
const GRANT_PREFIX: &str = "grant1-";

/// A question opened for a task: the task id and how long the user has.
pub(super) struct Pending {
    task_id: String,
    wait: Duration,
}

/// How a tool call of this thread asks the user (one request at a time is answered on it).
enum Mode {
    /// A held call, as without the extension.
    Wait,
    /// Open the question and answer with a task; `context` is the tool call the server keeps.
    Defer { context: Value },
    /// The yes a task took for `asked`: the first question of the call gets it if it is the same.
    Answer { asked: AgentConfirm },
}

thread_local! {
    static MODE: RefCell<Mode> = const { RefCell::new(Mode::Wait) };
}

/// Runs `f` with `mode`; the held call is back afterwards, also after a panic.
fn with_mode<T>(mode: Mode, f: impl FnOnce() -> T) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            MODE.with(|m| *m.borrow_mut() = Mode::Wait);
        }
    }
    MODE.with(|m| *m.borrow_mut() = mode);
    let _reset = Reset;
    f()
}

/// The tools whose question can be a task: the write tools that ask `agent.confirm` and
/// `request_grant`. A group prompt (`prompt_agent` with `to`) asks per member and stays a held call.
pub(super) fn is_task_tool(name: &str, args: &Value) -> bool {
    match name {
        "prompt_agent" => args.get("to").is_none_or(Value::is_null),
        _ => matches!(
            name,
            "start_agent"
                | "start_shell"
                | "stop_terminal"
                | "write_terminal"
                | "create_space"
                | "request_grant"
        ),
    }
}

/// Whether the task id of `tasks/get` or `tasks/cancel` is one of this module's.
pub(super) fn owns(params: &Value) -> bool {
    params
        .get("taskId")
        .and_then(Value::as_str)
        .is_some_and(|t| t.starts_with(CONFIRM_PREFIX) || t.starts_with(GRANT_PREFIX))
}

/// The question of a write that needs the user, asked as the call's mode says.
pub(super) fn confirm(
    client: &Client,
    env: &Env,
    asked: &AgentConfirm,
) -> Result<ConfirmResult, WriteError> {
    let mode = MODE.with(|m| std::mem::replace(&mut *m.borrow_mut(), Mode::Wait));
    match mode {
        Mode::Wait => Ok(client.confirm_agent_write(asked, env.confirm_wait)?),
        Mode::Defer { context } => {
            let opened = client.open_agent_confirm(asked, context.clone(), env.confirm_wait);
            MODE.with(|m| *m.borrow_mut() = Mode::Defer { context });
            match opened {
                Ok(o) => match (o.pending, o.result) {
                    (Some(id), _) => Err(WriteError::Pending(id)),
                    (None, Some(result)) => Ok(result),
                    (None, None) => Err(WriteError::Refused(
                        "refused: the server opened no confirmation".into(),
                    )),
                },
                Err(e) if e.is_unknown_method() => {
                    Ok(client.confirm_agent_write(asked, env.confirm_wait)?)
                }
                Err(e) => Err(e.into()),
            }
        }
        // The answer belongs to the question the user saw: a call that asks another one now
        // (its target changed meanwhile) is refused rather than approved by it.
        Mode::Answer { asked: mut was } => {
            was.wait_ms = None;
            let mut now = asked.clone();
            now.wait_ms = None;
            if was == now {
                Ok(ConfirmResult {
                    approved: true,
                    reason: ConfirmReason::Approved,
                })
            } else {
                Err(WriteError::Refused(
                    "refused: the write changed since the user confirmed it (another target or \
                     text); nothing was written, call the tool again"
                        .into(),
                ))
            }
        }
    }
}

/// The task of a confirmation the server opened.
pub(super) fn pending_confirm(id: &str, env: &Env) -> Fail {
    Fail::Pending(Pending {
        task_id: format!("{CONFIRM_PREFIX}{id}"),
        wait: env.confirm_wait,
    })
}

/// The answer of a grant request: a task when the call declared the extension, else held.
pub(super) fn ask_grant(
    client: &Client,
    params: &AgentGrantRequest,
    wait: Duration,
) -> Result<GrantResult, Fail> {
    let defer = MODE.with(|m| matches!(*m.borrow(), Mode::Defer { .. }));
    if defer {
        match client.open_agent_grant(params, wait) {
            Ok(o) => match (o.pending, o.result) {
                (Some(id), _) => {
                    return Err(Fail::Pending(Pending {
                        task_id: format!("{GRANT_PREFIX}{id}"),
                        wait,
                    }));
                }
                (None, Some(result)) => return Ok(result),
                (None, None) => {
                    return Err(Fail::Tool("the server opened no grant request".into()));
                }
            },
            Err(e) if e.is_unknown_method() => {}
            Err(e) => return Err(super::server_error(e)),
        }
    }
    client
        .request_agent_grant(params, wait)
        .map_err(super::server_error)
}

/// `tools/call` of a task tool when the request declared the extension.
pub(super) fn tools_call(client: &Client, env: &Env, id: Value, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    let context = json!({"tool": name, "arguments": args});
    match with_mode(Mode::Defer { context }, || {
        call(client, env, name, &args, &super::NEVER)
    }) {
        Ok(v) => result(id, stateless(tool_ok(&v))),
        Err(Fail::Tool(m)) => result(id, stateless(tool_error(&m))),
        Err(Fail::Unknown) => error(id, -32602, &format!("unknown tool `{name}`")),
        Err(Fail::Pending(p)) => {
            let now = now_ms();
            let due = now.saturating_add(u64::try_from(p.wait.as_millis()).unwrap_or(u64::MAX));
            let mut v = task_fields("working", now, due, now);
            v["resultType"] = json!("task");
            v["taskId"] = json!(p.task_id);
            result(id, v)
        }
    }
}

/// The question of a task id and the terminal that asked it.
fn question(env: &Env, params: &Value) -> Option<(bool, QuestionRef)> {
    let task = params.get("taskId").and_then(Value::as_str)?;
    let caller = env.terminal_id.filter(|t| !t.is_empty())?.to_owned();
    let (grant, id) = match task.strip_prefix(CONFIRM_PREFIX) {
        Some(id) => (false, id),
        None => (true, task.strip_prefix(GRANT_PREFIX)?),
    };
    Some((
        grant,
        QuestionRef {
            id: id.to_owned(),
            caller_terminal_id: caller,
        },
    ))
}

fn not_found(id: Value) -> Value {
    error(id, -32602, "Failed to retrieve task: Task not found")
}

/// A Task answer of `tasks/get` or `tasks/cancel`.
fn task(params: &Value, status: &str, created: u64, due: u64) -> Value {
    let mut v = task_fields(status, created, due, now_ms());
    v["resultType"] = json!("complete");
    v["taskId"] = params["taskId"].clone();
    v
}

/// The `completed` Task with the tool result.
fn completed(id: Value, params: &Value, created: u64, due: u64, tool_result: Value) -> Value {
    let mut v = task(params, "completed", created, due);
    v["result"] = tool_result;
    result(id, v)
}

/// What a question's state answers that is not the answer itself.
fn settled_without_answer(
    id: Value,
    params: &Value,
    state: QuestionState,
    created: u64,
    due: u64,
) -> Value {
    match state {
        QuestionState::Withdrawn => result(id, task(params, "cancelled", created, due)),
        QuestionState::Used => completed(
            id,
            params,
            created,
            due,
            tool_error(
                "the answer of this task was applied by an earlier tasks/get; it is never applied twice",
            ),
        ),
        _ => result(id, task(params, "working", created, due)),
    }
}

/// `tasks/get`: `working` until the user answered or the wait ran out, then once `completed`.
pub(super) fn get(client: &Client, env: &Env, id: Value, params: &Value) -> Value {
    let Some((grant, q)) = question(env, params) else {
        return not_found(id);
    };
    if grant {
        let taken = match client.take_agent_grant(&q) {
            Ok(t) => t,
            Err(e) if e.is_unknown_method() || is_not_found(&e) => return not_found(id),
            Err(e) => return error(id, -32603, &format!("poimen-server: {e}")),
        };
        let (created, due) = (taken.created_ms, taken.due_ms);
        return match (taken.state, taken.result) {
            (QuestionState::Answered, Some(answer)) => completed(
                id,
                params,
                created,
                due,
                tool_ok(&super::grant::answer_json(&answer)),
            ),
            (state, _) => settled_without_answer(id, params, state, created, due),
        };
    }
    let taken = match client.take_agent_confirm(&q) {
        Ok(t) => t,
        Err(e) if e.is_unknown_method() || is_not_found(&e) => return not_found(id),
        Err(e) => return error(id, -32603, &format!("poimen-server: {e}")),
    };
    let (created, due) = (taken.created_ms, taken.due_ms);
    let (QuestionState::Answered, Some(answer), Some(asked)) =
        (taken.state, taken.result, taken.asked)
    else {
        return settled_without_answer(id, params, taken.state, created, due);
    };
    if let Some(refusal) = confirm_refusal(&answer) {
        return completed(id, params, created, due, tool_error(refusal));
    }
    // The yes is taken: the tool call the server kept runs once, with it.
    let tool = taken.context["tool"].as_str().unwrap_or("").to_owned();
    let args = taken.context["arguments"].clone();
    match with_mode(Mode::Answer { asked }, || {
        call(client, env, &tool, &args, &super::NEVER)
    }) {
        Ok(v) => completed(id, params, created, due, tool_ok(&v)),
        Err(fail) => {
            let message = match fail {
                Fail::Tool(m) => m,
                Fail::Unknown => format!("unknown tool `{tool}`"),
                Fail::Pending(_) => "the write asked another question".into(),
            };
            let mut v = task(params, "failed", created, due);
            v["statusMessage"] = json!(message);
            v["error"] = json!({ "code": -32603, "message": message });
            result(id, v)
        }
    }
}

fn is_not_found(e: &poimen_client::ClientError) -> bool {
    matches!(
        e,
        poimen_client::ClientError::Server {
            code: poimen_client::protocol::ErrorCode::NotFound,
            ..
        }
    )
}

/// `tasks/cancel`: withdraws the question in the app; a task whose answer was applied cannot be
/// cancelled. Never ends a terminal or sends input.
pub(super) fn cancel(client: &Client, env: &Env, id: Value, params: &Value) -> Value {
    let Some((grant, q)) = question(env, params) else {
        return not_found(id);
    };
    let withdrawn = if grant {
        client.withdraw_agent_grant(&q)
    } else {
        client.withdraw_agent_confirm(&q)
    };
    let state = match withdrawn {
        Ok(w) => w.state,
        Err(e) if e.is_unknown_method() || is_not_found(&e) => return not_found(id),
        Err(e) => return error(id, -32603, &format!("poimen-server: {e}")),
    };
    if state == QuestionState::Used {
        return error(
            id,
            -32602,
            "Cannot cancel task: it already completed (its answer was applied)",
        );
    }
    // The times of the question; a withdrawn one keeps them and hands out nothing.
    let times = if grant {
        client
            .take_agent_grant(&q)
            .map(|t| (t.created_ms, t.due_ms))
    } else {
        client
            .take_agent_confirm(&q)
            .map(|t| (t.created_ms, t.due_ms))
    };
    let (created, due) = times.unwrap_or_else(|_| (now_ms(), now_ms()));
    result(id, task(params, "cancelled", created, due))
}
