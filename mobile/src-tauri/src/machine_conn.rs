//! What the phone reads of a machine: two sessions, because a connection that sent
//! `events.subscribe` carries only events from then on. One asks `ping`, `space.list` and
//! `terminal.list`; the other is subscribed. The views get the answers of the lists and
//! `agent.status_changed`; any other event the server shows a device only makes a list stale,
//! which is asked again (the server's snapshot stays the truth). The views' requests (`agent.prompt`
//! and `agent.answer`, [`Call`]) go over the session that asks the lists.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::time::{Instant, timeout};

use crate::link::{Conn, Link, ServerInfo, open};
use crate::machines::PairedMachine;
use crate::relay::{LinkError, STEP_TIMEOUT};
use poimen_link::StaticKey;

/// The lists a device reads; both are asked on every new connection.
pub const LISTS: [&str; 2] = ["space.list", "terminal.list"];

/// What the views get of a machine.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Data {
    /// The answer of `space.list` or `terminal.list`: the whole list.
    Answer { method: String, result: Value },
    /// An event the views apply themselves (`agent.status_changed`).
    Event { event: String, data: Value },
}

/// The requests the views may send a machine; the server's allow-list (`device_allow.rs`) is the
/// guard, this one only keeps the core from becoming a general client.
pub const CALLS: [&str; 2] = ["agent.prompt", "agent.answer"];

/// Why a call of the views got no result: the machine's error (`code` and `message` of its
/// answer, shown verbatim), or a `code` of the core (`not_connected`, `connection_ended`,
/// `timeout`, `not_allowed`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CallError {
    pub code: String,
    pub message: String,
}

impl CallError {
    pub fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.to_string(),
            message: message.to_string(),
        }
    }
}

/// The answer of a call: its `result`, or why there is none.
pub type CallReply = Result<Value, CallError>;

/// A request of the views to a machine, with where its answer goes.
#[derive(Debug)]
pub struct Call {
    pub method: &'static str,
    pub params: Value,
    pub reply: oneshot::Sender<CallReply>,
}

impl Call {
    /// Answers the call with `error`; a caller that gave up is no error.
    pub fn fail(self, error: CallError) {
        let _ = self.reply.send(Err(error));
    }
}

/// The reply of a machine's answer `line` to a call.
fn call_reply(line: &Value) -> CallReply {
    match line.get("error").filter(|e| !e.is_null()) {
        Some(error) => Err(CallError {
            code: error["code"].as_str().unwrap_or("error").to_string(),
            message: error["message"].as_str().unwrap_or("refused").to_string(),
        }),
        None => Ok(line["result"].clone()),
    }
}

/// Whether the answer to `call` makes the terminal list be asked again: its question closed, or
/// its caller gave up waiting (`timeout`) while the machine may have acted on it.
fn asks_terminals_again(call: &Call, reply: &CallReply) -> bool {
    call.reply.is_closed() || closes_question(call.method, reply)
}

/// Whether the answer of `method` says the agent's question is no longer open: the question went
/// away without a status event (answered at the terminal before the hook's report, or replaced),
/// so the terminal list is asked again.
fn closes_question(method: &str, reply: &CallReply) -> bool {
    method == "agent.answer"
        && reply
            .as_ref()
            .is_ok_and(|result| result["refused"] == json!("stale"))
}

/// Whether a status event leaves the views without the agent's question: `agent.status_changed`
/// does not carry `question`, only `terminal.list` does, so a `blocked` agent's list is asked
/// again for the dialog it waits on.
pub fn needs_question(event: &str, data: &Value) -> bool {
    event == "agent.status_changed" && data["status"] == json!("blocked")
}

/// The list a shown event makes stale; `None` for an event the views apply themselves.
pub fn stale_list(event: &str) -> Option<&'static str> {
    if event.starts_with("space.") || event.starts_with("tab.") {
        Some("space.list")
    } else if event.starts_with("terminal.") {
        Some("terminal.list")
    } else {
        None
    }
}

/// The list requests in flight and those due. A list made stale while one is in flight is asked
/// again once it is answered, so a change between the server's answer and its arrival is never
/// lost, and a burst of events asks each list at most twice. What is due is sent by
/// [`MachineConn::flush`], never while a line is read: reading stays cancel-safe.
#[derive(Debug, Default)]
pub struct Lists {
    in_flight: HashMap<String, &'static str>,
    stale: HashSet<&'static str>,
    due: Vec<&'static str>,
    /// The status events since the last `terminal.list` was sent, by terminal id. Events and
    /// answers come over two sessions, so an answer read after an event may be older than it.
    newer: HashMap<String, Value>,
}

impl Lists {
    pub fn sent(&mut self, id: String, method: &'static str) {
        if method == "terminal.list" {
            self.newer.clear();
        }
        self.in_flight.insert(id, method);
    }

    /// `method` is to be asked: due now, or again after the answer of the one in flight.
    pub fn invalidate(&mut self, method: &'static str) {
        if self.in_flight.values().any(|m| *m == method) {
            self.stale.insert(method);
        } else if !self.due.contains(&method) {
            self.due.push(method);
        }
    }

    /// The list of the answer `id`, made due again when it went stale in flight; `None` for
    /// another answer.
    pub fn answered(&mut self, id: &str) -> Option<&'static str> {
        let method = self.in_flight.remove(id)?;
        if self.stale.remove(method) {
            self.invalidate(method);
        }
        Some(method)
    }

    /// Notes the data of an `agent.status_changed`.
    pub fn status_event(&mut self, data: &Value) {
        if let Some(id) = data["terminal_id"].as_str() {
            self.newer.insert(id.to_owned(), data.clone());
        }
    }

    /// Puts the statuses of the events since the request into the answer of `terminal.list`.
    pub fn overtake(&self, result: &mut Value) {
        let terminals = result["terminals"].as_array_mut();
        for terminal in terminals.into_iter().flatten() {
            let Some(data) = terminal["id"].as_str().and_then(|id| self.newer.get(id)) else {
                continue;
            };
            let status = &data["status"];
            if status == "gone" {
                terminal["agent"] = Value::Null;
                continue;
            }
            terminal["agent"]["status"] = status.clone();
            if status != "blocked"
                && let Some(agent) = terminal["agent"].as_object_mut()
            {
                agent.remove("question");
            }
        }
    }

    /// The lists to ask now, in the order they became due.
    pub fn take_due(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.due)
    }
}

/// The two sessions with a machine.
pub struct MachineConn {
    requests: Link,
    events: Link,
    lists: Lists,
    /// The calls in flight by request id; dropped with the connection, which tells their callers.
    calls: HashMap<String, Call>,
}

/// Why the machine refused a request, from the `error` of its answer.
fn refused(line: &Value) -> LinkError {
    let message = line["error"]["message"].as_str().unwrap_or("refused");
    LinkError::Machine(message.to_string())
}

impl MachineConn {
    /// Opens both sessions with `machine`, subscribes, then asks both lists (after the
    /// subscription, so no change between them is missed).
    pub async fn open(
        machine: &PairedMachine,
        key: &StaticKey,
    ) -> Result<(Self, ServerInfo), LinkError> {
        let mut requests = open(machine, key).await?;
        let info = requests.ping().await?;
        // The machine just accepted the key: an unanswered second session is no refusal of it.
        let mut events = open(machine, key).await.map_err(|e| match e {
            LinkError::Unanswered => LinkError::Closed,
            e => e,
        })?;
        let id = events.send_request("events.subscribe", json!({})).await?;
        let answer = timeout(STEP_TIMEOUT, events.next_line())
            .await
            .map_err(|_| LinkError::Timeout)??;
        if answer["id"] != json!(id) || answer["result"]["subscribed"] != json!(true) {
            return Err(refused(&answer));
        }
        let mut conn = Self {
            requests,
            events,
            lists: Lists::default(),
            calls: HashMap::new(),
        };
        for method in LISTS {
            conn.lists.invalidate(method);
        }
        conn.flush().await?;
        Ok((conn, info))
    }

    fn answer(&mut self, line: &Value) -> Result<Option<Data>, LinkError> {
        let Some(id) = line["id"].as_str() else {
            return Ok(None);
        };
        if let Some(call) = self.calls.remove(id) {
            let reply = call_reply(line);
            if asks_terminals_again(&call, &reply) {
                self.lists.invalidate("terminal.list");
            }
            let _ = call.reply.send(reply);
            return Ok(None);
        }
        let Some(method) = self.lists.answered(id) else {
            // The answer of a heartbeat ping.
            return Ok(None);
        };
        if line.get("error").is_some_and(|e| !e.is_null()) {
            return Err(refused(line));
        }
        let mut result = line["result"].clone();
        if method == "terminal.list" {
            self.lists.overtake(&mut result);
        }
        Ok(Some(Data::Answer {
            method: method.to_string(),
            result,
        }))
    }

    fn event(&mut self, line: &Value) -> Result<Option<Data>, LinkError> {
        let Some(event) = line["event"].as_str() else {
            // The last line of a revoked device: why the events end.
            return Err(refused(line));
        };
        match stale_list(event) {
            Some(method) => {
                self.lists.invalidate(method);
                Ok(None)
            }
            None => {
                if event == "agent.status_changed" {
                    self.lists.status_event(&line["data"]);
                }
                if needs_question(event, &line["data"]) {
                    self.lists.invalidate("terminal.list");
                }
                Ok(Some(Data::Event {
                    event: event.to_string(),
                    data: line["data"].clone(),
                }))
            }
        }
    }
}

impl Conn for MachineConn {
    /// Awaits nothing but the reads, which keep a line that arrived half in their buffer: a
    /// `select!` that drops this future loses nothing.
    async fn heard(&mut self) -> Result<Option<Data>, LinkError> {
        tokio::select! {
            line = self.requests.next_line() => self.answer(&line?),
            line = self.events.next_line() => self.event(&line?),
        }
    }

    async fn flush(&mut self) -> Result<(), LinkError> {
        for method in self.lists.take_due() {
            let id = self.requests.send_request(method, json!({})).await?;
            self.lists.sent(id, method);
        }
        Ok(())
    }

    async fn call(&mut self, call: Call) -> Result<(), LinkError> {
        let Call {
            method,
            params,
            reply,
        } = call;
        let id = self.requests.send_request(method, params).await?;
        let sent = Call {
            method,
            params: Value::Null,
            reply,
        };
        self.calls.insert(id, sent);
        Ok(())
    }

    /// A `ping` request on the one session, a WebSocket ping on the subscribed one, which reads
    /// no request: each session then hears something back while its path holds.
    async fn ping(&mut self) -> Result<(), LinkError> {
        self.requests.send_request("ping", json!({})).await?;
        self.events.send_ping().await
    }

    /// The quieter session counts: an events session that went half-open while the other one
    /// answers is noticed too.
    fn last_heard(&self) -> Instant {
        self.requests.last_heard().min(self.events.last_heard())
    }
}

#[cfg(test)]
#[path = "machine_conn_tests.rs"]
mod tests;
