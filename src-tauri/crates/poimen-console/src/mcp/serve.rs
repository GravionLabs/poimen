//! The stdio loop of `poimen mcp`: one JSON-RPC message per line. Short requests are answered in
//! order on the loop. An `events/stream` (#1302) and a tool call that can take long run on a
//! thread of their own, so their answers come when they are ready.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use poimen_client::Client;
use serde_json::Value;

use super::{Env, META_VERSION, STATELESS_VERSION, answer, error, events_stream, handle, tasks};

/// The tools that can wait: for an agent, a run, the user's yes or a start.
const LONG_TOOLS: [&str; 9] = [
    "wait_agent",
    "wait_any",
    "request_grant",
    "start_agent",
    "start_shell",
    "create_space",
    "prompt_agent",
    "stop_terminal",
    "write_terminal",
];

/// What the loop of [`serve_with`] waits for.
pub(super) enum Wire {
    /// A line of the input.
    Line(String),
    /// The input ended, or failed.
    End(Option<std::io::Error>),
    /// A message of a stream thread for the output.
    Out(Value),
    /// A thread is done: its request id and, for a tool call, the answer.
    Done(String, Option<Value>),
}

/// The requests that run on threads, by id, with the flag that ends them; `None` for a call that
/// cannot be cancelled (a write that may have happened already).
#[derive(Default)]
struct Running(HashMap<String, Option<Arc<AtomicBool>>>);

impl Running {
    fn cancel(&self, key: &str) {
        if let Some(Some(flag)) = self.0.get(key) {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn cancel_all(&self) {
        for flag in self.0.values().flatten() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    /// Forgets the request and returns the answer to write: none for a cancelled one.
    fn finish(&mut self, key: &str, reply: Option<Value>) -> Option<Value> {
        let cancelled = self
            .0
            .remove(key)
            .flatten()
            .is_some_and(|flag| flag.load(Ordering::Relaxed));
        reply.filter(|_| !cancelled)
    }
}

/// [`serve`](super::serve) with an explicit environment. It returns once the input ended and every
/// thread is done; the end of the input cancels the streams and the waits.
pub fn serve_with(
    client: &Client,
    env: &Env,
    input: impl BufRead + Send + 'static,
    out: &mut dyn Write,
) -> std::io::Result<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = tx.clone();
    std::thread::spawn(move || {
        for line in input.lines() {
            match line {
                Ok(line) => {
                    if reader.send(Wire::Line(line)).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let _ = reader.send(Wire::End(Some(e)));
                    return;
                }
            }
        }
        let _ = reader.send(Wire::End(None));
    });
    let mut write = |v: &Value| -> std::io::Result<()> {
        writeln!(out, "{v}")?;
        out.flush()
    };
    let mut running = Running::default();
    let ended = std::thread::scope(|scope| {
        let mut ended: std::io::Result<()> = Ok(());
        for wire in &rx {
            let reply = match wire {
                Wire::Out(v) => Some(v),
                Wire::Done(key, reply) => running.finish(&key, reply),
                Wire::End(e) => {
                    ended = e.map_or(Ok(()), Err);
                    break;
                }
                Wire::Line(line) if line.trim().is_empty() => None,
                Wire::Line(line) => match serde_json::from_str::<Value>(&line) {
                    Err(e) => Some(error(Value::Null, -32700, &format!("parse error: {e}"))),
                    Ok(message) => match threaded(&message) {
                        Some(Threaded::Cancel(key)) => {
                            running.cancel(&key);
                            None
                        }
                        Some(Threaded::Stream(id) | Threaded::Call { id, .. })
                            if running.0.contains_key(&id.to_string()) =>
                        {
                            Some(error(id, -32600, "a request with this id is running"))
                        }
                        Some(Threaded::Stream(id)) => {
                            let params = message.get("params").cloned().unwrap_or(Value::Null);
                            match events_stream::open(client, env, &params) {
                                Err(e) => Some(e.response(id)),
                                Ok(stream) => {
                                    let key = id.to_string();
                                    let cancel = Arc::new(AtomicBool::new(false));
                                    running.0.insert(key.clone(), Some(cancel.clone()));
                                    let out = tx.clone();
                                    scope.spawn(move || {
                                        stream.run(client, &id, &out, &cancel);
                                        let _ = out.send(Wire::Done(key, None));
                                    });
                                    None
                                }
                            }
                        }
                        Some(Threaded::Call { id, cancellable }) => {
                            let key = id.to_string();
                            let cancel = Arc::new(AtomicBool::new(false));
                            running
                                .0
                                .insert(key.clone(), cancellable.then(|| cancel.clone()));
                            let out = tx.clone();
                            scope.spawn(move || {
                                let reply = answer(client, env, &message, &cancel);
                                let _ = out.send(Wire::Done(key, reply));
                            });
                            None
                        }
                        None => handle(client, env, &message),
                    },
                },
            };
            if let Some(reply) = reply
                && let Err(e) = write(&reply)
            {
                ended = Err(e);
                break;
            }
        }
        running.cancel_all();
        ended
    });
    // What the threads sent while they ended: last frames of streams, answers of writes.
    while let Ok(wire) = rx.try_recv() {
        let reply = match wire {
            Wire::Out(v) => Some(v),
            Wire::Done(key, reply) => running.finish(&key, reply),
            Wire::Line(_) | Wire::End(_) => None,
        };
        if let Some(reply) = reply {
            write(&reply)?;
        }
    }
    ended
}

/// A message the loop does not answer by itself.
enum Threaded {
    /// `events/stream` of `2026-07-28`.
    Stream(Value),
    /// A tool call that can take long.
    Call { id: Value, cancellable: bool },
    /// `notifications/cancelled` with the id of a request.
    Cancel(String),
}

fn threaded(message: &Value) -> Option<Threaded> {
    let method = message.get("method").and_then(Value::as_str)?;
    let params = message.get("params");
    let stateless = params
        .and_then(|p| p.get("_meta"))
        .and_then(|m| m.get(META_VERSION))
        .and_then(Value::as_str)
        == Some(STATELESS_VERSION);
    match (method, message.get("id")) {
        ("notifications/cancelled", None) => params
            .and_then(|p| p.get("requestId"))
            .map(|r| Threaded::Cancel(r.to_string())),
        ("events/stream", Some(id)) => stateless.then(|| Threaded::Stream(id.clone())),
        ("tools/call", Some(id)) => {
            let params = params?;
            let name = params.get("name").and_then(Value::as_str)?;
            let wait = tasks::is_task_tool(name);
            // A wait as a task answers at once with its handle.
            let task = wait && stateless && tasks::declared(params);
            (LONG_TOOLS.contains(&name) && !task).then(|| Threaded::Call {
                id: id.clone(),
                cancellable: wait,
            })
        }
        _ => None,
    }
}
