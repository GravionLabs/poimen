//! The `rate_limit_event` a `claude -p --output-format stream-json` run writes (#1798): its
//! `rate_limit_info.unifiedWindows` as the windows of `limits.report`.

use jiff::Timestamp;
use poimen_protocol::ReportedWindow;
use serde_json::Value;

use crate::usage::is_claude_window;

/// What one event says.
#[derive(Debug, Clone, PartialEq)]
pub struct RateLimitEvent {
    /// The windows with a use; empty when the event names none.
    pub windows: Vec<ReportedWindow>,
    /// `written_at` of the event, milliseconds since the epoch.
    pub written_at: Option<u64>,
}

/// Parses one event, or its `unifiedWindows` object alone. A window poimen does not know or one
/// without a use is left out. Anything else is an error.
pub fn parse(text: &str) -> Result<RateLimitEvent, String> {
    let value: Value = serde_json::from_str(text.trim())
        .map_err(|_| "the input is not one JSON value".to_owned())?;
    let root = value.as_object().ok_or("the input is not a JSON object")?;
    let unified = if root.get("type").and_then(Value::as_str) == Some("rate_limit_event") {
        // An event without windows (a status only) is not an error.
        value
            .pointer("/rate_limit_info/unifiedWindows")
            .and_then(Value::as_object)
    } else if root.keys().any(|k| is_claude_window(k)) {
        Some(root)
    } else {
        return Err("the input is no rate_limit_event and no unifiedWindows object".into());
    };
    let windows = unified
        .into_iter()
        .flatten()
        .filter(|(key, _)| is_claude_window(key))
        .filter_map(|(key, w)| {
            Some(ReportedWindow {
                window: key.clone(),
                utilization: w.get("utilization")?.as_f64().filter(|u| *u >= 0.0)?,
                resets_at: w
                    .get("resetsAt")
                    .and_then(Value::as_i64)
                    .and_then(|s| Timestamp::from_second(s).ok())
                    .map(|t| t.to_string()),
            })
        })
        .collect();
    let written_at = root
        .get("written_at")
        .and_then(Value::as_str)
        .and_then(|t| t.parse::<Timestamp>().ok())
        .and_then(|t| u64::try_from(t.as_millisecond()).ok());
    Ok(RateLimitEvent {
        windows,
        written_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Claude Code wrote it (ids replaced).
    const EVENT: &str = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1796677200,"rateLimitType":"seven_day","overageStatus":"allowed","overageResetsAt":1798761600,"isUsingOverage":false,"unifiedWindows":{"seven_day":{"utilization":0.67,"resetsAt":1796677200,"status":"allowed"}}},"uuid":"00000000-0000-0000-0000-000000000001","session_id":"00000000-0000-0000-0000-000000000002","written_at":"2026-12-07T03:31:26.955Z"}"#;

    fn window(key: &str, utilization: f64, resets_at: Option<&str>) -> ReportedWindow {
        ReportedWindow {
            window: key.into(),
            utilization,
            resets_at: resets_at.map(str::to_owned),
        }
    }

    #[test]
    fn a_real_event_gives_its_windows_and_its_time() {
        let event = parse(EVENT).unwrap();
        assert_eq!(
            event.windows,
            [window("seven_day", 0.67, Some("2026-12-07T21:00:00Z"))]
        );
        assert_eq!(event.written_at, Some(1_796_614_286_955));
    }

    #[test]
    fn the_unified_windows_object_alone_is_read_too() {
        let event = parse(
            r#"{"five_hour":{"utilization":1.0},"seven_day":{"status":"allowed"},"other":{"utilization":0.5}}"#,
        )
        .unwrap();
        assert_eq!(event.windows, [window("five_hour", 1.0, None)]);
        assert_eq!(event.written_at, None);
    }

    #[test]
    fn an_event_without_windows_is_empty_and_other_input_is_an_error() {
        let status = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed"}}"#;
        assert!(parse(status).unwrap().windows.is_empty());
        for bad in ["", "x", "[]", "{}", r#"{"type":"assistant"}"#] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }
}
