//! `server.shutdown`: ends the terminals or lets their hosts run on for the next server.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use poimen_protocol::ServerShutdown;
use serde_json::json;

use crate::{ApiResult, Shared, close_entry, lock};

/// How long `server.shutdown` waits so its answer reaches the client first.
const SHUTDOWN_DELAY: Duration = Duration::from_millis(100);

/// Answers, then ends every terminal, or with `keep_terminals` lets the hosts run on for the next
/// server (ADR 0009); flushes the history, removes the socket, runs [`crate::Server::on_shutdown`].
/// Only the first request shuts down: a later one (also while the first waits) only answers, so
/// nothing is written after the first one released the lock and the next owner removed the files.
pub(crate) fn server_shutdown(shared: &Arc<Shared>, p: ServerShutdown) -> ApiResult {
    if shared.shutting_down.swap(true, Ordering::SeqCst) {
        return Ok(json!({ "shutting_down": true }));
    }
    let shared = Arc::clone(shared);
    thread::spawn(move || {
        thread::sleep(SHUTDOWN_DELAY);
        shared.log(
            "server",
            &format!(
                "shutting down {}",
                if p.keep_terminals {
                    "keeping the terminals"
                } else {
                    "and ending the terminals"
                }
            ),
        );
        lock(&shared.inner).schedules.halt();
        let late = {
            // A host that starts right now is ended or kept like the others.
            let mut inner = shared.lock_after_starts(|_| true);
            if p.keep_terminals {
                // The list with the last `seq` read from every host, then no write any more: a
                // host this server lets go is never reported as an exit here.
                shared.persist(&inner);
                shared.stopped.store(true, Ordering::SeqCst);
                for entry in std::mem::take(&mut inner.terminals) {
                    entry.stream.release();
                    if let Some(host) = entry.host {
                        host.release();
                    }
                }
            } else {
                let entries = std::mem::take(&mut inner.terminals);
                let mut events = Vec::new();
                for entry in entries {
                    let id = entry.info.id.clone();
                    close_entry(&shared, entry);
                    events.extend(inner.layout.remove_terminal(&id));
                }
                shared.apply(&inner, events);
                shared.stopped.store(true, Ordering::SeqCst);
            }
            std::mem::take(&mut inner.late)
        };
        // The late hosts of closed terminals are ended before the process is.
        for late in late.iter().filter(|l| l.is_closed()) {
            late.wait();
        }
        shared.history.flush();
        shared.log_forgotten_questions();
        // Nothing is written once the lock is free: what still runs finds the directory sealed.
        crate::sealed::seal(&shared.state_file);
        // Not on Windows: a named pipe has no file, and it goes with the process.
        if cfg!(unix) {
            let _ = std::fs::remove_file(&shared.socket);
        }
        // The next server may start (in the binary the process ends right after).
        lock(&shared.server_lock).take();
        if let Some(hook) = lock(&shared.on_shutdown).take() {
            hook();
        }
    });
    Ok(json!({ "shutting_down": true }))
}
