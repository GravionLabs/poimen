//! Starting an agent in a terminal of poimen-server, with an account when one is chosen (ADR 0031,
//! #1351): the server checks the account in its user settings, keeps it on the terminal for a
//! resume and answers the environment the typed command line sets for the agent only.

use std::collections::BTreeMap;

use poimen_client::agent;
use poimen_core::harness::reports_with_first_turn;

use super::{PoimenBackend, lock};
use crate::backend::{AccountChoice, PromptOutcome};

/// The environment of the start: the account's, or none. Without an account a server that does
/// not know `terminal.set_account` (older than #1351) is fine: it has no account to clear.
fn account_env(
    backend: &PoimenBackend,
    terminal_id: &str,
    kind: &str,
    account: Option<&AccountChoice>,
) -> Result<BTreeMap<String, String>, String> {
    match account {
        Some(a) => backend
            .client
            .set_account(terminal_id, &a.agent, Some(&a.name))
            .map_err(|e| {
                if e.is_unknown_method() {
                    "this poimen-server cannot start an agent with an account; restart it".into()
                } else {
                    e.to_string()
                }
            }),
        None => match backend.client.set_account(terminal_id, kind, None) {
            Err(e) if e.is_unknown_method() => Ok(BTreeMap::new()),
            other => other.map_err(|e| e.to_string()),
        },
    }
}

/// Runs the agent in the terminal and returns when its `SessionStart` report arrives (30 s). A kind
/// without hooks (it shows no status) and one that reports only with its first turn (Codex) return
/// once the command is typed.
pub(super) fn start(
    backend: &PoimenBackend,
    terminal_id: &str,
    kind: &str,
    args: &[String],
    account: Option<&AccountChoice>,
    under: &str,
) -> Result<(), String> {
    let env = account_env(backend, terminal_id, kind, account)?;
    let client = &backend.client;
    // Only a kind with hooks reports `SessionStart`, and Codex not before its first turn; waiting
    // for any other would time out although it runs.
    let reports_at_start =
        poimen_protocol::HOOK_KINDS.contains(&kind) && !reports_with_first_turn(kind);
    let started = if reports_at_start {
        client
            .start_agent_under(terminal_id, &env, under, kind, args, agent::START_TIMEOUT)
            .map(drop)
    } else {
        client
            .start_unreported_under(terminal_id, &env, under, kind, args)
            .map(|start| {
                lock(&backend.unreported).insert(terminal_id.to_owned(), start);
            })
    };
    // Nothing was typed: the account must not stay for an agent started by hand later.
    if account.is_some() && matches!(started, Err(agent::AgentError::UnsupportedShell)) {
        let _ = client.set_account(terminal_id, kind, None);
    }
    started.map_err(|e| e.to_string())
}

/// A prompt for a terminal that lists no agent: typed only into one [`start`] did not wait for,
/// with no status to wait for.
pub(super) fn prompt_unreported(
    backend: &PoimenBackend,
    terminal_id: &str,
    text: &str,
) -> PromptOutcome {
    let failed = |message: String| PromptOutcome::Failed { message };
    let Some(start) = lock(&backend.unreported).get(terminal_id).cloned() else {
        return failed("no agent reported in this terminal".into());
    };
    match backend.client.prompt_unreported(terminal_id, &start, text) {
        Ok(()) => PromptOutcome::Started {
            status: "unknown".into(),
        },
        Err(e) => failed(e.to_string()),
    }
}
