//! Where the app finds the `agent-scripts` runner (ADR 0019 "In the apps", #1316): a script pane
//! runs the binary, the app itself only uses the library. Releases ship it next to the app
//! (`bundle.externalBin`, `agent-scripts-rc` on rc, built by `scripts/prepare-sidecar.sh` from the
//! tag of the git dependency); `pnpm tauri dev` finds it in `target/debug/` after
//! `scripts/prepare-sidecar.sh --dev`. Like `poimen-server` ([`crate::poimen_server`]) it is looked
//! for beside the app's own executable first, then on the login-shell `PATH`.

use std::path::PathBuf;

use poimen_client::protocol::CHANNEL;
pub use poimen_core::script_runner::NotFound;

/// The runner of this build: beside the running executable, else on the login-shell `PATH`.
pub fn locate() -> Result<PathBuf, NotFound> {
    poimen_core::script_runner::locate(CHANNEL)
}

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
