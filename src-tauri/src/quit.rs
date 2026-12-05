//! Closing the app (#1337): while the frontend holds unsaved files, closing the window or choosing
//! Quit asks it first (`close-requested`); its answer is `app_quit`.
//!
//! A quit the system forces (the macOS Dock menu, logout) reaches the app only as its exit.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Window, WindowEvent};

use crate::{Shared, StartLock, on_backend};

/// The menu id of "Quit".
pub const QUIT_MENU_ID: &str = "quit";

/// How long a close request may stay unanswered before a repeated one exits anyway.
const ANSWER_DEADLINE: Duration = Duration::from_secs(5);

/// What a close request or Quit leads to.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// Nothing is unsaved, or the webview did not answer in time: end the app.
    Exit,
    /// Ask the frontend (Save, Discard or Cancel) and wait for `app_quit`.
    Ask,
}

#[derive(Default)]
struct Pending {
    unsaved: bool,
    /// When `close-requested` was emitted and not yet answered.
    asked_at: Option<Instant>,
}

/// Whether the frontend holds unsaved files, and since when a question to it is open.
#[derive(Default)]
pub struct Unsaved(Mutex<Pending>);

impl Unsaved {
    fn lock(&self) -> std::sync::MutexGuard<'_, Pending> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Also ends an open question: the frontend answers with it (also on Cancel).
    fn set(&self, unsaved: bool) {
        let mut state = self.lock();
        state.unsaved = unsaved;
        state.asked_at = None;
    }

    #[cfg(test)]
    fn any(&self) -> bool {
        self.lock().unsaved
    }

    /// Decides a close request at `now`. The first one is asked and stamped; a repeated one
    /// exits when the question stayed unanswered for more than the deadline, else it asks again
    /// without moving the stamp.
    fn decide(&self, now: Instant) -> Verdict {
        let mut state = self.lock();
        if !state.unsaved {
            return Verdict::Exit;
        }
        match state.asked_at {
            Some(at) if now.saturating_duration_since(at) > ANSWER_DEADLINE => Verdict::Exit,
            Some(_) => Verdict::Ask,
            None => {
                state.asked_at = Some(now);
                Verdict::Ask
            }
        }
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
    let ask = app.state::<Unsaved>().decide(Instant::now()) == Verdict::Ask;
    if ask {
        let _ = app.emit("close-requested", ());
    }
    ask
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
    fn a_repeated_close_exits_only_after_the_deadline_without_an_answer() {
        let state = Unsaved::default();
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        assert_eq!(state.decide(at(0)), Verdict::Exit, "nothing unsaved");
        state.set(true);
        assert_eq!(state.decide(at(0)), Verdict::Ask);
        assert_eq!(state.decide(at(3)), Verdict::Ask);
        assert_eq!(state.decide(at(5)), Verdict::Ask, "exactly 5 s is not more");
        assert_eq!(state.decide(at(6)), Verdict::Exit);
    }

    #[test]
    fn an_answer_from_the_webview_starts_the_deadline_over() {
        let state = Unsaved::default();
        let t0 = Instant::now();
        state.set(true);
        assert_eq!(state.decide(t0), Verdict::Ask);
        state.set(true); // Cancel
        let later = t0 + Duration::from_secs(60);
        assert_eq!(state.decide(later), Verdict::Ask);
    }

    #[test]
    fn the_menu_has_no_predefined_quit_that_would_skip_the_question() {
        let menu = include_str!("app_menu.rs");
        assert!(!menu.contains("PredefinedMenuItem::quit"));
        assert_eq!(menu.matches("quit_item(app)").count(), 2);
    }
}
