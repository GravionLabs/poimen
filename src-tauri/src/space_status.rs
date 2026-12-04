//! The small space writes of the app: the name of a space, and its board lane (#1603, ADR 0028).

use poimen_client::ClientError;
use tauri::State;

use crate::{Shared, SharedMachines, machines, on_routed};

/// The error text of a server that does not know the request (an older server); the board tells
/// this one apart and makes the machine read-only.
pub const UNKNOWN_METHOD: &str = "unknown_method";

/// The text of a failed `space.set_status`.
pub fn error_text(err: ClientError) -> String {
    if err.is_unknown_method() {
        UNKNOWN_METHOD.to_owned()
    } else {
        err.to_string()
    }
}

/// Renames a space. A blank label is rejected here too; the UI checks first.
#[tauri::command]
pub async fn space_rename(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    space_id: String,
    label: String,
) -> Result<(), String> {
    let label = label.trim().to_owned();
    if label.is_empty() {
        return Err("The name of a space cannot be empty.".into());
    }
    on_routed(
        backend.inner(),
        machines.inner(),
        &space_id,
        move |b, id| b.rename_space(id, &label),
    )
    .await
}

/// Puts a space into a board lane: `space.set_status` on the server that owns the space, the only
/// write of the board. `before` is a space of the same server; its machine prefix is dropped (a
/// card of another server cannot be a neighbor).
#[tauri::command]
pub async fn space_set_status(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    space_id: String,
    status: String,
    before: Option<String>,
) -> Result<(), String> {
    let machine = machines::split_id(&space_id).0.map(str::to_owned);
    let before = before
        .filter(|b| !b.is_empty() && machines::split_id(b).0.map(str::to_owned) == machine)
        .map(|b| machines::split_id(&b).1.to_owned());
    on_routed(
        backend.inner(),
        machines.inner(),
        &space_id,
        move |b, id| b.set_space_status(id, &status, before.as_deref()),
    )
    .await
}
