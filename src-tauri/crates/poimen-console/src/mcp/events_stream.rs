//! `events/stream` (#1302): one held request per subscription, its events as notifications on the
//! same output. `poimen mcp` keeps a thread per stream; a cancel or the end of the input stops it.
//! Nothing is written to a terminal and nothing is kept after the stream ends.

use super::events::{
    self, Rpc, RunSource, SUBSCRIPTION_ID, Sub, run_occurrence, terminal_occurrence, terminal_state,
};
use super::wait_any::watch_dirs;
use super::{Env, Wire};
use poimen_client::protocol::{AgentStatus, Event};
use poimen_client::{Client, ClientError, CloseOnDrop, EventStream};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

const HEARTBEAT_MS: u64 = 15_000;
const HEARTBEAT_MIN_MS: u64 = 100;
const HEARTBEAT_MAX_MS: u64 = 60_000;
/// How often a stream looks at its cancel flag.
const TICK: Duration = Duration::from_millis(50);

/// A subscription that passed its checks, before its thread runs.
pub(super) struct Stream {
    sub: Sub,
    heartbeat: Duration,
    truncated: bool,
    source: Source,
}

enum Source {
    Run {
        run: Box<RunSource>,
        /// Where the stream starts: the `seq` after which records are sent.
        seq: i64,
    },
    Terminals {
        events: Feed,
        state: BTreeMap<String, (AgentStatus, Option<String>)>,
    },
}

struct Files;

type Change = (String, AgentStatus, Option<String>);

/// The events of a subscription; dropping it ends the subscription.
struct Feed {
    events: mpsc::Receiver<Result<Event, ClientError>>,
    _subscription: CloseOnDrop,
}

impl Feed {
    fn new(stream: EventStream) -> Self {
        let (tx, events) = mpsc::channel();
        let _subscription = stream.close_on_drop();
        stream.forward(move |event| tx.send(event).is_ok());
        Self {
            events,
            _subscription,
        }
    }
}

/// What differs from `before` in `now`; a terminal that is no longer listed is gone.
fn changes(
    before: &BTreeMap<String, (AgentStatus, Option<String>)>,
    now: &BTreeMap<String, (AgentStatus, Option<String>)>,
) -> Vec<Change> {
    let absent = (AgentStatus::Gone, None);
    let ids: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
    ids.into_iter()
        .filter_map(|id| {
            let new = now.get(id).unwrap_or(&absent);
            (before.get(id).unwrap_or(&absent) != new).then(|| (id.clone(), new.0, new.1.clone()))
        })
        .collect()
}

/// Checks the request of `events/stream` and reads the starting position; the error is the
/// response, and no stream is opened.
pub(super) fn open(client: &Client, env: &Env, params: &Value) -> Result<Stream, Rpc> {
    let sub = events::parse(params)?;
    let heartbeat = match params.get("heartbeatMs") {
        None | Some(Value::Null) => HEARTBEAT_MS,
        Some(n) => n
            .as_u64()
            .ok_or_else(|| Rpc::invalid("`heartbeatMs` is a positive integer"))?
            .clamp(HEARTBEAT_MIN_MS, HEARTBEAT_MAX_MS),
    };
    let heartbeat = Duration::from_millis(heartbeat);
    if sub.is_run() {
        let cursor = events::cursor_of(params, &sub)?;
        let run = Box::new(RunSource::open(env, &sub)?);
        let (seq, truncated) = run.start(cursor);
        return Ok(Stream {
            sub,
            heartbeat,
            truncated,
            source: Source::Run { run, seq },
        });
    }
    // Subscribe first, read the state after: no change is missed.
    let events = Feed::new(
        client
            .subscribe()
            .map_err(|e| Rpc::invalid(e.to_string()))?,
    );
    let state = terminal_state(client, &sub)?;
    Ok(Stream {
        sub,
        heartbeat,
        truncated: false,
        source: Source::Terminals { events, state },
    })
}

fn note(method: &str, id: &Value, mut params: Value) -> Value {
    params["_meta"] = json!({SUBSCRIPTION_ID: id});
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}

/// The last frame of a stream: the empty result of the request.
fn finished(id: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": {"resultType": "complete", "_meta": {SUBSCRIPTION_ID: id}}})
}

impl Stream {
    /// Runs the stream until `cancel` is set or the output is gone; always ends with the final
    /// frame.
    pub(super) fn run(self, client: &Client, id: &Value, out: &Sender<Wire>, cancel: &AtomicBool) {
        let send = |v: Value| out.send(Wire::Out(v)).is_ok();
        let Stream {
            sub,
            heartbeat,
            truncated,
            source,
        } = self;
        match source {
            Source::Run { mut run, mut seq } => {
                let name = run.target.run.clone();
                let (wtx, wrx) = mpsc::channel();
                let watcher = watch_dirs(&run.dirs, move || {
                    let _ = wtx.send(Files);
                })
                .ok()
                .flatten();
                let active = |seq: i64| json!({"cursor": format!("{name}:{seq}"), "truncated": truncated, "heartbeatMs": heartbeat.as_millis() as u64});
                if !send(note("notifications/events/active", id, active(seq))) {
                    return;
                }
                // Read after the watcher is armed: a record written before is in the backlog,
                // one written after wakes the watcher.
                run.refresh();
                let mut pending = run.news(&sub, seq).0;
                let mut beat = Instant::now();
                loop {
                    for r in pending.drain(..) {
                        seq = seq.max(r["seq"].as_i64().unwrap_or(seq));
                        let o = run_occurrence(&sub, &name, &r);
                        if !send(note("notifications/events/event", id, o)) {
                            return;
                        }
                    }
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    if beat.elapsed() >= heartbeat {
                        beat = Instant::now();
                        run.refresh();
                        let hb = json!({"cursor": format!("{name}:{seq}")});
                        if !send(note("notifications/events/heartbeat", id, hb)) {
                            return;
                        }
                    }
                    if wrx.recv_timeout(TICK).is_ok() {
                        while wrx.try_recv().is_ok() {}
                        run.refresh();
                    }
                    pending = run.news(&sub, seq).0;
                }
                drop(watcher);
            }
            Source::Terminals {
                mut events,
                mut state,
            } => {
                let active = json!({"cursor": null, "truncated": false, "heartbeatMs": heartbeat.as_millis() as u64});
                if !send(note("notifications/events/active", id, active)) {
                    return;
                }
                let mut beat = Instant::now();
                while !cancel.load(Ordering::Relaxed) {
                    if beat.elapsed() >= heartbeat {
                        beat = Instant::now();
                        let hb = json!({"cursor": null});
                        if !send(note("notifications/events/heartbeat", id, hb)) {
                            return;
                        }
                    }
                    let Ok(result) = events.events.recv_timeout(TICK) else {
                        continue;
                    };
                    let changed: Vec<Change> = match result {
                        // The server ended the subscription (it fell behind, #2528) or is gone:
                        // subscribe again, then read the state and send what differs.
                        Err(e) => {
                            let again = client.resubscribe(e).map(Feed::new);
                            let again = again.map_err(|e| e.to_string()).and_then(|feed| {
                                let now = terminal_state(client, &sub)
                                    .map_err(|_| "cannot list the terminals".to_string())?;
                                Ok((feed, now))
                            });
                            match again {
                                Ok((feed, now)) => {
                                    events = feed;
                                    let changed = changes(&state, &now);
                                    state = now;
                                    changed
                                }
                                Err(reason) => {
                                    let error = json!({"error": {"code": -32603, "message": "the event stream ended", "data": {"reason": reason}}});
                                    send(note("notifications/events/terminated", id, error));
                                    break;
                                }
                            }
                        }
                        Ok(event) => {
                            let (terminal, status, message) = match event {
                                Event::AgentStatusChanged {
                                    terminal_id,
                                    status,
                                    message,
                                    ..
                                } => (terminal_id, status, message),
                                Event::TerminalClosed { terminal_id, .. }
                                | Event::TerminalExited { terminal_id, .. } => {
                                    (terminal_id, AgentStatus::Gone, None)
                                }
                                _ => continue,
                            };
                            if !state.contains_key(&terminal) {
                                // A terminal created since: it counts when it is in the space.
                                if !sub.terminals().is_empty() {
                                    continue;
                                }
                                match terminal_state(client, &sub) {
                                    Ok(now) if now.contains_key(&terminal) => state = now,
                                    _ => continue,
                                }
                            }
                            state.insert(terminal.clone(), (status, message.clone()));
                            vec![(terminal, status, message)]
                        }
                    };
                    for (terminal, status, message) in changed {
                        if sub.only_blocked() && status != AgentStatus::Blocked {
                            continue;
                        }
                        let o = terminal_occurrence(
                            client,
                            &sub,
                            &terminal,
                            status,
                            message.as_deref(),
                        );
                        if !send(note("notifications/events/event", id, o)) {
                            return;
                        }
                    }
                }
            }
        }
        send(finished(id));
    }
}
