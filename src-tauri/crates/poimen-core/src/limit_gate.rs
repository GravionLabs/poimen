//! The start gate of a Claude account (ADR 0033, #1510): at the threshold of a limit window no new
//! agent of the account starts. Pure; the callers bring the readings of `limits.get`.
//!
//! The gate fails open: without a valid reading the start is allowed.

use std::path::Path;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use poimen_protocol::{AccountLimits, LimitReading};
use serde_json::Value;

use crate::usage::window_label;

/// A reading older than this says nothing.
pub const MAX_AGE_MS: u64 = 30 * 60 * 1000;

/// `limits.startGate`: the used percentage from which no agent starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    pub five_hour: f64,
    /// Also for the 7-day windows per model.
    pub seven_day: f64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            five_hour: 80.0,
            seven_day: 85.0,
        }
    }
}

impl Thresholds {
    /// The threshold of a window key; `None` for a window that is not gated.
    fn of(&self, window: &str) -> Option<f64> {
        match window {
            "five_hour" => Some(self.five_hour),
            w if w.starts_with("seven_day") => Some(self.seven_day),
            _ => None,
        }
    }
}

/// `limits.startGate` of the user config `root`; an invalid value warns and is the default.
pub fn start_gate_thresholds(root: &Value, warnings: &mut Vec<String>) -> Thresholds {
    let mut out = Thresholds::default();
    let Some(limits) = root.get("limits") else {
        return out;
    };
    let Some(limits) = limits.as_object() else {
        warnings.push("limits must be an object".into());
        return out;
    };
    let Some(gate) = limits.get("startGate") else {
        return out;
    };
    let Some(gate) = gate.as_object() else {
        warnings.push("limits.startGate must be an object".into());
        return out;
    };
    for (key, field) in [
        ("fiveHour", &mut out.five_hour),
        ("sevenDay", &mut out.seven_day),
    ] {
        let Some(value) = gate.get(key) else {
            continue;
        };
        match value.as_f64().filter(|n| (1.0..=100.0).contains(n)) {
            Some(n) => *field = n,
            None => warnings.push(format!(
                "limits.startGate.{key} must be a number from 1 to 100; using {field}"
            )),
        }
    }
    out
}

/// [`start_gate_thresholds`] of the config file below `home`, read now; the defaults when there is
/// none or it cannot be read.
pub fn thresholds_in(home: Option<&Path>) -> Thresholds {
    let root = home
        .and_then(|h| std::fs::read_to_string(crate::settings::config_path(h)).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    start_gate_thresholds(&root, &mut Vec::new())
}

/// Whether `program` is the Claude CLI; another program has no account with readings.
pub fn is_claude(program: &str) -> bool {
    Path::new(program)
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("claude"))
}

/// What the gate says about a start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartGate {
    /// Below every threshold.
    Open,
    /// No valid reading, with why: the start is allowed and the caller logs it.
    Unknown(String),
    /// At a threshold, with the reason: "Claude 5h at 86 %, resets 09:50".
    Refused(String),
}

/// The gate for the readings of the account of a start, at `now_ms` (milliseconds since the
/// epoch). Reset times are written in `zone`.
pub fn start_gate(
    account: Option<&AccountLimits>,
    thresholds: &Thresholds,
    now_ms: u64,
    zone: &TimeZone,
) -> StartGate {
    let Some(account) = account else {
        return StartGate::Unknown("no limit reading".into());
    };
    if let Some(error) = &account.error {
        return StartGate::Unknown(format!("the last limit reading failed: {error}"));
    }
    let known: Vec<(&LimitReading, f64)> = account
        .readings
        .iter()
        .filter_map(|r| Some((r, percent(r.utilization?))))
        .collect();
    if known.is_empty() {
        return StartGate::Unknown("no limit reading".into());
    }
    let fresh = |r: &LimitReading| now_ms.saturating_sub(r.read_at) <= MAX_AGE_MS;
    if !known.iter().any(|(r, _)| fresh(r)) {
        return StartGate::Unknown("the limit reading is older than 30 minutes".into());
    }
    let now = i64::try_from(now_ms)
        .ok()
        .and_then(|ms| Timestamp::from_millisecond(ms).ok())
        .unwrap_or(Timestamp::MAX);
    let reached: Vec<String> = known
        .into_iter()
        .filter(|(r, used)| fresh(r) && thresholds.of(&r.window).is_some_and(|t| *used >= t))
        .filter_map(|(r, used)| {
            let resets = r
                .resets_at
                .as_deref()
                .and_then(|t| t.parse::<Timestamp>().ok());
            if resets.is_some_and(|t| t <= now) {
                return None;
            }
            let resets = resets.map_or_else(
                || "reset time unknown".to_owned(),
                |t| format!("resets {}", clock_time(t, now, zone)),
            );
            let label = window_label(&r.window);
            Some(format!("Claude {label} at {used:.0} %, {resets}"))
        })
        .collect();
    if reached.is_empty() {
        StartGate::Open
    } else {
        StartGate::Refused(reached.join("; "))
    }
}

/// [`start_gate`] at the current time, in the time zone of this machine.
pub fn start_gate_now(account: Option<&AccountLimits>, thresholds: &Thresholds) -> StartGate {
    let now = Timestamp::now().as_millisecond().unsigned_abs();
    start_gate(account, thresholds, now, &TimeZone::system())
}

/// A share 0 to 1 in percent, without the noise of the division it came from (0.58 is 58).
fn percent(share: f64) -> f64 {
    (share * 1e8).round() / 1e6
}

/// `09:50` for a time of today, with the date for another day.
fn clock_time(at: Timestamp, now: Timestamp, zone: &TimeZone) -> String {
    let at = zone.to_datetime(at);
    let format = if at.date() == zone.to_datetime(now).date() {
        "%H:%M"
    } else {
        "%Y-%m-%d %H:%M"
    };
    at.strftime(format).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 2026-12-06T08:00:00Z.
    const NOW: u64 = 1_796_544_000_000;
    const MINUTE: u64 = 60_000;

    fn reading(window: &str, share: f64) -> LimitReading {
        LimitReading {
            account: "default".into(),
            window: window.into(),
            utilization: Some(share),
            resets_at: Some("2026-12-06T09:50:00+00:00".into()),
            read_at: NOW,
        }
    }

    fn account(readings: Vec<LimitReading>) -> AccountLimits {
        AccountLimits {
            account: "default".into(),
            readings,
            error: None,
        }
    }

    fn gate_at(a: &AccountLimits, now_ms: u64) -> StartGate {
        start_gate(Some(a), &Thresholds::default(), now_ms, &TimeZone::UTC)
    }

    fn gate(readings: Vec<LimitReading>) -> StartGate {
        gate_at(&account(readings), NOW)
    }

    fn refused(reason: &str) -> StartGate {
        StartGate::Refused(reason.into())
    }

    #[test]
    fn the_five_hour_window_refuses_from_its_threshold_on() {
        assert_eq!(gate(vec![reading("five_hour", 0.799)]), StartGate::Open);
        assert_eq!(
            gate(vec![reading("five_hour", 0.80)]),
            refused("Claude 5h at 80 %, resets 09:50")
        );
        assert_eq!(
            gate(vec![reading("five_hour", 0.86)]),
            refused("Claude 5h at 86 %, resets 09:50")
        );
    }

    #[test]
    fn the_seven_day_value_holds_for_the_windows_per_model_too() {
        for (window, label) in [
            ("seven_day", "7d"),
            ("seven_day_opus", "7d Opus"),
            ("seven_day_sonnet", "7d Sonnet"),
        ] {
            assert_eq!(gate(vec![reading(window, 0.849)]), StartGate::Open);
            assert_eq!(
                gate(vec![reading("five_hour", 0.1), reading(window, 0.85)]),
                refused(&format!("Claude {label} at 85 %, resets 09:50"))
            );
        }
    }

    #[test]
    fn a_share_that_does_not_divide_exactly_reaches_its_threshold() {
        let thresholds = Thresholds {
            five_hour: 58.0,
            seven_day: 85.0,
        };
        let a = account(vec![reading("five_hour", 0.58)]);
        assert_eq!(
            start_gate(Some(&a), &thresholds, NOW, &TimeZone::UTC),
            refused("Claude 5h at 58 %, resets 09:50")
        );
    }

    #[test]
    fn every_window_at_its_threshold_is_named_and_another_day_has_its_date() {
        let week = LimitReading {
            resets_at: Some("2026-12-09T07:00:00Z".into()),
            ..reading("seven_day", 0.9)
        };
        let open_end = LimitReading {
            resets_at: None,
            ..reading("seven_day_opus", 1.0)
        };
        assert_eq!(
            gate(vec![reading("five_hour", 0.9), week, open_end]),
            refused(
                "Claude 5h at 90 %, resets 09:50; Claude 7d at 90 %, resets 2026-12-09 07:00; \
                 Claude 7d Opus at 100 %, reset time unknown"
            )
        );
    }

    #[test]
    fn the_reset_time_is_in_the_zone_of_the_reader() {
        let a = account(vec![reading("five_hour", 0.9)]);
        let zone = TimeZone::fixed(jiff::tz::offset(2));
        assert_eq!(
            start_gate(Some(&a), &Thresholds::default(), NOW, &zone),
            refused("Claude 5h at 90 %, resets 11:50")
        );
    }

    #[test]
    fn no_reading_or_one_with_an_error_is_unknown() {
        let none = start_gate(None, &Thresholds::default(), NOW, &TimeZone::UTC);
        assert_eq!(none, StartGate::Unknown("no limit reading".into()));
        assert_eq!(gate(vec![]), none);
        let silent = LimitReading {
            utilization: None,
            ..reading("five_hour", 0.0)
        };
        assert_eq!(gate(vec![silent]), none);
        let failed = AccountLimits {
            error: Some("429".into()),
            ..account(vec![reading("five_hour", 0.99)])
        };
        assert_eq!(
            gate_at(&failed, NOW),
            StartGate::Unknown("the last limit reading failed: 429".into())
        );
    }

    #[test]
    fn a_reading_counts_for_thirty_minutes() {
        let a = account(vec![reading("five_hour", 0.9)]);
        assert!(matches!(
            gate_at(&a, NOW + 30 * MINUTE),
            StartGate::Refused(_)
        ));
        assert_eq!(
            gate_at(&a, NOW + 30 * MINUTE + 1),
            StartGate::Unknown("the limit reading is older than 30 minutes".into())
        );
    }

    #[test]
    fn a_window_past_its_reset_is_open_and_another_one_still_refuses() {
        let past = LimitReading {
            resets_at: Some("2026-12-06T08:00:00Z".into()),
            ..reading("five_hour", 0.99)
        };
        assert_eq!(gate(vec![past.clone()]), StartGate::Open);
        assert_eq!(
            gate_at(&account(vec![past.clone()]), NOW - 1),
            refused("Claude 5h at 99 %, resets 08:00")
        );
        assert_eq!(
            gate(vec![past, reading("seven_day", 0.9)]),
            refused("Claude 7d at 90 %, resets 09:50")
        );
    }

    #[test]
    fn the_thresholds_are_settings_and_an_invalid_one_warns_and_is_the_default() {
        let parse = |root: Value| {
            let mut warnings = Vec::new();
            let t = start_gate_thresholds(&root, &mut warnings);
            ((t.five_hour, t.seven_day), warnings)
        };
        assert_eq!(parse(Value::Null), ((80.0, 85.0), vec![]));
        assert_eq!(
            parse(json!({"limits": {"startGate": {"fiveHour": 1, "sevenDay": 100}}})),
            ((1.0, 100.0), vec![])
        );
        for bad in [json!(0), json!(101), json!("90"), json!(null)] {
            assert_eq!(
                parse(json!({"limits": {"startGate": {"fiveHour": bad, "sevenDay": bad}}})),
                (
                    (80.0, 85.0),
                    vec![
                        "limits.startGate.fiveHour must be a number from 1 to 100; using 80"
                            .to_owned(),
                        "limits.startGate.sevenDay must be a number from 1 to 100; using 85"
                            .to_owned()
                    ]
                )
            );
        }
        assert_eq!(parse(json!({"limits": 5})).1, ["limits must be an object"]);
        assert_eq!(
            parse(json!({"limits": {"startGate": []}})).1,
            ["limits.startGate must be an object"]
        );
    }

    #[test]
    fn only_the_claude_cli_is_claude() {
        assert!(is_claude("claude"));
        assert!(is_claude("/opt/bin/claude"));
        assert!(is_claude("claude.cmd"));
        assert!(!is_claude("copilot"));
        assert!(!is_claude("claude-wrapper"));
        assert!(!is_claude(""));
    }
}
