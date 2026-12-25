//! The limits Codex CLI writes into its session file: after a response an `event_msg` line with
//! `payload.type` `token_count`, whose `payload.rate_limits` is the snapshot of the response
//! headers (`openai/codex` at `rust-v0.180.0`, `codex-rs/protocol/src/protocol.rs`). The text of
//! the end of a file is enough; no other file of Codex is read.

use jiff::Timestamp;
use poimen_protocol::ReportedWindow;
use serde_json::Value;

/// The main limit of an account; other `limit_id`s are other meters.
const MAIN_LIMIT: &str = "codex";

/// The newest limit snapshot of a session file.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// The 5-hour and 7-day windows that have a use; other lengths are left out.
    pub windows: Vec<ReportedWindow>,
    /// The time of the line, milliseconds since the epoch.
    pub read_at: u64,
}

/// The newest snapshot of the main limit in `text`, lines of a session file. A line that is cut or
/// has no time is passed over, and so is one without `rate_limits` (an API key).
pub fn newest(text: &str) -> Option<Snapshot> {
    text.lines().rev().find_map(snapshot_of)
}

fn snapshot_of(line: &str) -> Option<Snapshot> {
    // Most lines are no `token_count`; they are not parsed.
    if !line.contains("\"token_count\"") {
        return None;
    }
    let line: Value = serde_json::from_str(line).ok()?;
    let payload = line.get("payload")?;
    if line.get("type")?.as_str()? != "event_msg" || payload.get("type")?.as_str()? != "token_count"
    {
        return None;
    }
    let limits = payload.get("rate_limits")?.as_object()?;
    match limits.get("limit_id") {
        None | Some(Value::Null) => {}
        Some(id) if id.as_str() == Some(MAIN_LIMIT) => {}
        Some(_) => return None,
    }
    let time: Timestamp = line.get("timestamp")?.as_str()?.parse().ok()?;
    Some(Snapshot {
        windows: ["primary", "secondary"]
            .iter()
            .filter_map(|key| window(limits.get(*key)?))
            .collect(),
        read_at: u64::try_from(time.as_millisecond()).ok()?,
    })
}

/// Whether a window that resets at `resets_at` (RFC 3339) is still running at `now_ms`; one
/// without a reset time is.
pub fn running(resets_at: Option<&str>, now_ms: u64) -> bool {
    resets_at
        .and_then(|t| t.parse::<Timestamp>().ok())
        .is_none_or(|t| u64::try_from(t.as_millisecond()).is_ok_and(|t| t > now_ms))
}

fn window(value: &Value) -> Option<ReportedWindow> {
    let window = match value.get("window_minutes")?.as_u64()? {
        300 => "five_hour",
        10_080 => "seven_day",
        _ => return None,
    };
    let used = value.get("used_percent")?.as_f64().filter(|p| *p >= 0.0)?;
    let resets_at = value
        .get("resets_at")
        .and_then(Value::as_i64)
        .and_then(|secs| Timestamp::from_second(secs).ok())
        .map(|t| t.to_string());
    Some(ReportedWindow {
        window: window.to_owned(),
        utilization: used / 100.0,
        resets_at,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const FIXTURE: &str = include_str!("../../fixtures/codex-rollout.jsonl");

    fn reported(window: &str, utilization: f64, resets_at: Option<&str>) -> ReportedWindow {
        ReportedWindow {
            window: window.into(),
            utilization,
            resets_at: resets_at.map(str::to_owned),
        }
    }

    fn line(timestamp: &str, rate_limits: Value) -> String {
        json!({"timestamp": timestamp, "type": "event_msg",
               "payload": {"type": "token_count", "info": null, "rate_limits": rate_limits}})
        .to_string()
    }

    fn five_hours(limit_id: Value, percent: f64) -> Value {
        json!({"limit_id": limit_id,
               "primary": {"used_percent": percent, "window_minutes": 300, "resets_at": null}})
    }

    fn use_of(text: &str) -> Option<f64> {
        newest(text).map(|s| s.windows[0].utilization)
    }

    #[test]
    fn the_snapshot_of_the_fixture() {
        assert_eq!(
            newest(FIXTURE),
            Some(Snapshot {
                windows: vec![
                    reported("five_hour", 0.42, Some("2026-12-24T13:00:00Z")),
                    reported("seven_day", 0.175, Some("2026-12-31T08:00:00Z")),
                ],
                read_at: 1_798_100_113_150,
            })
        );
    }

    #[test]
    fn the_newest_line_of_the_main_limit_wins() {
        let at = "2026-12-24T08:00:00Z";
        let text = [
            line(at, five_hours(json!("codex"), 10.0)),
            line(at, five_hours(Value::Null, 120.0)),
            // Another meter, no limits, and a line that is still being written.
            line(at, five_hours(json!("codex_other"), 30.0)),
            line(at, Value::Null),
            line(at, five_hours(json!("codex"), 40.0))[..60].to_owned(),
        ]
        .join("\n");
        assert_eq!(use_of(&text), Some(1.2));
        let without_id = json!({"primary":
            {"used_percent": 50.0, "window_minutes": 300, "resets_at": null}});
        assert_eq!(use_of(&line(at, without_id)), Some(0.5));
    }

    #[test]
    fn a_window_of_another_length_or_without_a_use_is_left_out() {
        let limits = json!({"limit_id": "codex",
            "primary": {"used_percent": 1.0, "window_minutes": 60, "resets_at": 1},
            "secondary": {"used_percent": null, "window_minutes": 10080, "resets_at": 1}});
        let found = newest(&line("2026-12-24T08:00:00Z", limits)).unwrap();
        assert!(found.windows.is_empty());
        let limits = json!({"primary": null,
            "secondary": {"used_percent": 2.0, "window_minutes": 10080, "resets_at": null}});
        let found = newest(&line("2026-12-24T08:00:00Z", limits)).unwrap();
        assert_eq!(found.windows, [reported("seven_day", 0.02, None)]);
    }

    #[test]
    fn a_window_runs_until_its_reset_time() {
        let at = Some("2026-12-24T13:00:00Z");
        assert!(running(at, 1_798_117_199_999));
        assert!(!running(at, 1_798_117_200_000));
        assert!(running(None, u64::MAX));
    }

    #[test]
    fn a_file_without_limits_has_no_snapshot() {
        assert_eq!(newest(""), None);
        assert_eq!(newest(&line("2026-12-24T08:00:00Z", Value::Null)), None);
        assert_eq!(newest(&line("soon", five_hours(Value::Null, 1.0))), None);
    }
}
