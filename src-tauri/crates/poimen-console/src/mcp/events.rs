//! Agent and run events over the MCP Events extension (#1302, ADR 0021,
//! `io.modelcontextprotocol/events`): `events/list`, `events/poll` and the subscription behind
//! `events/stream`. Read-only like the read tools: any space, no confirmation, no state kept.
//!
//! The sources are the ones of `wait_any`: the server's event subscription (opened before the
//! first read) and the run files, read with the core `LineTail` ([`super::wait_any::RunTarget`]).
//! agent-events stays the truth: `run.event` delivers its records as written.
//!
//! Cursors: `run.event` and the run form of `attention` use `<run>:<seq>`; `truncated` says the
//! run file no longer holds the record after the cursor. `terminal.status` and `attention` of a
//! space have no addressable history: push only, `cursor: null` means from now.

use super::run_files::Attribution;
use super::runs::{only_keys, optional_text, unknown_run};
use super::wait_any::{RunTarget, run_targets};
use super::{Env, Fail, report, tasks};
use poimen_client::Client;
use poimen_client::protocol::AgentStatus;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) const EXTENSION: &str = "io.modelcontextprotocol/events";
pub(super) const SUBSCRIPTION_ID: &str = "io.modelcontextprotocol/subscriptionId";
const INVALID_PARAMS: i64 = -32602;
const NOT_FOUND: i64 = -32023;
const UNSUPPORTED: i64 = -32026;
const POLL_MS: u64 = 2000;
const MAX_EVENTS: usize = 100;

pub(super) const TERMINAL_STATUS: &str = "terminal.status";
pub(super) const RUN_EVENT: &str = "run.event";
pub(super) const ATTENTION: &str = "attention";

/// A JSON-RPC error of the extension.
pub(super) struct Rpc {
    code: i64,
    message: String,
    data: Option<Value>,
}

impl Rpc {
    pub(super) fn invalid(message: impl Into<String>) -> Rpc {
        Rpc {
            code: INVALID_PARAMS,
            message: message.into(),
            data: None,
        }
    }

    fn not_found(message: impl Into<String>, kind: &str) -> Rpc {
        Rpc {
            code: NOT_FOUND,
            message: message.into(),
            data: Some(json!({"kind": kind})),
        }
    }

    fn unsupported(name: &str, mode: &str) -> Rpc {
        Rpc {
            code: UNSUPPORTED,
            message: format!("`{name}` is not offered by {mode} with these arguments"),
            data: Some(json!({"feature": "deliveryMode", "value": mode})),
        }
    }

    fn from_fail(fail: Fail) -> Rpc {
        match fail {
            Fail::Tool(m) => Rpc::invalid(m),
            Fail::Unknown | Fail::Pending(_) => Rpc::invalid("unknown request"),
        }
    }

    pub(super) fn response(self, id: Value) -> Value {
        let mut e = super::error(id, self.code, &self.message);
        if let Some(data) = self.data {
            e["error"]["data"] = data;
        }
        e
    }
}

/// `events/list`.
pub(super) fn list() -> Value {
    let strings = json!({"type": "array", "items": {"type": "string"}});
    json!({"events": [
        {
            "name": TERMINAL_STATUS,
            "description": "An agent of a terminal changed status (working, blocked, done, error) or its terminal is gone. `text` is the notification when blocked; `report` is the `report_done` report of a done agent. No history: a subscription starts from now (`cursor: null`).",
            "delivery": ["push"],
            "inputSchema": {"type": "object", "properties": {
                "terminals": {"type": "array", "items": {"type": "string"}, "description": "Terminal ids. Give this or `space`."},
                "space": {"type": "string", "description": "Space id: its terminals, also those created later."}
            }, "additionalProperties": false},
            "payloadSchema": {"type": "object", "properties": {
                "terminal": {"type": "string"}, "status": {"type": "string"},
                "text": {"type": "string"}, "report": {"type": "object"}
            }, "required": ["terminal", "status"]},
        },
        {
            "name": RUN_EVENT,
            "description": "A record of a run (agent-events) was written. Cursor `<run>:<seq>`; `truncated` when the run file no longer holds the record after the cursor.",
            "delivery": ["push", "poll"],
            "inputSchema": {"type": "object", "properties": {
                "repository": {"type": "string", "description": "Optional: a directory inside the run's repository, to also read its legacy `.agents/events`."},
                "run": {"type": "string", "description": "Run id."},
                "types": strings,
            }, "required": ["run"], "additionalProperties": false},
            "payloadSchema": {"type": "object", "description": "The agent-events record as written (`v`, `seq`, `type`, `ts`, ...)."},
        },
        {
            "name": ATTENTION,
            "description": "Something needs you: an agent of a space is blocked (push only, `cursor: null`), or a run recorded an attention (cursor `<run>:<seq>`, push and poll).",
            "delivery": ["push", "poll"],
            "inputSchema": {"type": "object", "properties": {
                "space": {"type": "string", "description": "Space id. Give this or `run`."},
                "repository": {"type": "string", "description": "With `run`: a directory inside the run's repository."},
                "run": {"type": "string", "description": "Run id."}
            }, "additionalProperties": false},
            "payloadSchema": {"type": "object", "properties": {
                "terminal": {"type": "string"}, "run": {"type": "string"}, "task": {"type": "string"},
                "text": {"type": "string"}, "reason": {"type": "string"}, "needsYou": {"type": "boolean"}
            }},
        },
    ]})
}

/// What a subscription asks for.
pub(super) struct Sub {
    pub(super) name: &'static str,
    terminals: Vec<String>,
    space: Option<String>,
    repository: Option<String>,
    run: Option<String>,
    types: Vec<String>,
}

impl Sub {
    /// Whether the events come from a run file.
    pub(super) fn is_run(&self) -> bool {
        self.run.is_some()
    }

    pub(super) fn terminals(&self) -> &[String] {
        &self.terminals
    }

    pub(super) fn space(&self) -> Option<&str> {
        self.space.as_deref()
    }

    pub(super) fn only_blocked(&self) -> bool {
        self.name == ATTENTION
    }
}

fn texts(args: &Value, key: &str) -> Result<Vec<String>, Rpc> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| {
                i.as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| Rpc::invalid(format!("`{key}` holds non-empty strings")))
            })
            .collect(),
        Some(_) => Err(Rpc::invalid(format!("`{key}` must be an array"))),
    }
}

fn text(args: &Value, key: &str) -> Result<Option<String>, Rpc> {
    optional_text(args, key)
        .map(|t| t.map(str::to_owned))
        .map_err(Rpc::from_fail)
}

/// Checks `params.name` and `params.arguments`.
pub(super) fn parse(params: &Value) -> Result<Sub, Rpc> {
    let name = match params.get("name").and_then(Value::as_str) {
        Some(TERMINAL_STATUS) => TERMINAL_STATUS,
        Some(RUN_EVENT) => RUN_EVENT,
        Some(ATTENTION) => ATTENTION,
        Some(other) => {
            return Err(Rpc::not_found(format!("unknown event `{other}`"), "event"));
        }
        None => return Err(Rpc::invalid("`name` is required")),
    };
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    if !(args.is_object() || args.is_null()) {
        return Err(Rpc::invalid("`arguments` must be an object"));
    }
    let known: &[&str] = match name {
        TERMINAL_STATUS => &["terminals", "space"],
        RUN_EVENT => &["repository", "run", "types"],
        _ => &["space", "repository", "run"],
    };
    only_keys(&args, known).map_err(Rpc::from_fail)?;
    let sub = Sub {
        name,
        terminals: texts(&args, "terminals")?,
        space: text(&args, "space")?,
        repository: text(&args, "repository")?,
        run: text(&args, "run")?,
        types: texts(&args, "types")?,
    };
    match name {
        TERMINAL_STATUS if sub.terminals.is_empty() == sub.space.is_none() => {
            Err(Rpc::invalid("give `terminals` or `space`, not both"))
        }
        RUN_EVENT if sub.run.is_none() => Err(Rpc::invalid("`run` is required")),
        ATTENTION if sub.run.is_some() == sub.space.is_some() => {
            Err(Rpc::invalid("give `space` or `run`, not both"))
        }
        ATTENTION if sub.run.is_none() && sub.repository.is_some() => {
            Err(Rpc::invalid("`repository` goes with `run`"))
        }
        _ => Ok(sub),
    }
}

/// A cursor `<run>:<seq>`; `None` for null or absent.
fn parse_cursor(params: &Value, run: &str) -> Result<Option<i64>, Rpc> {
    let Some(c) = params.get("cursor").filter(|c| !c.is_null()) else {
        return Ok(None);
    };
    let bad = || Rpc::invalid(format!("`cursor` is `{run}:<seq>` or null"));
    let (r, seq) = c
        .as_str()
        .and_then(|c| c.rsplit_once(':'))
        .ok_or_else(bad)?;
    if r != run {
        return Err(bad());
    }
    seq.parse::<i64>()
        .ok()
        .filter(|s| *s >= 0)
        .map(Some)
        .ok_or_else(bad)
}

/// The cursor of a run subscription.
pub(super) fn cursor_of(params: &Value, sub: &Sub) -> Result<Option<i64>, Rpc> {
    parse_cursor(params, sub.run.as_deref().unwrap_or_default())
}

/// An open run: its files read and what is needed to read them again.
pub(super) struct RunSource {
    pub(super) target: RunTarget,
    pub(super) dirs: Vec<std::path::PathBuf>,
    attribution: Attribution,
}

impl RunSource {
    pub(super) fn open(env: &Env, sub: &Sub) -> Result<RunSource, Rpc> {
        let run = sub.run.clone().unwrap_or_default();
        let shared = env.events_dir.as_deref();
        let spec = vec![(sub.repository.clone(), run)];
        let (mut targets, dirs) = run_targets(shared, spec).map_err(Rpc::from_fail)?;
        let mut target = targets.remove(0);
        let mut attribution = Attribution::default();
        target.refresh(&mut attribution);
        if target.files.is_empty() {
            let Fail::Tool(m) = unknown_run(shared, target.repository.as_deref(), &target.run)
            else {
                return Err(Rpc::invalid("unknown run"));
            };
            return Err(Rpc::not_found(m, "run"));
        }
        Ok(RunSource {
            target,
            dirs,
            attribution,
        })
    }

    pub(super) fn refresh(&mut self) {
        self.target.refresh(&mut self.attribution);
    }

    /// The records of the run with a `seq`, in `seq` order.
    fn records(&self) -> Vec<Value> {
        super::run_files::merge(self.target.files.iter().map(|f| f.events.as_slice()))
            .into_iter()
            .filter(|e| e["seq"].as_i64().is_some())
            .collect()
    }

    /// What the subscription gets of the records after `after`, and the last `seq` there is.
    pub(super) fn news(&self, sub: &Sub, after: i64) -> (Vec<Value>, i64) {
        let records = self.records();
        let last = records.last().and_then(|e| e["seq"].as_i64()).unwrap_or(0);
        let fresh = records
            .into_iter()
            .filter(|e| e["seq"].as_i64().is_some_and(|s| s > after) && wanted(sub, e))
            .collect();
        (fresh, last)
    }

    /// The position a cursor starts from: `(seq, truncated)`. No cursor is now; a cursor older
    /// than the first record the file holds, or past its end, is a gap.
    pub(super) fn start(&self, cursor: Option<i64>) -> (i64, bool) {
        let records = self.records();
        let first = records.first().and_then(|e| e["seq"].as_i64()).unwrap_or(1);
        let last = records.last().and_then(|e| e["seq"].as_i64()).unwrap_or(0);
        match cursor {
            None => (last, false),
            Some(c) if c > last => (last, true),
            Some(c) if first > c + 1 => (c, true),
            Some(c) => (c, false),
        }
    }
}

fn wanted(sub: &Sub, record: &Value) -> bool {
    let kind = record["type"].as_str().unwrap_or("");
    if sub.name == ATTENTION {
        return kind == "attention";
    }
    sub.types.is_empty() || sub.types.iter().any(|t| t == kind)
}

/// The occurrence of a run record (`eventId` is `<run>:<seq>`).
pub(super) fn run_occurrence(sub: &Sub, run: &str, record: &Value) -> Value {
    let seq = record["seq"].as_i64().unwrap_or(0);
    let timestamp = record["ts"]
        .as_str()
        .map_or_else(|| tasks::iso(tasks::now_ms()), str::to_owned);
    let data = if sub.name == ATTENTION {
        let mut d = json!({"run": run});
        for (to, from) in [
            ("id", "id"),
            ("task", "task"),
            ("text", "text"),
            ("reason", "reason"),
            ("needsYou", "needsYou"),
        ] {
            if !record[from].is_null() {
                d[to] = record[from].clone();
            }
        }
        d
    } else {
        record.clone()
    };
    json!({
        "eventId": format!("{run}:{seq}"),
        "name": sub.name,
        "timestamp": timestamp,
        "data": data,
        "cursor": format!("{run}:{seq}"),
    })
}

/// The occurrence of a terminal changing status. A report is attached to a done agent only (the
/// shape `wait_any` returns).
pub(super) fn terminal_occurrence(
    client: &Client,
    sub: &Sub,
    terminal: &str,
    status: AgentStatus,
    message: Option<&str>,
) -> Value {
    let mut data = json!({"terminal": terminal, "status": status});
    if let Some(m) = message.filter(|_| status == AgentStatus::Blocked) {
        data["text"] = json!(m);
    }
    if status == AgentStatus::Done {
        data = report::with_report(client, data);
    }
    json!({
        "eventId": format!("{terminal}:{}:{}", data["status"].as_str().unwrap_or(""), tasks::now_ms()),
        "name": sub.name,
        "timestamp": tasks::iso(tasks::now_ms()),
        "data": data,
        "cursor": null,
    })
}

/// The terminals of the subscription with their status now: the ids it names, or those of its
/// space. A named terminal the server does not list is `gone`.
pub(super) fn terminal_state(
    client: &Client,
    sub: &Sub,
) -> Result<BTreeMap<String, (AgentStatus, Option<String>)>, Rpc> {
    let listed = client
        .list_terminals(sub.space())
        .map_err(|e| Rpc::invalid(e.to_string()))?;
    let mut out = BTreeMap::new();
    for t in &listed {
        if sub.terminals.is_empty() || sub.terminals.contains(&t.id) {
            let agent = t.agent.as_ref();
            out.insert(
                t.id.clone(),
                (
                    agent.map_or(AgentStatus::Gone, |a| a.status),
                    agent.and_then(|a| a.message.clone()),
                ),
            );
        }
    }
    for id in &sub.terminals {
        out.entry(id.clone()).or_insert((AgentStatus::Gone, None));
    }
    Ok(out)
}

/// `events/poll`.
pub(super) fn poll(env: &Env, params: &Value) -> Result<Value, Rpc> {
    let sub = parse(params)?;
    if !sub.is_run() {
        return Err(Rpc::unsupported(sub.name, "poll"));
    }
    let max = match params.get("maxEvents") {
        None | Some(Value::Null) => MAX_EVENTS,
        Some(n) => n
            .as_u64()
            .filter(|n| *n > 0)
            .map(|n| n as usize)
            .ok_or_else(|| Rpc::invalid("`maxEvents` is a positive integer"))?,
    };
    let run = sub.run.clone().unwrap_or_default();
    let cursor = cursor_of(params, &sub)?;
    let source = RunSource::open(env, &sub)?;
    let (from, truncated) = source.start(cursor);
    let (mut fresh, last) = source.news(&sub, from);
    let more = fresh.len() > max;
    fresh.truncate(max);
    // A partial batch stops at its last record; the rest is the next poll.
    let position = if more {
        fresh.last().and_then(|e| e["seq"].as_i64()).unwrap_or(from)
    } else {
        last
    };
    let events: Vec<Value> = fresh
        .iter()
        .map(|r| {
            let mut o = run_occurrence(&sub, &run, r);
            if let Some(m) = o.as_object_mut() {
                m.remove("cursor");
            }
            o
        })
        .collect();
    Ok(json!({
        "events": events,
        "cursor": format!("{run}:{position}"),
        "truncated": truncated,
        "hasMore": more,
        "nextPollMs": POLL_MS,
    }))
}
