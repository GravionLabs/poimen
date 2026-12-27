//! `recover_server` (#2516, amends ADR 0009): after the connection to the local server ended, the
//! frontend asks it once. A server that ended without saying so in `server.log` crashed and is
//! started again, at most once in [`WINDOW`]; a server that was stopped on purpose is left alone.
//! It runs under `StartLock`, as every other start of the app. It only knows the server of this
//! computer: the servers of machines are never started.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::State;

use crate::backend::{BackendStatus, Outcome};
use crate::poimen_server::{self, Runner, SystemRunner};
use crate::{StartLock, server_paths, terminal_colors};

/// No second automatic start within this time of the last one.
const WINDOW: Duration = Duration::from_secs(10 * 60);

/// When this app run last started a crashed server, whatever came of it.
static LAST_START: Mutex<Option<Instant>> = Mutex::new(None);

/// What `recover_server` did.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Recovery {
    /// `started` (this call started the server), `connected` (a server already answers),
    /// `ignored` (the end was wanted or cannot be told from the log), `held` (a second unexpected
    /// end within [`WINDOW`]) or `failed` (the start did not work).
    pub state: &'static str,
    /// Why nothing runs (`held`, `failed`).
    pub reason: Option<String>,
    /// The path of `server.log`.
    pub log: String,
    /// The running server, as `ensure_backend` reports it (`started`, `connected`).
    pub status: Option<BackendStatus>,
}

/// Whether the server whose log is `log` ended without being asked to: no `server shutting down`
/// line after its last `server started` line, in `server.log` and the rotated `server.log.1`
/// before it. `false` when the log cannot be read or has no start.
fn ended_unexpectedly(log: &Path) -> bool {
    let Ok(current) = std::fs::read(log) else {
        return false;
    };
    let mut rotated = log.as_os_str().to_owned();
    rotated.push(".1");
    let older = std::fs::read(rotated).unwrap_or_default();
    // Newest first: what comes first decides.
    for bytes in [&current, &older] {
        for line in String::from_utf8_lossy(bytes).lines().rev() {
            // `<timestamp> <component> <message>`: names in a message never count.
            let Some((_, entry)) = line.split_once(' ') else {
                continue;
            };
            if entry.starts_with("server shutting down ") {
                return false;
            }
            if entry.starts_with("server started, ") {
                return true;
            }
        }
    }
    false
}

/// Starts the server again when it crashed; see the module. `last` is the time of the last
/// automatic start.
fn recover(runner: &impl Runner, log: &Path, last: &mut Option<Instant>, now: Instant) -> Recovery {
    let answer = |state, reason, status| Recovery {
        state,
        reason,
        log: log.display().to_string(),
        status,
    };
    let failed = |e| answer("failed", Some(server_paths::describe(e).to_string()), None);
    let connected = |outcome| answer("connected", None, Some(Ok(outcome).into()));
    // Another client was faster, or the app's own restart just ended: nothing to start.
    match poimen_server::ensure_running(runner, false) {
        Ok(Outcome::Disabled) => {}
        Ok(outcome) => return connected(outcome),
        Err(e) => return failed(e),
    }
    if !ended_unexpectedly(log) {
        return answer("ignored", None, None);
    }
    if last.is_some_and(|at| now.saturating_duration_since(at) < WINDOW) {
        let reason = format!(
            "poimen-server ended unexpectedly again within {} minutes of an automatic start; see {}",
            WINDOW.as_secs() / 60,
            log.display()
        );
        return answer("held", Some(reason), None);
    }
    match poimen_server::ensure_running(runner, true) {
        Ok(Outcome::Started) => {
            *last = Some(now);
            answer("started", None, Some(Ok(Outcome::Started).into()))
        }
        Ok(outcome) => connected(outcome),
        Err(e) => {
            *last = Some(now);
            failed(e)
        }
    }
}

/// Starts a crashed local server again; see the module.
#[tauri::command]
pub async fn recover_server(
    lock: State<'_, StartLock>,
    colors: State<'_, terminal_colors::TerminalColors>,
) -> Result<Recovery, String> {
    let lock = lock.0.clone();
    let colors = colors.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let log = server_paths::server_log_path();
        let mut last = LAST_START.lock().unwrap_or_else(|e| e.into_inner());
        let recovery = recover(
            &SystemRunner::new(),
            Path::new(&log),
            &mut last,
            Instant::now(),
        );
        if recovery.status.is_some() {
            // As after `ensure_backend`: the server answers color queries with the app's scheme.
            let _ = colors.push(&poimen_client::Client::default());
        }
        recovery
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "server_recovery_tests.rs"]
mod tests;
