//! The `agent-scripts` runner of the app (ADR 0019 "In the apps", #1316): the lookup is
//! `poimen_core::agent_scripts_bin`, shared with the scheduled runs of `poimen-server` (#1597).

pub use poimen_core::agent_scripts_bin::locate;

/// The path of the `agent-scripts` runner a script pane starts, or "agent-scripts not found".
#[tauri::command]
pub(crate) async fn agent_scripts_program() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        locate()
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
