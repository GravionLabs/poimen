//! `auto_restart_server` (#1293): the frontend asks it once it sees an outdated local server and
//! nothing of its own (a prompt draft, a pending question) would be lost. The decision itself is
//! `poimen_server::auto_restart`, made after reading the running server; this runs it at most once
//! per app session and serializes it with `ensure_backend` and `restart_server`.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::State;

use crate::backend::StartError;
use crate::poimen_server::auto_restart::Auto;
use crate::{Shared, StartLock, on_backend, terminal_colors};

/// Whether this app session already ran an automatic restart (whatever its result).
static ATTEMPTED: AtomicBool = AtomicBool::new(false);

/// What the automatic restart did, for the frontend.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct AutoRestartStatus {
    /// `restarted`, `held` (nothing was stopped: the notice and the confirmation stay) or `failed`
    /// (the restart ran and failed, or the server is still outdated).
    pub state: &'static str,
    pub reason: Option<String>,
}

impl From<Result<Auto, StartError>> for AutoRestartStatus {
    fn from(result: Result<Auto, StartError>) -> Self {
        let (state, reason) = match result {
            Ok(Auto::Restarted) => ("restarted", None),
            Ok(Auto::Held(reason)) => ("held", Some(reason)),
            Ok(Auto::StillOutdated(reason)) => ("failed", Some(reason)),
            Err(e) => ("failed", Some(e.to_string())),
        };
        Self { state, reason }
    }
}

/// Runs `restart` unless `attempted` says an earlier call of this session already restarted (or
/// tried to). A held restart stopped nothing and does not count as an attempt.
fn once(
    attempted: &AtomicBool,
    restart: impl FnOnce() -> Result<Auto, StartError>,
) -> AutoRestartStatus {
    if attempted.load(Ordering::SeqCst) {
        return AutoRestartStatus {
            state: "held",
            reason: Some("poimen restarts the server by itself at most once per session".into()),
        };
    }
    let result = restart();
    if !matches!(result, Ok(Auto::Held(_))) {
        attempted.store(true, Ordering::SeqCst);
    }
    result.into()
}

/// Restarts an outdated local server when the restart loses nothing; see the module.
#[tauri::command]
pub async fn auto_restart_server(
    backend: State<'_, Shared>,
    lock: State<'_, StartLock>,
    colors: State<'_, terminal_colors::TerminalColors>,
) -> Result<AutoRestartStatus, String> {
    let lock = lock.0.clone();
    let colors = colors.inner().clone();
    on_backend(backend.inner(), move |b| {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let status = once(&ATTEMPTED, || b.auto_restart_server());
        if status.state == "restarted" {
            let _ = colors.push(&poimen_client::Client::default());
        }
        Ok(status)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_runs_once_per_session() {
        let attempted = AtomicBool::new(false);
        assert_eq!(once(&attempted, || Ok(Auto::Restarted)).state, "restarted");
        let again = once(&attempted, || panic!("must not run a second time"));
        assert_eq!(again.state, "held");
    }

    #[test]
    fn a_failed_restart_is_not_tried_again() {
        let attempted = AtomicBool::new(false);
        let failed = once(&attempted, || {
            Err(StartError::Other("could not stop the server".into()))
        });
        assert_eq!(
            failed,
            AutoRestartStatus {
                state: "failed",
                reason: Some("could not stop the server".into())
            }
        );
        assert_eq!(once(&attempted, || Ok(Auto::Restarted)).state, "held");
    }

    #[test]
    fn a_held_restart_stopped_nothing_and_may_be_asked_again() {
        let attempted = AtomicBool::new(false);
        let held = once(&attempted, || {
            Ok(Auto::Held("1 write grant(s) are active".into()))
        });
        assert_eq!(held.state, "held");
        assert_eq!(once(&attempted, || Ok(Auto::Restarted)).state, "restarted");
    }

    #[test]
    fn a_server_still_outdated_afterwards_is_a_failure() {
        let status: AutoRestartStatus = Ok(Auto::StillOutdated("0.11.0 still runs".into())).into();
        assert_eq!(status.state, "failed");
        assert_eq!(status.reason.as_deref(), Some("0.11.0 still runs"));
    }

    #[test]
    fn the_fake_backend_cannot_be_restarted() {
        let fake = crate::backend_fake::FakeBackend::default();
        let status: AutoRestartStatus = crate::backend::Backend::auto_restart_server(&fake).into();
        assert_eq!(status.state, "failed");
    }
}
