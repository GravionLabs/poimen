//! `poimen wait`: the first of some terminals to be done, blocked, in error or gone. Each terminal
//! has the wait of `wait_agent` (`watch_exit_until` of `poimen-client`), so nothing is polled.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use poimen_client::agent::{Watched, watch_exit_until};
use poimen_client::protocol::AgentStatus;
use poimen_client::{Client, ClientError};
use serde_json::json;

use crate::cli::WaitArgs;
use crate::commands::status_word;
use crate::mcp::{is_final, is_terminal_id};
pub use crate::session_run::{EXIT_CONNECTION, EXIT_DONE};

pub const EXIT_FAILED: u8 = 1;
/// The code of `session run` for an agent that ended in `error`.
pub const EXIT_ERROR: u8 = crate::session_run::EXIT_ENDED;
pub const EXIT_BLOCKED: u8 = 7;
pub const EXIT_GONE: u8 = 8;
pub const EXIT_TIMEOUT: u8 = 9;

/// What ended the wait: a terminal and its state, or `None` for the deadline.
type Fired = Option<(String, Watched)>;

/// Waits and returns the exit code of the outcome.
pub fn run(client: &Client, args: &WaitArgs, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    // A timeout no clock can hold is no deadline.
    let deadline = args
        .timeout
        .and_then(|s| Instant::now().checked_add(Duration::from_secs(s)));
    let listed = match client.list_terminals(None) {
        Ok(listed) => listed,
        Err(e) => return failed(&e, err),
    };
    let known = |id: &str| listed.iter().any(|t| t.id == id);
    // A closed terminal is gone; a word the server never gives out is a mistake.
    if let Some(id) = args
        .terminals
        .iter()
        .find(|id| !known(id) && !is_terminal_id(id))
    {
        let _ = writeln!(err, "poimen: terminal {id} not found");
        return EXIT_FAILED;
    }
    let fired = match first(client, &args.terminals, deadline) {
        Ok(fired) => fired,
        Err(e) => return failed(&e, err),
    };
    let Some((id, seen)) = fired else {
        if args.json {
            let _ = writeln!(out, "{}", json!({"terminal": null, "status": "timeout"}));
        }
        let _ = writeln!(err, "poimen: timed out");
        return EXIT_TIMEOUT;
    };
    let message = seen
        .message
        .as_deref()
        .and_then(poimen_protocol::clean_message);
    let status = status_word(seen.status);
    if args.json {
        let mut answer = json!({"terminal": id, "status": status});
        if let Some(m) = message {
            answer["message"] = json!(m);
        }
        if let Some(code) = seen.exit_code {
            answer["exit_code"] = json!(code);
        }
        let _ = writeln!(out, "{answer}");
    } else {
        let _ = writeln!(out, "{id}  {status}");
        if let Some(m) = message {
            let _ = writeln!(out, "message: {m}");
        }
        if let Some(code) = seen.exit_code {
            let _ = writeln!(out, "exit code: {code}");
        }
    }
    match seen.status {
        AgentStatus::Done => EXIT_DONE,
        AgentStatus::Blocked => EXIT_BLOCKED,
        AgentStatus::Error => EXIT_ERROR,
        // `idle` and `working` end no wait.
        AgentStatus::Gone | AgentStatus::Idle | AgentStatus::Working => EXIT_GONE,
    }
}

fn failed(e: &ClientError, err: &mut dyn Write) -> u8 {
    let _ = writeln!(err, "poimen: {e}");
    match e {
        ClientError::Server { .. } => EXIT_FAILED,
        _ => EXIT_CONNECTION,
    }
}

/// The wait on one terminal; one the server no longer lists is `gone`.
fn watch(
    client: &Client,
    id: &str,
    deadline: Option<Instant>,
    cancel: &AtomicBool,
) -> Result<Watched, ClientError> {
    let seen = watch_exit_until(client, id, deadline, cancel, is_final)?;
    Ok(seen.unwrap_or(Watched {
        status: AgentStatus::Gone,
        message: None,
        timed_out: false,
        running: false,
        exit_code: None,
        verifying: false,
    }))
}

fn first(client: &Client, ids: &[String], deadline: Option<Instant>) -> Result<Fired, ClientError> {
    let cancel = AtomicBool::new(false);
    // What holds already is answered in the order of the arguments.
    for id in ids {
        let seen = watch(client, id, Some(Instant::now()), &cancel)?;
        if !seen.timed_out {
            return Ok(Some((id.clone(), seen)));
        }
    }
    if deadline.is_some_and(|at| at <= Instant::now()) {
        return Ok(None);
    }
    std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        for id in ids {
            let (tx, cancel) = (tx.clone(), &cancel);
            scope.spawn(move || {
                let seen = watch(client, id, deadline, cancel);
                let _ = tx.send((id, seen));
            });
        }
        let (id, seen) = rx.recv().expect("each wait sends its end");
        // The other waits end, so that the scope can.
        cancel.store(true, Ordering::Relaxed);
        let seen = seen?;
        Ok((!seen.timed_out).then(|| (id.clone(), seen)))
    })
}
