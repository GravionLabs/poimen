//! Commands of one pane that ask the backend of its machine (`on_routed`): its name and the
//! acknowledgement of its agent.

use tauri::State;

use crate::{Shared, SharedMachines, on_routed};

/// Renames a pane; an empty label clears it.
#[tauri::command]
pub async fn pane_rename(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
    label: Option<String>,
) -> Result<(), String> {
    on_routed(
        backend.inner(),
        machines.inner(),
        &terminal_id,
        move |b, id| b.rename_terminal(id, label.as_deref()),
    )
    .await
}

/// Acknowledges the status of the agent of a pane (#1369): a done agent leaves the Done lane of
/// the agent board, on this Mac and in every other client of the server.
#[tauri::command]
pub async fn pane_mark_seen(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
) -> Result<(), String> {
    on_routed(
        backend.inner(),
        machines.inner(),
        &terminal_id,
        move |b, id| b.mark_seen(id),
    )
    .await
}
