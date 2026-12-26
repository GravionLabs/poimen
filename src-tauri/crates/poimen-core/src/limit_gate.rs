//! The limit gates of a harness account (ADR 0033). The start gate (#1510): at the threshold of a
//! limit window no new agent of the account starts. The pause (#1511): at a higher one, running
//! agents are held. Pure; the callers bring the readings of `limits.get`.
//!
//! The gates fail open: without a valid reading the start is allowed and no agent is held or
//! interrupted.

use std::path::Path;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use poimen_protocol::{
    AccountLimits, CLAUDE_AGENT, CODEX_AGENT, COPILOT_AGENT, LimitReading, OPENCODE_AGENT, Paused,
};
use serde_json::{Map, Value};

use crate::usage::window_label;

mod start;
pub use start::{command_words, start_account};

/// A reading older than this says nothing.
pub const MAX_AGE_MS: u64 = 30 * 60 * 1000;

/// The used percentage from which a gate acts; the default is the one of `limits.startGate`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    pub five_hour: f64,
    /// Also for the 7-day windows per model, the monthly one of Copilot and the budgets.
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
            "premium_monthly" | "budget_day" | "budget_month" => Some(self.seven_day),
            _ => None,
        }
    }
}

/// `limits.startGate` of the user config `root`; an invalid value warns and is the default.
pub fn start_gate_thresholds(root: &Value, warnings: &mut Vec<String>) -> Thresholds {
    let out = Thresholds::default();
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
    thresholds("startGate", gate, out, warnings)
}

/// `fiveHour` and `sevenDay` of the object `gate` (`limits.<name>`) over `out`.
fn thresholds(
    name: &str,
    gate: &Map<String, Value>,
    mut out: Thresholds,
    warnings: &mut Vec<String>,
) -> Thresholds {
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
                "limits.{name}.{key} must be a number from 1 to 100; using {field}"
            )),
        }
    }
    out
}

/// A stage that is off by default: `limits.pause` (#1511) or `limits.signal` (#1628).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stage {
    pub enabled: bool,
    pub thresholds: Thresholds,
}

/// `limits.pause` of the user config `root`; an invalid value warns and is the default (off, 90
/// and 95). A `limits` that is no object is the warning of [`start_gate_thresholds`].
pub fn pause(root: &Value, warnings: &mut Vec<String>) -> Stage {
    stage("pause", (90.0, 95.0), root, warnings)
}

/// `limits.signal` of the user config `root`: the hard thresholds (off, 98 and 99), as [`pause`].
pub fn signal(root: &Value, warnings: &mut Vec<String>) -> Stage {
    stage("signal", (98.0, 99.0), root, warnings)
}

fn stage(
    name: &str,
    (five_hour, seven_day): (f64, f64),
    root: &Value,
    warnings: &mut Vec<String>,
) -> Stage {
    let mut out = Stage {
        enabled: false,
        thresholds: Thresholds {
            five_hour,
            seven_day,
        },
    };
    let Some(value) = root.get("limits").and_then(|l| l.get(name)) else {
        return out;
    };
    let Some(object) = value.as_object() else {
        warnings.push(format!("limits.{name} must be an object"));
        return out;
    };
    match object.get("enabled") {
        None => {}
        Some(Value::Bool(on)) => out.enabled = *on,
        Some(_) => warnings.push(format!(
            "limits.{name}.enabled must be true or false; using false"
        )),
    }
    out.thresholds = thresholds(name, object, out.thresholds, warnings);
    out
}

/// The warnings of the `limits` settings of the user config `root`.
pub fn check_settings(root: &Value, warnings: &mut Vec<String>) {
    start_gate_thresholds(root, warnings);
    pause(root, warnings);
    signal(root, warnings);
    crate::budgets::from_root(root, warnings);
}

/// The user config below `home`, read now; `null` when there is none or it cannot be read.
pub(crate) fn config_in(home: Option<&Path>) -> Value {
    home.and_then(|h| std::fs::read_to_string(crate::settings::config_path(h)).ok())
        .and_then(|text| crate::jsonc::from_str(&text).ok())
        .unwrap_or(Value::Null)
}

/// [`pause`] of the config file below `home`, read now.
pub fn pause_in(home: Option<&Path>) -> Stage {
    pause(&config_in(home), &mut Vec::new())
}

/// [`signal`] of the config file below `home`, read now.
pub fn signal_in(home: Option<&Path>) -> Stage {
    signal(&config_in(home), &mut Vec::new())
}

/// [`start_gate_thresholds`] of the config file below `home`, read now; the defaults when there is
/// none or it cannot be read.
pub fn thresholds_in(home: Option<&Path>) -> Thresholds {
    start_gate_thresholds(&config_in(home), &mut Vec::new())
}

/// The harness of `program` when its account is the one of the start: the Claude, the Copilot or
/// the Codex CLI. What a start is gated on, opencode included, is [`start_account`].
pub fn gated_agent(program: &str) -> Option<&'static str> {
    let stem = Path::new(program).file_stem()?.to_str()?;
    [CLAUDE_AGENT, COPILOT_AGENT, CODEX_AGENT]
        .into_iter()
        .find(|agent| stem.eq_ignore_ascii_case(agent))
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

/// A window at its threshold that has not reset.
struct Reached<'a> {
    reading: &'a LimitReading,
    /// Percent.
    used: f64,
    /// `None` when unknown.
    resets: Option<Timestamp>,
}

impl Reached<'_> {
    fn window(&self) -> Paused {
        Paused {
            window: self.reading.window.clone(),
            resets_at: self.resets.and(self.reading.resets_at.clone()),
        }
    }
}

/// The windows of `account` at their threshold at `now`; `Err` says why there is no valid reading.
fn reached<'a>(
    account: Option<&'a AccountLimits>,
    thresholds: &Thresholds,
    now_ms: u64,
) -> Result<Vec<Reached<'a>>, String> {
    let Some(account) = account else {
        return Err("no limit reading".into());
    };
    if let Some(error) = &account.error {
        return Err(format!("the last limit reading failed: {error}"));
    }
    let known: Vec<(&LimitReading, f64)> = account
        .readings
        .iter()
        .filter_map(|r| Some((r, percent(r.utilization?))))
        .collect();
    if known.is_empty() {
        return Err("no limit reading".into());
    }
    let fresh = |r: &LimitReading| now_ms.saturating_sub(r.read_at) <= MAX_AGE_MS;
    if !known.iter().any(|(r, _)| fresh(r)) {
        return Err("the limit reading is older than 30 minutes".into());
    }
    let now = timestamp(now_ms);
    Ok(known
        .into_iter()
        .filter(|(r, used)| fresh(r) && thresholds.of(&r.window).is_some_and(|t| *used >= t))
        .map(|(reading, used)| Reached {
            reading,
            used,
            resets: reading
                .resets_at
                .as_deref()
                .and_then(|t| t.parse::<Timestamp>().ok()),
        })
        .filter(|r| r.resets.is_none_or(|t| t > now))
        .collect())
}

fn timestamp(ms: u64) -> Timestamp {
    i64::try_from(ms)
        .ok()
        .and_then(|ms| Timestamp::from_millisecond(ms).ok())
        .unwrap_or(Timestamp::MAX)
}

/// The gate for the readings of the account of a start, at `now_ms` (milliseconds since the
/// epoch). Reset times are written in `zone`.
pub fn start_gate(
    account: Option<&AccountLimits>,
    thresholds: &Thresholds,
    now_ms: u64,
    zone: &TimeZone,
) -> StartGate {
    let reached = match reached(account, thresholds, now_ms) {
        Ok(reached) => reached,
        Err(why) => return StartGate::Unknown(why),
    };
    if reached.is_empty() {
        return StartGate::Open;
    }
    let now = timestamp(now_ms);
    let reasons: Vec<String> = reached
        .iter()
        .map(|r| {
            let resets = r.resets.map_or_else(
                || "reset time unknown".to_owned(),
                |t| format!("resets {}", clock_time(t, now, zone)),
            );
            let label = window_label(&r.reading.window);
            let agent = match r.reading.agent.as_str() {
                COPILOT_AGENT => "Copilot".to_owned(),
                CODEX_AGENT => "Codex".to_owned(),
                // Its accounts are the providers.
                OPENCODE_AGENT => format!("opencode {}", r.reading.account),
                _ => "Claude".to_owned(),
            };
            format!("{agent} {label} at {:.0} %, {resets}", r.used)
        })
        .collect();
    StartGate::Refused(reasons.join("; "))
}

/// Whether an agent of the account is held at `now_ms`: the window at its threshold, of several
/// the one that resets last. `Err` says why there is no valid reading; the agent proceeds then.
pub fn hold(
    account: Option<&AccountLimits>,
    thresholds: &Thresholds,
    now_ms: u64,
) -> Result<Option<Paused>, String> {
    Ok(reached(account, thresholds, now_ms)?
        .into_iter()
        .max_by_key(|r| r.resets.unwrap_or(Timestamp::MAX))
        .map(|r| r.window()))
}

/// Every window of the account at its threshold at `now_ms`; none without a valid reading.
pub fn windows_at(
    account: Option<&AccountLimits>,
    thresholds: &Thresholds,
    now_ms: u64,
) -> Vec<Paused> {
    let reached = reached(account, thresholds, now_ms).unwrap_or_default();
    reached.iter().map(Reached::window).collect()
}

/// Whether a release of the pause `released` (#1512), or an interrupt for that window (#1628),
/// still counts at `now_ms`: until its window resets. Without a reset time it counts until a valid reading no longer has the window at its
/// threshold.
pub fn release_lasts(
    released: &Paused,
    account: Option<&AccountLimits>,
    thresholds: &Thresholds,
    now_ms: u64,
) -> bool {
    let resets = released.resets_at.as_deref();
    match resets.and_then(|t| t.parse::<Timestamp>().ok()) {
        Some(resets) => resets > timestamp(now_ms),
        None => reached(account, thresholds, now_ms).map_or(true, |r| {
            r.iter().any(|r| r.reading.window == released.window)
        }),
    }
}

/// [`start_gate`] at the current time, in the time zone of this machine.
pub fn start_gate_now(account: Option<&AccountLimits>, thresholds: &Thresholds) -> StartGate {
    let now = Timestamp::now().as_millisecond().unsigned_abs();
    start_gate_at(account, thresholds, now)
}

/// [`start_gate`] at `now_ms`, in the time zone of this machine.
pub fn start_gate_at(
    account: Option<&AccountLimits>,
    thresholds: &Thresholds,
    now_ms: u64,
) -> StartGate {
    start_gate(account, thresholds, now_ms, &TimeZone::system())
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
            agent: "claude".into(),
            account: "default".into(),
            window: window.into(),
            utilization: Some(share),
            resets_at: Some("2026-12-06T09:50:00+00:00".into()),
            read_at: NOW,
        }
    }

    fn account(readings: Vec<LimitReading>) -> AccountLimits {
        AccountLimits {
            agent: "claude".into(),
            account: "default".into(),
            readings,
            error: None,
        }
    }

    #[test]
    fn a_release_lasts_until_the_reset_of_its_window() {
        let t = Thresholds::default();
        let released = Paused {
            window: "five_hour".into(),
            resets_at: Some("2026-12-06T09:50:00+00:00".into()),
        };
        let reset = NOW + 110 * MINUTE;
        assert!(release_lasts(&released, None, &t, reset - 1));
        assert!(!release_lasts(&released, None, &t, reset));
    }

    #[test]
    fn a_release_without_a_reset_time_lasts_while_the_window_is_at_its_threshold() {
        let t = Thresholds::default();
        let released = Paused {
            window: "five_hour".into(),
            resets_at: None,
        };
        let lasts = |a: &AccountLimits| release_lasts(&released, Some(a), &t, NOW);
        assert!(lasts(&account(vec![reading("five_hour", 0.95)])));
        assert!(!lasts(&account(vec![reading("five_hour", 0.1)])));
        // No valid reading says nothing about a reset.
        assert!(release_lasts(&released, None, &t, NOW));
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

    fn hold_at(a: &AccountLimits, now_ms: u64) -> Result<Option<Paused>, String> {
        hold(
            Some(a),
            &pause(&Value::Null, &mut Vec::new()).thresholds,
            now_ms,
        )
    }

    fn held_window(readings: Vec<LimitReading>) -> Option<String> {
        hold_at(&account(readings), NOW).unwrap().map(|p| p.window)
    }

    #[test]
    fn an_agent_is_held_from_the_pause_threshold_of_a_window_on() {
        for (window, below, at, above) in [
            ("five_hour", 0.899, 0.90, 0.97),
            ("seven_day", 0.949, 0.95, 1.0),
            ("seven_day_opus", 0.949, 0.95, 1.0),
            ("seven_day_sonnet", 0.949, 0.95, 1.0),
        ] {
            assert_eq!(held_window(vec![reading(window, below)]), None);
            for used in [at, above] {
                assert_eq!(
                    hold_at(&account(vec![reading(window, used)]), NOW),
                    Ok(Some(Paused {
                        window: window.into(),
                        resets_at: Some("2026-12-06T09:50:00+00:00".into()),
                    }))
                );
            }
        }
    }

    #[test]
    fn of_several_windows_the_one_that_resets_last_is_named() {
        let week = LimitReading {
            resets_at: Some("2026-12-09T07:00:00Z".into()),
            ..reading("seven_day", 0.96)
        };
        let readings = || vec![week.clone(), reading("five_hour", 0.99)];
        assert_eq!(held_window(readings()).as_deref(), Some("seven_day"));
        let open_end = LimitReading {
            resets_at: None,
            ..reading("seven_day_opus", 1.0)
        };
        let mut all = readings();
        all.insert(0, open_end);
        assert_eq!(held_window(all).as_deref(), Some("seven_day_opus"));
    }

    #[test]
    fn a_held_agent_is_released_at_the_reset_of_its_window() {
        // 09:50:00Z, the reset time of `reading`; the reading itself is 5 minutes old then.
        let reset = NOW + 110 * MINUTE;
        let a = account(vec![LimitReading {
            read_at: reset - 5 * MINUTE,
            ..reading("five_hour", 0.99)
        }]);
        assert!(hold_at(&a, reset - 1).unwrap().is_some());
        assert_eq!(hold_at(&a, reset), Ok(None));
    }

    #[test]
    fn without_a_valid_reading_no_agent_is_held() {
        let t = pause(&Value::Null, &mut Vec::new()).thresholds;
        assert_eq!(hold(None, &t, NOW), Err("no limit reading".into()));
        let full = account(vec![reading("five_hour", 1.0)]);
        assert!(hold_at(&full, NOW + 30 * MINUTE).unwrap().is_some());
        assert_eq!(
            hold_at(&full, NOW + 30 * MINUTE + 1),
            Err("the limit reading is older than 30 minutes".into())
        );
        let failed = AccountLimits {
            error: Some("429".into()),
            ..full
        };
        assert_eq!(
            hold_at(&failed, NOW),
            Err("the last limit reading failed: 429".into())
        );
    }

    #[test]
    fn the_pause_is_off_by_default_and_an_invalid_value_warns() {
        let parse = |value: Value| {
            let mut warnings = Vec::new();
            let p = pause(&json!({"limits": {"pause": value}}), &mut warnings);
            let t = p.thresholds;
            ((p.enabled, t.five_hour, t.seven_day), warnings)
        };
        assert_eq!(parse(json!({})), ((false, 90.0, 95.0), vec![]));
        assert_eq!(
            parse(json!({"enabled": true, "fiveHour": 70, "sevenDay": 99.5})),
            ((true, 70.0, 99.5), vec![])
        );
        let (value, warnings) = parse(json!({"enabled": "yes", "fiveHour": 0}));
        assert_eq!(value, (false, 90.0, 95.0));
        assert_eq!(
            warnings,
            [
                "limits.pause.enabled must be true or false; using false",
                "limits.pause.fiveHour must be a number from 1 to 100; using 90"
            ]
        );
        assert_eq!(parse(json!(true)).1, ["limits.pause must be an object"]);
    }

    #[test]
    fn a_window_is_at_the_hard_threshold_from_98_or_99_percent_on() {
        let t = signal(&Value::Null, &mut Vec::new()).thresholds;
        let at = |window: &str, used, now| {
            windows_at(Some(&account(vec![reading(window, used)])), &t, now)
        };
        for (window, below, hard) in [
            ("five_hour", 0.979, 0.98),
            ("seven_day", 0.989, 0.99),
            ("seven_day_opus", 0.989, 0.99),
        ] {
            assert_eq!(at(window, below, NOW), []);
            let reached = Paused {
                window: window.into(),
                resets_at: Some("2026-12-06T09:50:00+00:00".into()),
            };
            assert_eq!(at(window, hard, NOW + 30 * MINUTE), [reached]);
            assert_eq!(at(window, hard, NOW + 30 * MINUTE + 1), [], "too old");
        }
        assert_eq!(windows_at(None, &t, NOW), []);
        let failed = AccountLimits {
            error: Some("429".into()),
            ..account(vec![reading("five_hour", 1.0)])
        };
        assert_eq!(windows_at(Some(&failed), &t, NOW), []);
    }

    #[test]
    fn the_signal_is_off_by_default_and_has_thresholds_of_its_own() {
        let parse = |value: Value| {
            let s = signal(&json!({"limits": {"signal": value}}), &mut Vec::new());
            (s.enabled, s.thresholds.five_hour, s.thresholds.seven_day)
        };
        assert_eq!(parse(json!({})), (false, 98.0, 99.0));
        assert_eq!(
            parse(json!({"enabled": true, "fiveHour": 96, "sevenDay": 97})),
            (true, 96.0, 97.0)
        );
    }

    #[test]
    fn the_settings_check_names_every_gate_once() {
        let check = |root: Value| {
            let mut warnings = Vec::new();
            check_settings(&root, &mut warnings);
            warnings
        };
        assert_eq!(check(json!({"limits": 5})), ["limits must be an object"]);
        let all = json!({"limits": {"startGate": 1, "pause": 1, "signal": 1}});
        assert_eq!(
            check(all),
            [
                "limits.startGate must be an object",
                "limits.pause must be an object",
                "limits.signal must be an object"
            ]
        );
    }

    #[test]
    fn the_monthly_window_of_copilot_gates_from_the_seven_day_threshold_on() {
        let monthly = |share| LimitReading {
            agent: "copilot".into(),
            resets_at: Some("2027-01-01T00:00:00Z".into()),
            ..reading("premium_monthly", share)
        };
        assert_eq!(gate(vec![monthly(0.849)]), StartGate::Open);
        assert_eq!(
            gate(vec![monthly(0.85)]),
            refused("Copilot premium at 85 %, resets 2027-01-01 00:00")
        );
        assert_eq!(held_window(vec![monthly(0.949)]), None);
        assert_eq!(
            held_window(vec![monthly(0.95)]).as_deref(),
            Some("premium_monthly")
        );
    }

    #[test]
    fn only_the_claude_copilot_and_codex_clis_are_gated() {
        for program in ["claude", "/opt/bin/claude", "claude.cmd"] {
            assert_eq!(gated_agent(program), Some("claude"));
        }
        assert_eq!(gated_agent("/usr/bin/copilot"), Some("copilot"));
        assert_eq!(gated_agent("/usr/bin/codex"), Some("codex"));
        for program in ["gemini", "claude-wrapper", ""] {
            assert_eq!(gated_agent(program), None);
        }
    }
}
