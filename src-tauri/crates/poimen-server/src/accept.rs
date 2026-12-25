//! The accept loop of the server. A failed accept (no file descriptor left) is followed by a
//! pause, so the loop does not spin on a core, and repeated failures do not fill `server.log`.

use std::io;
use std::time::{Duration, Instant};

const FIRST_PAUSE: Duration = Duration::from_millis(50);
const MAX_PAUSE: Duration = Duration::from_secs(1);
const LOG_EVERY: Duration = Duration::from_secs(10);

/// Hands every connection `next` returns to `handle` until it returns `None`. After a failure
/// it pauses, twice as long after each further one and at most a second; a success starts over.
/// A failure is logged at most once per ten seconds, with the number of those left out.
pub(crate) fn run<T>(
    mut next: impl FnMut() -> Option<io::Result<T>>,
    mut handle: impl FnMut(T),
    mut now: impl FnMut() -> Instant,
    mut wait: impl FnMut(Duration),
    mut log: impl FnMut(&str),
) {
    let mut pause = FIRST_PAUSE;
    let mut logged: Option<Instant> = None;
    let mut left_out = 0_u64;
    while let Some(accepted) = next() {
        match accepted {
            Ok(connection) => {
                pause = FIRST_PAUSE;
                handle(connection);
            }
            Err(e) => {
                let now = now();
                if logged.is_none_or(|at| now.duration_since(at) >= LOG_EVERY) {
                    log(&match left_out {
                        0 => format!("accept failed: {e}"),
                        n => format!("accept failed: {e} ({n} more since the last line)"),
                    });
                    logged = Some(now);
                    left_out = 0;
                } else {
                    left_out += 1;
                }
                wait(pause);
                pause = (pause * 2).min(MAX_PAUSE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// Time passes only in the pauses, which are returned in milliseconds.
    fn drive(results: Vec<io::Result<u8>>) -> (Vec<u8>, Vec<u64>, Vec<String>) {
        let mut results = results.into_iter();
        let now = Cell::new(Instant::now());
        let (mut handled, mut pauses, mut lines) = (Vec::new(), Vec::new(), Vec::new());
        run(
            || results.next(),
            |c| handled.push(c),
            || now.get(),
            |time| {
                now.set(now.get() + time);
                pauses.push(u64::try_from(time.as_millis()).unwrap());
            },
            |l| lines.push(l.to_string()),
        );
        (handled, pauses, lines)
    }

    fn failed() -> io::Result<u8> {
        Err(io::Error::other("no descriptors"))
    }

    #[test]
    fn the_pause_grows_to_a_second_and_a_success_starts_it_over() {
        let mut results: Vec<_> = (0..7).map(|_| failed()).collect();
        results.push(Ok(7));
        results.push(failed());
        let (handled, pauses, _) = drive(results);
        assert_eq!(handled, vec![7]);
        assert_eq!(pauses, vec![50, 100, 200, 400, 800, 1000, 1000, 50]);
    }

    #[test]
    fn a_hundred_failures_are_logged_once_per_ten_seconds() {
        // The pauses add up to 95.55 s before the last failure: a line at the start and one
        // for each of the nine times ten seconds passed.
        let (_, pauses, lines) = drive((0..100).map(|_| failed()).collect());
        assert_eq!(pauses.len(), 100);
        assert_eq!(lines.len(), 10);
        assert_eq!(lines[0], "accept failed: no descriptors");
        assert_eq!(
            lines[1],
            "accept failed: no descriptors (13 more since the last line)"
        );
    }
}
