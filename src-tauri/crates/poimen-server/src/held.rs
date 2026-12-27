//! The command `setupPolicy: "wait"` holds back (#992), kept with its terminal in `server.json`
//! so a restarted server waits for the setup again. One thread per hold waits for the marker.

use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, Instant};

use poimen_core::typed_line;
use serde::{Deserialize, Serialize};

use crate::{Shared, host, lock, now_millis, typing};
use marker::{SETUP_WAIT, answer};

mod marker;

const POLL: Duration = Duration::from_millis(200);
/// How long after a failed save of the removal the next try comes.
const SAVE_RETRY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HeldCommand {
    pub(crate) command: String,
    /// The file the setup writes `ok` or `fail` into.
    pub(crate) marker: PathBuf,
    /// When the hold started, milliseconds since the epoch, by the wall clock.
    pub(crate) since_ms: u64,
}

/// Holds `held` on the terminal and waits for its marker; nothing when the terminal has ended.
/// The caller persists.
pub(crate) fn hold(shared: &Arc<Shared>, terminal_id: &str, held: HeldCommand) {
    let mut inner = lock(&shared.inner);
    let Some(entry) = inner
        .terminals
        .iter_mut()
        .find(|t| t.info.id == terminal_id && t.host.is_some())
    else {
        return;
    };
    entry.held = Some(held);
    wait(shared, terminal_id);
}

/// Drops the marker file of a hold that ends without its command.
pub(crate) fn discard(held: Option<&HeldCommand>) {
    if let Some(held) = held {
        let _ = std::fs::remove_file(&held.marker);
    }
}

/// Starts the waiting thread of the hold of `terminal_id`. It ends with the hold (typed, or the
/// terminal ended) or with the server.
pub(crate) fn wait(shared: &Arc<Shared>, terminal_id: &str) {
    let (weak, id) = (Arc::downgrade(shared), terminal_id.to_owned());
    thread::spawn(move || watch(&weak, &id));
}

fn watch(weak: &Weak<Shared>, terminal_id: &str) {
    // A wall clock set back must not make the wait longer than this server's own count.
    let began = Instant::now();
    let mut unreadable = false;
    loop {
        let Some(shared) = weak.upgrade() else {
            return;
        };
        // Not held over the read of the marker.
        let held = lock(&shared.inner)
            .terminals
            .iter()
            .find(|t| t.info.id == terminal_id)
            .and_then(|t| t.held.clone());
        let Some(held) = held else {
            return;
        };
        let since_start = Duration::from_millis(now_millis().saturating_sub(held.since_ms));
        let waited = since_start.max(began.elapsed());
        let answer = answer(&held.marker, waited).unwrap_or_else(|e| {
            if !std::mem::replace(&mut unreadable, true) {
                shared.log(
                    "server",
                    &format!(
                        "terminal {terminal_id}: the setup marker {} cannot be read: {e}",
                        held.marker.display()
                    ),
                );
            }
            (waited >= SETUP_WAIT).then(|| "timeout".to_owned())
        });
        let pause = match answer {
            Some(answer) if release(&shared, terminal_id, &answer) => return,
            Some(_) => SAVE_RETRY,
            None => POLL,
        };
        drop(shared);
        thread::sleep(pause);
    }
}

/// Ends the hold: saves its removal, then types the command on `ok`, else a notice. A crash in
/// between loses the command instead of starting two agents. `false`: the removal could not be
/// saved, the hold stays.
fn release(shared: &Arc<Shared>, terminal_id: &str, answer: &str) -> bool {
    let mut inner = lock(&shared.inner);
    // Refused once the server shuts down: the next one types it. A shutdown waits for the write.
    let Ok(_typing) = shared.starting(&inner, terminal_id) else {
        return true;
    };
    let Some(index) = inner
        .terminals
        .iter()
        .position(|t| t.info.id == terminal_id)
    else {
        return true;
    };
    let entry = &mut inner.terminals[index];
    let Some(writer) = entry.host.as_ref().map(host::Handle::writer) else {
        return true;
    };
    let Some(held) = entry.held.take() else {
        return true;
    };
    if !shared.persist(&inner) {
        inner.terminals[index].held = Some(held);
        return false;
    }
    drop(inner);
    discard(Some(&held));
    let line = line(&held.command, answer);
    if let Err(e) = writer.write(typed_line::typed(&line).as_bytes()) {
        shared.log(
            "server",
            &format!("terminal {terminal_id}: the held command was not typed: {e}"),
        );
    }
    true
}

fn line(command: &str, answer: &str) -> String {
    if answer == "ok" {
        return command.to_owned();
    }
    let why = if answer == "fail" {
        "the setup failed"
    } else {
        "the setup did not finish"
    };
    let notice = format!("poimen: {why}; not started: {command}");
    format!("echo {}", typing::quote(&notice, cfg!(windows)))
}
