//! Closing the app (#1337): while the frontend holds unsaved files, closing the window or choosing
//! Quit asks it first (`close-requested`); its answer is `app_quit`.
//!
//! A quit the system forces (the macOS Dock menu, logout) reaches the app only as its exit.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Window, WindowEvent};

use crate::{Shared, StartLock, on_backend};

/// The menu id of "Quit".
pub const QUIT_MENU_ID: &str = "quit";

/// Whether the frontend holds unsaved files.
#[derive(Default)]
pub struct Unsaved(AtomicBool);

impl Unsaved {
    fn set(&self, unsaved: bool) {
        self.0.store(unsaved, Ordering::SeqCst);
    }

    fn any(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// The frontend says whether it holds unsaved files.
#[tauri::command]
pub fn set_unsaved(state: State<'_, Unsaved>, unsaved: bool) {
    state.set(unsaved);
}

/// Quits the app after the user answered the question about unsaved files.
#[tauri::command]
pub fn app_quit(app: AppHandle) {
    app.exit(0);
}

/// Hands a close request to the frontend while files are unsaved; `true` when it has to wait.
fn ask(app: &AppHandle) -> bool {
    let unsaved = app.state::<Unsaved>().any();
    if unsaved {
        let _ = app.emit("close-requested", ());
    }
    unsaved
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event
        && ask(window.app_handle())
    {
        api.prevent_close();
    }
}

/// Handles the "Quit" menu item; `false` for any other item.
pub fn on_menu(app: &AppHandle, id: &str) -> bool {
    if id != QUIT_MENU_ID {
        return false;
    }
    if !ask(app) {
        app.exit(0);
    }
    true
}

pub fn on_run_event(app: &AppHandle, event: RunEvent) {
    match event {
        // `code` is set for an exit the app asked for itself.
        RunEvent::ExitRequested {
            code: None, api, ..
        } if ask(app) => api.prevent_exit(),
        // Release controllers; the terminals keep running.
        RunEvent::Exit => app.state::<Shared>().close_streams(),
        _ => {}
    }
}

/// The confirmed "Quit poimen and stop server": stops the server (ending every terminal), then
/// quits the app. When the server cannot be stopped the app stays open and the error is returned.
#[tauri::command]
pub async fn quit_and_stop_server(
    app: AppHandle,
    backend: State<'_, Shared>,
    lock: State<'_, StartLock>,
) -> Result<(), String> {
    let lock = lock.0.clone();
    on_backend(backend.inner(), move |b| {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        b.stop_server().map_err(|e| e.to_string())
    })
    .await?;
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsaved_files_are_only_known_after_the_frontend_said_so() {
        let state = Unsaved::default();
        assert!(!state.any());
        state.set(true);
        assert!(state.any());
        state.set(false);
        assert!(!state.any());
    }

    #[test]
    fn the_menu_has_no_predefined_quit_that_would_skip_the_question() {
        let menu = include_str!("app_menu.rs");
        assert!(!menu.contains("PredefinedMenuItem::quit"));
        assert_eq!(menu.matches("quit_item(app)").count(), 2);
    }
}
