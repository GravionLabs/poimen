//! Helpers of the TUI tests.

use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use poimen_console::tui::Options;
use ratatui::buffer::Buffer;

/// A TUI on the local server without a home, mirrored to `screen`.
pub fn tui_options(screen: &Arc<Mutex<Buffer>>) -> Options {
    Options {
        config: Default::default(),
        home: None,
        own_terminal: None,
        machine: false,
        mirror: Some(screen.clone()),
        issues: None,
        outer: Arc::new(Mutex::new(std::io::sink())),
    }
}

/// The mirrored screen as lines of text.
pub fn screen_text(screen: &Arc<Mutex<Buffer>>) -> String {
    region_text(screen, 0, 0)
}

/// The screen from column `left`, without its lowest `below` lines.
pub fn region_text(screen: &Arc<Mutex<Buffer>>, left: u16, below: u16) -> String {
    let buf = screen.lock().unwrap();
    let a = buf.area;
    (a.top()..a.bottom().saturating_sub(below))
        .map(|y| {
            (a.left().max(left)..a.right())
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Joins the TUI thread with a deadline: a TUI that does not end fails the test with its screen
/// instead of hanging it (#1355).
pub fn join_within<T>(handle: JoinHandle<T>, screen: &Arc<Mutex<Buffer>>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !handle.is_finished() {
        assert!(
            Instant::now() < deadline,
            "the TUI did not end:\n{}",
            screen_text(screen)
        );
        thread::yield_now();
    }
    handle.join().unwrap()
}
