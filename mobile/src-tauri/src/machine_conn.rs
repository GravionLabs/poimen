//! What the phone reads of a machine: two sessions, because a connection that sent
//! `events.subscribe` carries only events from then on. One asks `ping`, `space.list` and
//! `terminal.list`; the other is subscribed. The views get the answers of the lists and
//! `agent.status_changed`; any other event the server shows a device only makes a list stale,
//! which is asked again (the server's snapshot stays the truth).

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::{Value, json};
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
}

impl Lists {
    pub fn sent(&mut self, id: String, method: &'static str) {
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
        let mut events = open(machine, key).await?;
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
        let Some(method) = self.lists.answered(id) else {
            // The answer of a heartbeat ping.
            return Ok(None);
        };
        if line.get("error").is_some_and(|e| !e.is_null()) {
            return Err(refused(line));
        }
        Ok(Some(Data::Answer {
            method: method.to_string(),
            result: line["result"].clone(),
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
            None => Ok(Some(Data::Event {
                event: event.to_string(),
                data: line["data"].clone(),
            })),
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
