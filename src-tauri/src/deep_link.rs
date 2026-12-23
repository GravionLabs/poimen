//! `poimen://` links the system hands to the app: from Launch Services on macOS, else as the
//! argument of a process. The text waits in [`PendingLink`] until the frontend takes it
//! (`item_link_take`), so a link that starts the app is not lost, and none is shown twice.

use std::ffi::OsString;
use std::sync::Mutex;

use poimen_core::item_link;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_deep_link::DeepLinkExt;

/// Says that a link waits; it carries no text, the frontend takes that with `item_link_take`.
const EVENT: &str = "item-link";

/// The link the frontend has not taken yet. A newer one replaces it: only one dialog can open.
#[derive(Default)]
pub struct PendingLink(Mutex<Option<String>>);

impl PendingLink {
    fn put(&self, text: String) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
    }

    fn take(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// The link that waits, once.
#[tauri::command]
pub(crate) fn item_link_take(pending: State<'_, PendingLink>) -> Option<String> {
    pending.take()
}

/// What the log says about a link. Never its text or the reason, which can quote the text: any web
/// page can write it.
fn log_line(text: &str) -> &'static str {
    match item_link::parse(text) {
        Ok(_) => "poimen: a poimen:// link came and was accepted",
        Err(_) => "poimen: a poimen:// link came and was refused",
    }
}

/// Takes the links from now on, and the one that started the app.
pub fn start(app: &AppHandle) {
    let handle = app.clone();
    app.deep_link().on_open_url(move |event| {
        receive(&handle, event.urls().pop().map(String::from));
    });
    // It came before anything could listen.
    let first = app.deep_link().get_current().ok().flatten();
    receive(app, first.and_then(|mut urls| urls.pop()).map(String::from));
}

fn receive(app: &AppHandle, text: Option<String>) {
    let Some(text) = text else { return };
    eprintln!("{}", log_line(&text));
    app.state::<PendingLink>().put(text);
    bring_to_front(app);
    let _ = app.emit(EVENT, ());
}

/// Shows the window of the running app: a link came, or the user started the app again.
pub fn bring_to_front(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// The environment Tauri and the updater restart the app with, without the link that started it:
/// both pass the arguments on, and the dialog would open again after an update. Managed before
/// `build`, it is kept instead of Tauri's own.
pub fn restart_env() -> tauri::Env {
    let mut env = tauri::Env::default();
    env.args_os = without_links(env.args_os);
    env
}

fn without_links(args: Vec<OsString>) -> Vec<OsString> {
    let is_link = |arg: &OsString| {
        arg.to_string_lossy()
            .split_once(':')
            .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("poimen"))
    };
    args.into_iter().filter(|arg| !is_link(arg)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn a_link_waits_until_it_is_taken_and_is_given_once() {
        let pending = PendingLink::default();
        assert_eq!(pending.take(), None);
        pending.put("poimen://task?repo=o/r&issue=1".into());
        assert_eq!(
            pending.take().as_deref(),
            Some("poimen://task?repo=o/r&issue=1")
        );
        assert_eq!(pending.take(), None);
    }

    #[test]
    fn a_newer_link_replaces_the_one_that_waits() {
        let pending = PendingLink::default();
        pending.put("poimen://task?repo=o/r&issue=1".into());
        pending.put("poimen://task?repo=o/r&issue=2".into());
        assert_eq!(
            pending.take().as_deref(),
            Some("poimen://task?repo=o/r&issue=2")
        );
        assert_eq!(pending.take(), None);
    }

    #[test]
    fn the_log_says_whether_a_link_was_accepted_and_nothing_of_its_text() {
        assert_eq!(
            log_line("poimen://task?repo=o/r&issue=1"),
            "poimen: a poimen:// link came and was accepted"
        );
        assert_eq!(
            log_line("poimen://task?repo=o/r&issue=1&secret=x"),
            "poimen: a poimen:// link came and was refused"
        );
    }

    #[test]
    fn a_restart_keeps_every_argument_but_the_link() {
        let args = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(
            without_links(args(&[
                "/opt/poimen",
                "--flag",
                "POIMEN://task?repo=o/r&issue=1",
                "C:\\poimen"
            ])),
            args(&["/opt/poimen", "--flag", "C:\\poimen"])
        );
    }

    #[test]
    fn the_stable_app_registers_only_poimen_and_the_rc_app_nothing() {
        let read = |text| serde_json::from_str::<Value>(text).unwrap();
        let base = read(include_str!("../tauri.conf.json"));
        let rc = read(include_str!("../tauri.rc.conf.json"));
        assert_eq!(
            base["plugins"]["deep-link"],
            json!({ "desktop": { "schemes": ["poimen"] } })
        );
        assert_eq!(rc["plugins"]["deep-link"], json!({ "desktop": [] }));
    }
}
