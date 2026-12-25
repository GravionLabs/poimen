//! `limits.report` (#1798, ADR 0033): the readings a runner saw in the stream-json output of a
//! Claude run, the second writer of the store. A reported window stands until the endpoint is read
//! after it.

use poimen_core::usage::is_claude_window;
use poimen_protocol::{
    CLAUDE_AGENT, DEFAULT_ACCOUNT, Event, LimitReading, LimitsReport, ReportedWindow,
};

use super::{Account, State, claude, logins, same};
use crate::{ApiResult, Shared, invalid, lock, notify_declared, now_millis, terminal_mut};

/// Puts each of `newer` into `readings`, over the one of its window.
pub(super) fn merge(readings: &mut Vec<LimitReading>, newer: Vec<LimitReading>) {
    for reading in newer {
        match readings.iter_mut().find(|r| r.window == reading.window) {
            Some(old) => *old = reading,
            None => readings.push(reading),
        }
    }
}

impl State {
    /// Takes a report read at `read_at`; true when a reading or the error changed. A window read
    /// later, by the endpoint or another report, stays. A report that updates a window ends the
    /// error: the account has a current reading again.
    pub(super) fn report(
        &mut self,
        account: &Account,
        windows: &[ReportedWindow],
        read_at: u64,
    ) -> bool {
        let entry = self.accounts.entry(account.clone()).or_default();
        if read_at < entry.endpoint_at {
            return false;
        }
        let newer: Vec<LimitReading> = windows
            .iter()
            .filter(|w| is_claude_window(&w.window) && w.utilization >= 0.0)
            .filter(|w| {
                !entry
                    .readings
                    .iter()
                    .any(|r| r.window == w.window && r.read_at > read_at)
            })
            .map(|w| LimitReading {
                agent: account.0.to_owned(),
                account: account.1.clone(),
                window: w.window.clone(),
                utilization: Some(w.utilization),
                resets_at: w.resets_at.clone(),
                read_at,
            })
            .collect();
        if newer.is_empty() {
            return false;
        }
        let before = entry.readings.clone();
        merge(&mut entry.readings, newer);
        let had_error = entry.error.take().is_some();
        had_error || !same(&before, &entry.readings)
    }
}

impl Shared {
    /// `limits.report`: updates the windows of a Claude account. An unknown terminal or account is
    /// an error and changes nothing.
    pub(crate) fn limits_report(&self, p: LimitsReport) -> ApiResult {
        let name = match (p.account, p.terminal_id) {
            (Some(account), _) => account,
            (None, Some(id)) => {
                let mut inner = lock(&self.inner);
                let account = terminal_mut(&mut inner, &id)?.info.account.clone();
                account.unwrap_or_else(|| DEFAULT_ACCOUNT.to_owned())
            }
            (None, None) => DEFAULT_ACCOUNT.to_owned(),
        };
        let known = logins(self, &[])
            .iter()
            .any(|((agent, account), _)| *agent == CLAUDE_AGENT && *account == name);
        if !known {
            return Err(invalid(format!("no claude account {name}")));
        }
        // A read time ahead of the clock would keep every later reading out.
        let read_at = p.read_at.min(now_millis());
        if lock(&self.limits.state).report(&claude(&name), &p.windows, read_at) {
            notify_declared(&mut lock(&self.subscribers), &Event::LimitsChanged {});
        }
        Ok(serde_json::json!({}))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use poimen_core::usage::Window;

    use super::*;

    fn endpoint(s: &mut State, percent: f64, read_at: u64) -> bool {
        let windows = vec![Window {
            label: "5h".into(),
            used_percent: Some(percent),
            resets_at: None,
        }];
        s.apply(&claude("a"), Ok(windows), Instant::now(), read_at)
    }

    fn report(s: &mut State, window: &str, utilization: f64, read_at: u64) -> bool {
        let windows = [ReportedWindow {
            window: window.into(),
            utilization,
            resets_at: None,
        }];
        s.report(&claude("a"), &windows, read_at)
    }

    fn uses(s: &State) -> Vec<(String, f64, u64)> {
        s.snapshot().accounts[0]
            .readings
            .iter()
            .map(|r| (r.window.clone(), r.utilization.unwrap(), r.read_at))
            .collect()
    }

    fn u(window: &str, utilization: f64, read_at: u64) -> (String, f64, u64) {
        (window.to_owned(), utilization, read_at)
    }

    #[test]
    fn a_report_updates_only_the_windows_it_names() {
        let mut s = State::default();
        endpoint(&mut s, 40.0, 10);
        assert!(report(&mut s, "seven_day", 0.7, 20));
        assert_eq!(uses(&s), [u("five_hour", 0.4, 10), u("seven_day", 0.7, 20)]);
        assert!(!report(&mut s, "seven_day", 0.7, 30), "nothing new to say");
        assert!(!report(&mut s, "premium_monthly", 0.1, 40));
    }

    #[test]
    fn an_older_report_never_replaces_a_newer_reading() {
        let mut s = State::default();
        endpoint(&mut s, 40.0, 100);
        assert!(!report(&mut s, "five_hour", 0.9, 99));
        // Also not a window the newer endpoint reading does not name.
        assert!(!report(&mut s, "seven_day", 0.9, 99));
        assert!(report(&mut s, "five_hour", 0.5, 120));
        assert!(!report(&mut s, "five_hour", 0.9, 110));
        assert_eq!(uses(&s), [u("five_hour", 0.5, 120)]);
    }

    #[test]
    fn a_newer_endpoint_reading_takes_over_and_an_older_one_does_not() {
        let mut s = State::default();
        report(&mut s, "five_hour", 0.9, 100);
        report(&mut s, "seven_day", 0.7, 100);
        // A request that started before the report.
        endpoint(&mut s, 40.0, 90);
        assert_eq!(
            uses(&s),
            [u("five_hour", 0.9, 100), u("seven_day", 0.7, 100)]
        );
        assert!(endpoint(&mut s, 41.0, 110));
        assert_eq!(uses(&s), [u("five_hour", 0.41, 110)]);
    }

    #[test]
    fn a_report_ends_the_error_of_the_last_request() {
        let mut s = State::default();
        s.apply(&claude("a"), Err("429".into()), Instant::now(), 10);
        assert!(report(&mut s, "five_hour", 0.5, 20));
        assert_eq!(s.snapshot().accounts[0].error, None);
    }
}
