//! The line a panic of `poimen-server` or `poimen-pty-host` leaves in its log, written by their
//! panic hooks and read back by `poimen doctor`:
//! `<UTC timestamp> panic <thread> panicked at <file>:<line>: <message>`.

use std::panic::PanicHookInfo;

use crate::files::utc_now;

/// A message is cut at this many characters: it can quote the data the code was working on.
pub const MAX_MESSAGE: usize = 500;
const COMPONENT: &str = " panic ";
const MARK: &str = " panicked at ";

/// The line of a panic. Control characters become spaces, so it stays one line.
pub fn panic_line(
    time: &str,
    thread: &str,
    location: Option<(&str, u32)>,
    message: &str,
) -> String {
    let one_line = |text: &str, max: usize| -> String {
        text.chars()
            .take(max)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect()
    };
    let location = location.map_or_else(
        || "unknown".to_owned(),
        |(file, line)| format!("{file}:{line}"),
    );
    format!(
        "{time}{COMPONENT}{}{MARK}{location}: {}",
        one_line(thread, MAX_MESSAGE),
        one_line(message, MAX_MESSAGE)
    )
}

/// [`panic_line`] of now for what a panic hook is given, on the panicking thread. Never panics.
pub fn hook_line(info: &PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(no message)");
    panic_line(
        &utc_now(),
        std::thread::current().name().unwrap_or("<unnamed>"),
        info.location().map(|l| (l.file(), l.line())),
        message,
    )
}

/// The time of `line` when it is a [`panic_line`].
pub fn panic_time(line: &str) -> Option<&str> {
    let (time, rest) = line.split_at_checked(line.find(COMPONENT)?)?;
    (time.len() == 20 && time.ends_with('Z') && rest.contains(MARK)).then_some(time)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIME: &str = "2026-01-02T03:04:05Z";

    #[test]
    fn a_line_is_timestamp_component_thread_location_message() {
        assert_eq!(
            panic_line(TIME, "main", Some(("src/a.rs", 7)), "boom"),
            "2026-01-02T03:04:05Z panic main panicked at src/a.rs:7: boom"
        );
        assert_eq!(
            panic_line(TIME, "main", None, "boom"),
            "2026-01-02T03:04:05Z panic main panicked at unknown: boom"
        );
    }

    #[test]
    fn a_long_or_multi_line_message_stays_one_cut_line() {
        let line = panic_line(TIME, "a\nb", None, "x\r\ny\u{1b}z");
        assert!(
            line.ends_with("panic a b panicked at unknown: x  y z"),
            "{line}"
        );
        let long = panic_line(TIME, "t", None, &"é".repeat(MAX_MESSAGE + 1));
        assert_eq!(long.matches('é').count(), MAX_MESSAGE);
    }

    #[test]
    fn only_a_panic_line_has_a_panic_time() {
        let line = panic_line(TIME, "tokio runtime worker", Some(("a.rs", 1)), "boom");
        assert_eq!(panic_time(&line), Some(TIME));
        for other in [
            "",
            "thread 'main' panicked at src/a.rs:1:2:",
            "2026-01-02T03:04:05Z server a client said panic x panicked at y",
            "2026-01-02T03:04:05Z panic without the mark",
        ] {
            assert_eq!(panic_time(other), None, "{other}");
        }
    }
}
