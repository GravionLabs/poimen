//! `serve_with` on a fixed input that ends only once every request is answered: the end of the
//! input cancels a wait that still runs.

use std::io::{BufReader, Cursor, Read, Write};
use std::sync::mpsc::{self, Receiver, Sender};

use poimen_client::Client;
use poimen_console::mcp::{self, Env};
use serde_json::Value;

/// Blocks until the output drops its sender, then is at its end.
struct Open(Receiver<()>);

impl Read for Open {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        let _ = self.0.recv();
        Ok(0)
    }
}

struct Answers<'a> {
    out: &'a mut Vec<u8>,
    requests: usize,
    open: Option<Sender<()>>,
}

impl Write for Answers<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.out.extend_from_slice(bytes);
        let answers = self.out.iter().filter(|b| **b == b'\n').count();
        if answers >= self.requests {
            self.open = None;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Serves `input`, one message per line, and writes the answers to `out`.
pub fn serve_answered(client: &Client, env: &Env, input: String, out: &mut Vec<u8>) {
    let requests = input
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|m| m.get("id").is_some() && m.get("method").is_some())
        .count();
    let (tx, rx) = mpsc::channel();
    let mut answers = Answers {
        out,
        requests,
        open: (requests > 0).then_some(tx),
    };
    let input = BufReader::new(Cursor::new(input).chain(Open(rx)));
    mcp::serve_with(client, env, input, &mut answers).unwrap();
}
