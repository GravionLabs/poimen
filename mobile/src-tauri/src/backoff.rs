//! The timing of a machine's connection: the delay before the next attempt, and the heartbeat
//! that tells a live connection from a half-open one. Both are plain values over the times they
//! are given, so a test drives them without a clock.

use std::time::Duration;

use tokio::time::Instant;

/// The delays between attempts: doubling from `first` up to `cap`, and never giving up.
#[derive(Debug, Clone)]
pub struct Backoff {
    first: Duration,
    cap: Duration,
    next: Duration,
}

impl Backoff {
    pub fn new(first: Duration, cap: Duration) -> Self {
        Self {
            first,
            cap,
            next: first.min(cap),
        }
    }

    /// The delay before the next attempt; each call doubles the following one up to the cap.
    pub fn next_delay(&mut self) -> Duration {
        let delay = self.next;
        self.next = delay.saturating_mul(2).min(self.cap);
        delay
    }

    /// After a connection was made: the next failure waits the first delay again.
    pub fn reset(&mut self) {
        self.next = self.first.min(self.cap);
    }
}

/// What the heartbeat asks for at a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beat {
    /// Nothing arrived for an interval: ask the other end for a sign of life.
    Ping,
    /// Nothing arrived for the timeout: the connection is half-open, close it.
    Close,
}

/// The heartbeat of one connection: a ping after `interval` of silence, the end after `timeout`.
#[derive(Debug, Clone)]
pub struct Heartbeat {
    interval: Duration,
    timeout: Duration,
    last_heard: Instant,
    last_ping: Option<Instant>,
}

impl Heartbeat {
    /// `timeout` is longer than `interval`, so a ping gets its chance to be answered.
    pub fn new(interval: Duration, timeout: Duration, now: Instant) -> Self {
        Self {
            interval,
            timeout: timeout.max(interval),
            last_heard: now,
            last_ping: None,
        }
    }

    /// Something arrived from the other end at `at`; an earlier time than the last one changes
    /// nothing, so a connection that reports its quietest part does not ping on every line.
    pub fn heard(&mut self, at: Instant) {
        if at > self.last_heard {
            self.last_heard = at;
            self.last_ping = None;
        }
    }

    /// When [`Heartbeat::tick`] has something to do next.
    pub fn deadline(&self) -> Instant {
        let close = self.last_heard + self.timeout;
        match self.last_ping {
            Some(ping) => (ping + self.interval).min(close),
            None => (self.last_heard + self.interval).min(close),
        }
    }

    /// What to do at `now`: nothing before [`Heartbeat::deadline`].
    pub fn tick(&mut self, now: Instant) -> Option<Beat> {
        if now >= self.last_heard + self.timeout {
            return Some(Beat::Close);
        }
        let since = self.last_ping.unwrap_or(self.last_heard);
        if now >= since + self.interval {
            self.last_ping = Some(now);
            return Some(Beat::Ping);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn the_delay_doubles_up_to_the_cap_and_stays_there() {
        let mut backoff = Backoff::new(S, 10 * S);
        let delays: Vec<u64> = (0..7).map(|_| backoff.next_delay().as_secs()).collect();
        assert_eq!(delays, [1, 2, 4, 8, 10, 10, 10]);
    }

    #[test]
    fn a_reset_starts_again_at_the_first_delay() {
        let mut backoff = Backoff::new(S, 10 * S);
        backoff.next_delay();
        backoff.next_delay();
        backoff.reset();
        assert_eq!(backoff.next_delay(), S);
    }

    #[test]
    fn a_first_delay_above_the_cap_is_capped() {
        let mut backoff = Backoff::new(20 * S, 5 * S);
        assert_eq!(backoff.next_delay(), 5 * S);
        assert_eq!(backoff.next_delay(), 5 * S);
    }

    #[test]
    fn a_huge_cap_does_not_overflow() {
        let mut backoff = Backoff::new(S, Duration::MAX);
        for _ in 0..200 {
            backoff.next_delay();
        }
        assert_eq!(backoff.next_delay(), Duration::MAX);
    }

    #[test]
    fn silence_brings_a_ping_after_the_interval_and_the_end_after_the_timeout() {
        let start = Instant::now();
        let mut beat = Heartbeat::new(15 * S, 45 * S, start);
        assert_eq!(beat.deadline(), start + 15 * S);
        assert_eq!(beat.tick(start + 14 * S), None);
        assert_eq!(beat.tick(start + 15 * S), Some(Beat::Ping));
        // One ping per interval while nothing comes back.
        assert_eq!(beat.tick(start + 20 * S), None);
        assert_eq!(beat.deadline(), start + 30 * S);
        assert_eq!(beat.tick(start + 30 * S), Some(Beat::Ping));
        assert_eq!(beat.deadline(), start + 45 * S);
        assert_eq!(beat.tick(start + 45 * S), Some(Beat::Close));
    }

    #[test]
    fn an_answer_puts_the_end_off() {
        let start = Instant::now();
        let mut beat = Heartbeat::new(15 * S, 45 * S, start);
        assert_eq!(beat.tick(start + 15 * S), Some(Beat::Ping));
        beat.heard(start + 16 * S);
        assert_eq!(beat.deadline(), start + 31 * S);
        assert_eq!(beat.tick(start + 45 * S), Some(Beat::Ping));
        assert_eq!(beat.tick(start + 61 * S), Some(Beat::Close));
    }

    #[test]
    fn a_timeout_shorter_than_the_interval_is_raised_to_it() {
        let start = Instant::now();
        let mut beat = Heartbeat::new(10 * S, S, start);
        assert_eq!(beat.tick(start + 5 * S), None);
        assert_eq!(beat.tick(start + 10 * S), Some(Beat::Close));
    }
}
