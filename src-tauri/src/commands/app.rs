//! The app and backend commands: snapshot, backend start and restart, version, channel, usage.

use tauri::{AppHandle, State};

use crate::backend;
use crate::{Shared, StartLock, home_dir, on_backend, settings, terminal_colors};

/// Workspaces, tabs and panes in one call; the frontend rebuilds its tree from it.
#[tauri::command]
pub(crate) async fn snapshot(backend: State<'_, Shared>) -> Result<backend::Snapshot, String> {
    on_backend(backend.inner(), |b| b.snapshot()).await
}

/// Version and protocol of the running backend; `None` when unreachable or too old.
#[tauri::command]
pub(crate) async fn backend_info(
    backend: State<'_, Shared>,
) -> Result<Option<backend::BackendInfo>, String> {
    on_backend(backend.inner(), |b| Ok(b.info())).await
}

/// Starts the backend server when nothing answers on its socket ,
/// then waits until it answers. Runs at start and on Retry; one at a time so a retry during a
/// start never launches a second server.
#[tauri::command]
pub(crate) async fn ensure_backend(
    backend: State<'_, Shared>,
    lock: State<'_, StartLock>,
    colors: State<'_, terminal_colors::TerminalColors>,
) -> Result<backend::BackendStatus, String> {
    let lock = lock.0.clone();
    let colors = colors.inner().clone();
    on_backend(backend.inner(), move |b| {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let status: backend::BackendStatus = b.ensure_running(true).into();
        // The server answers color queries with the scheme the frontend sent before it ran.
        let _ = colors.push(&poimen_client::Client::default());
        Ok(status)
    })
    .await
}

/// Stops the running server and starts the bundled one. Ends every terminal: the frontend calls it
/// only after the user confirmed which terminals end. Serialized with `ensure_backend`.
#[tauri::command]
pub(crate) async fn restart_server(
    backend: State<'_, Shared>,
    lock: State<'_, StartLock>,
    colors: State<'_, terminal_colors::TerminalColors>,
) -> Result<backend::BackendStatus, String> {
    let lock = lock.0.clone();
    let colors = colors.inner().clone();
    on_backend(backend.inner(), move |b| {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let status: backend::BackendStatus = b.restart_server().into();
        if status.state == "started" {
            let _ = colors.push(&poimen_client::Client::default());
        }
        Ok(status)
    })
    .await
}

/// The running poimen build's version (Tauri app version).
#[tauri::command]
pub(crate) fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// The release channel of this build (`stable` or `rc`, `POIMEN_CHANNEL` at build time); the
/// frontend shows `RC` in the title and the status bar.
#[tauri::command]
pub(crate) fn app_channel() -> poimen_client::protocol::Channel {
    poimen_client::protocol::CHANNEL
}

/// The Claude limit windows for the status bar (#784). With `usage.claude` off nothing is read
/// and nothing is sent; any failure is an error text (without the token) the frontend shows once.
#[tauri::command]
pub(crate) async fn usage_claude() -> Result<Vec<poimen_core::usage::Window>, String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    if !settings::load(&home).usage.claude {
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(move || {
        poimen_core::usage::claude_windows(&poimen_core::usage::System {
            home,
            login: poimen_core::usage::Login::Process,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
