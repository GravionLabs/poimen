//! The commands of the limit state (ADR 0033, #1512): the readings of a server's accounts and the
//! early release of a held agent. The server owns both; the app asks again on `limits.changed`.

use poimen_client::protocol::LimitsSnapshot;
use poimen_client::{Client, ClientError};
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
