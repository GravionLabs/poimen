//! The reads behind the sidebar's resource popover (#1611): the processes of a terminal's tree
//! and its last memory and CPU peaks. Both are read when the popover opens, never in the
//! background; a remote terminal (`<machine>::<id>`) goes to its machine's server.

use poimen_client::protocol::{TerminalProcess, TerminalResourcesResult};
use tauri::State;

use crate::{Shared, SharedMachines, on_routed};

/// The processes of the terminal's tree, the host's child first. An older server answers the
/// error text `unknown_method`, which the sidebar reads as "no list".
#[tauri::command]
pub async fn terminal_processes(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
) -> Result<Vec<TerminalProcess>, String> {
    on_routed(backend.inner(), machines.inner(), &terminal_id, |b, id| {
        b.terminal_processes(id)
    })
    .await
}

/// The sampled history and the last peaks of the terminal.
#[tauri::command]
pub async fn terminal_resources(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
) -> Result<TerminalResourcesResult, String> {
    on_routed(backend.inner(), machines.inner(), &terminal_id, |b, id| {
        b.terminal_resources(id)
    })
    .await
}
