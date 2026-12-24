//! A running `poimen mcp` over a pipe: its input stays open, its messages are read as they come.

use std::io::{BufReader, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use poimen_client::Client;
use poimen_console::mcp::{self, Env};
use serde_json::{Value, json};

pub const META: &str = "io.modelcontextprotocol/protocolVersion";
const WAIT: Duration = Duration::from_secs(20);

/// A line-per-message output that a test reads while the server runs.
struct Lines {
    tx: Sender<Value>,
    buf: Vec<u8>,
}

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(bytes);
        while let Some(at) = self.buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=at).collect();
            let _ = self.tx.send(serde_json::from_slice(&line).unwrap());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A running `poimen mcp` with its input and output.
pub struct Session {
    input: Option<std::io::PipeWriter>,
    output: Receiver<Value>,
}

impl Session {
    /// Writes one message as it is.
    pub fn write(&mut self, message: &Value) {
        writeln!(self.input.as_mut().expect("the input is open"), "{message}").unwrap();
    }

    /// A request of `2026-07-28`.
    pub fn send(&mut self, id: u64, method: &str, params: Value) {
        let mut params = params;
        params["_meta"] = json!({META: "2026-07-28"});
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
    }

    pub fn cancel(&mut self, id: u64) {
        self.write(
            &json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
            "params": {"requestId": id}}),
        );
    }

    pub fn next(&self) -> Value {
        self.output.recv_timeout(WAIT).expect("a message")
    }

    /// The next message with this method, heartbeats and others skipped.
    #[allow(dead_code)]
    pub fn next_of(&self, method: &str) -> Value {
        loop {
            let m = self.next();
            if m["method"] == method {
                return m;
            }
        }
    }

    /// The next message, which has to come within `limit`.
    #[allow(dead_code)]
    pub fn next_within(&self, limit: Duration) -> Value {
        self.output.recv_timeout(limit).expect("a message in time")
    }

    /// Ends the input and returns what is still written until the server returned, which it has
    /// to within `limit` after its last message.
    #[allow(dead_code)]
    pub fn end_within(&mut self, limit: Duration) -> Vec<Value> {
        self.input = None;
        let mut rest = Vec::new();
        loop {
            match self.output.recv_timeout(limit) {
                Ok(m) => rest.push(m),
                Err(RecvTimeoutError::Disconnected) => return rest,
                Err(RecvTimeoutError::Timeout) => panic!("serve_with did not return"),
            }
        }
    }
}

pub fn with_session<R>(client: &Client, env: &Env, body: impl FnOnce(&mut Session) -> R) -> R {
    let (read, write) = std::io::pipe().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let mut out = Lines {
                tx,
                buf: Vec::new(),
            };
            mcp::serve_with(client, env, BufReader::new(read), &mut out).unwrap();
        });
        let mut s = Session {
            input: Some(write),
            output: rx,
        };
        let r = body(&mut s);
        drop(s);
        r
    })
}
