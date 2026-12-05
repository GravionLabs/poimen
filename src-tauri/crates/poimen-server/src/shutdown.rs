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
        {
            let mut inner = lock(&shared.inner);
            inner.schedules.halt();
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
        }
        shared.history.flush(); // Nothing is written once the lock is free.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, PtyHost, Server};

    #[test]
    fn a_second_shutdown_while_the_first_waits_only_answers() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config {
            socket: dir.path().join("server.sock"),
            state_file: dir.path().join("server.json"),
            history_dir: dir.path().join("history"),
            scrollback: 100,
            home: None,
            pty_host: PtyHost::launch(|_| Err("no terminal".into())),
        };
        let server = Server::bind(config).unwrap();
        let (done, ended) = std::sync::mpsc::channel();
        server.on_shutdown(move || done.send(()).unwrap());
        let keep = ServerShutdown {
            keep_terminals: true,
        };
        let answer = json!({ "shutting_down": true });
        assert_eq!(server_shutdown(&server.shared, keep).unwrap(), answer);
        assert_eq!(
            server_shutdown(&server.shared, ServerShutdown::default()).unwrap(),
            answer
        );
        ended.recv().unwrap();
        let log = std::fs::read_to_string(dir.path().join("server.log")).unwrap();
        assert_eq!(log.matches("shutting down").count(), 1, "{log}");
    }
}
