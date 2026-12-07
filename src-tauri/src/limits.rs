//! The commands of the limit state (ADR 0033, #1512): the readings of a server's accounts, the
//! early release of a held agent and the start gate of the app's agent starts (#1804). The server
//! owns readings and holds; the app asks again on `limits.changed`.

use poimen_client::protocol::LimitsSnapshot;
use poimen_client::{Client, ClientError};
use poimen_core::limit_gate::{self, StartGate, Thresholds};
use tauri::State;

use crate::{Shared, SharedMachines, on_backend, on_routed};

/// The readings of `client`'s server; none of one too old to know them.
fn readings(client: &Client) -> Result<LimitsSnapshot, String> {
    match client.limits() {
        Err(e) if e.is_unknown_method() => Ok(LimitsSnapshot::default()),
        result => result.map_err(|e| text(&e)),
    }
}

fn text(error: &ClientError) -> String {
    error.to_string()
}

/// `limits.get` of this computer's server, or of the machine `machine`.
#[tauri::command]
pub async fn limits_get(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    machine: Option<String>,
) -> Result<LimitsSnapshot, String> {
    let backend = match machine {
        Some(name) => machines.backend(&name)? as Shared,
        None => backend.inner().clone(),
    };
    on_backend(&backend, |b| match b.agent_client() {
        Some(client) => readings(client),
        None => Ok(LimitsSnapshot::default()),
    })
    .await
}

/// `limits.release` on the server that holds the agent of `terminal_id`.
#[tauri::command]
pub async fn limits_release(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
) -> Result<(), String> {
    on_routed(backend.inner(), machines.inner(), &terminal_id, |b, id| {
        b.agent_client()
            .ok_or("this backend has no limits")?
            .limits_release(id)
            .map_err(|e| text(&e))
    })
    .await
}

/// Why a start of `argv` (program first) with `account` needs the user's confirmation (ADR 0033 stage 1,
/// #1804): the reason when the account is at its start threshold, else `None`. No valid reading,
/// an older server and a start that is not gated ([`limit_gate::start_account`]) answer `None`.
fn gate_reason(
    client: &Client,
    thresholds: &Thresholds,
    argv: &[String],
    account: Option<&str>,
) -> Result<Option<String>, String> {
    let Some((agent, account)) = limit_gate::start_account(argv, account) else {
        return Ok(None);
    };
    let snapshot = readings(client)?;
    let account = snapshot.find(agent, &account);
    Ok(match limit_gate::start_gate_now(account, thresholds) {
        StartGate::Refused(reason) => Some(reason),
        StartGate::Open | StartGate::Unknown(_) => None,
    })
}

/// The start gate of an agent the user starts in the app: the readings of the server the agent
/// starts on (this computer's, or the one of `machine`), the thresholds of this computer's
/// settings. The start is `program` with `args`, or the shell line `command` when given.
#[tauri::command]
pub async fn limits_start_gate(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    program: String,
    args: Option<Vec<String>>,
    command: Option<String>,
    account: Option<String>,
    machine: Option<String>,
) -> Result<Option<String>, String> {
    let backend = match machine {
        Some(name) => machines.backend(&name)? as Shared,
        None => backend.inner().clone(),
    };
    let argv = match command {
        Some(line) => limit_gate::command_words(&line),
        None => std::iter::once(program)
            .chain(args.unwrap_or_default())
            .collect(),
    };
    on_backend(&backend, move |b| match b.agent_client() {
        Some(client) => {
            let thresholds = limit_gate::thresholds_in(crate::home_dir().as_deref());
            gate_reason(client, &thresholds, &argv, account.as_deref())
        }
        None => Ok(None),
    })
    .await
}
