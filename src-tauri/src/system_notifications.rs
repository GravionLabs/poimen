//! One system notification of this computer: for an agent that turns blocked, failed or done, and
//! for "Send test" of Settings > Backend > Notifications.
//!
//! The app registers no action listener with the plugin, so a send never waits for the user
//! (`docs/agents/agents-and-hooks/status.md`; `tests/system_notifications_never_wait.rs`).

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri_plugin_notification::NotificationExt;

/// The title of a notification whose own title is empty.
const FALLBACK_TITLE: &str = "poimen";
const TITLE_CHARS: usize = 80;
const BODY_CHARS: usize = 240;

/// At most [`Gate::LIMIT`] sends start within any [`Gate::WINDOW`], so waiting sends cannot pile
/// up on the workers of the async runtime.
struct Gate {
    sent: VecDeque<Instant>,
}

impl Gate {
    const LIMIT: usize = 10;
    const WINDOW: Duration = Duration::from_secs(10);

    const fn new() -> Self {
        Self {
            sent: VecDeque::new(),
        }
    }

    /// Whether a send may start at `now`; an allowed one counts.
    fn allow(&mut self, now: Instant) -> bool {
        while self
            .sent
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= Self::WINDOW)
        {
            self.sent.pop_front();
        }
        let allowed = self.sent.len() < Self::LIMIT;
        if allowed {
            self.sent.push_back(now);
        }
        allowed
    }
}

static GATE: Mutex<Gate> = Mutex::new(Gate::new());

/// `text` as one line of plain text of at most `max` characters, ending in `…` when cut. `<` and
/// `>` are removed because the body is markup on Linux.
fn plain(text: &str, max: usize) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| !matches!(c, '<' | '>'))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    let cut: String = line.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// Hands the cleaned title and body to `show` when `gate` allows a send at `now`; `false` for a
/// send the gate dropped.
fn send(
    gate: &Mutex<Gate>,
    now: Instant,
    title: &str,
    body: &str,
    show: impl FnOnce(String, String) -> Result<(), String>,
) -> Result<bool, String> {
    let allowed = gate
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .allow(now);
    if !allowed {
        eprintln!("system notification not sent: too many in a short time");
        return Ok(false);
    }
    let mut title = plain(title, TITLE_CHARS);
    if title.is_empty() {
        title = FALLBACK_TITLE.into();
    }
    show(title, plain(body, BODY_CHARS))?;
    Ok(true)
}

/// Shows one system notification; `false` when too many were sent in a short time. It is `async`
/// so it stays off the main thread: the first send on macOS resolves the app's bundle.
#[tauri::command]
pub async fn system_notify(
    app: tauri::AppHandle,
    title: String,
    body: String,
) -> Result<bool, String> {
    send(&GATE, Instant::now(), &title, &body, |title, body| {
        app.notification()
            .builder()
            .title(title)
            .body(body)
            .show()
            .map_err(|e| e.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_makes_one_line_without_markup() {
        assert_eq!(plain("  a\n\tb\u{7}c   <b>d</b> ", 240), "a b c bd/b");
        assert_eq!(plain("a < b", 240), "a b");
        assert_eq!(plain(" \n<> ", 240), "");
    }

    #[test]
    fn plain_cuts_at_a_character_boundary_and_says_so() {
        assert_eq!(plain("äöü€", 4), "äöü€");
        assert_eq!(plain("äöü€x", 4), "äöü…");
        // No space before the ellipsis.
        assert_eq!(plain("ab cd", 4), "ab…");
    }

    #[test]
    fn a_gate_allows_ten_sends_within_any_ten_seconds() {
        let mut gate = Gate::new();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        for i in 0..10 {
            assert!(gate.allow(at(i * 100)), "send {i}");
        }
        assert!(!gate.allow(at(1_000)));
        assert!(!gate.allow(at(9_999)));
        // The first send left the window; a dropped one did not count.
        assert!(gate.allow(at(10_000)));
        assert!(!gate.allow(at(10_099)));
        assert!(gate.allow(at(10_100)));
    }

    #[test]
    fn a_send_shows_the_cleaned_text_with_a_fallback_title() {
        let gate = Mutex::new(Gate::new());
        let mut shown = Vec::new();
        for (title, body) in [(" <> ", "a\nb"), (&*"t".repeat(100), &*"b".repeat(300))] {
            let sent = send(&gate, Instant::now(), title, body, |t, b| {
                shown.push((t, b));
                Ok(())
            });
            assert_eq!(sent, Ok(true));
        }
        assert_eq!(shown[0], ("poimen".into(), "a b".into()));
        assert_eq!(shown[1].0.chars().count(), 80);
        assert_eq!(shown[1].1.chars().count(), 240);
    }

    #[test]
    fn a_send_the_gate_drops_shows_nothing_and_an_error_of_show_is_returned() {
        let gate = Mutex::new(Gate::new());
        let now = Instant::now();
        for _ in 0..10 {
            let failed = send(&gate, now, "t", "b", |_, _| Err("no service".into()));
            assert_eq!(failed, Err("no service".into()));
        }
        let dropped = send(&gate, now, "t", "b", |_, _| panic!("shown"));
        assert_eq!(dropped, Ok(false));
    }
}
