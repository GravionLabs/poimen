//! Wire types of the limit readings (ADR 0033, #1509): the server reads the usage endpoint per
//! account and keeps the newest reading in memory. `limits.get` answers them, `limits.changed`
//! tells a client to ask again. Additive: an older server answers `unknown_method`.

use serde::{Deserialize, Serialize};

/// The account the default login of a harness goes by (no `CLAUDE_CONFIG_DIR`, `~/.claude`).
pub const DEFAULT_ACCOUNT: &str = "default";

/// The use of one limit window of an account, as last read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitReading {
    pub account: String,
    /// `five_hour`, `seven_day`, `seven_day_opus` or `seven_day_sonnet`.
    pub window: String,
    /// Used share 0 to 100; absent when the provider did not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utilization: Option<f64>,
    /// When the window resets (RFC 3339); absent when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<String>,
    /// When the server read it, milliseconds since the epoch.
    pub read_at: u64,
}

/// The newest readings of one account and the error of its last request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountLimits {
    pub account: String,
    /// The windows of the last success; kept when a later request fails. Empty before one.
    #[serde(default)]
    pub readings: Vec<LimitReading>,
    /// Why the last request failed (never the token); absent after a success.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Result of `limits.get`: the accounts read so far, by name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LimitsSnapshot {
    #[serde(default)]
    pub accounts: Vec<AccountLimits>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Event;

    #[test]
    fn a_snapshot_parses_with_and_without_optional_fields() {
        let s: LimitsSnapshot = serde_json::from_str(
            r#"{"accounts":[{"account":"default","readings":[{"account":"default","window":"five_hour","utilization":62.5,"resetsAt":"2026-12-06T20:00:00Z","readAt":5},{"account":"default","window":"seven_day","readAt":6}],"error":"x"},{"account":"work"}]}"#,
        )
        .unwrap();
        assert_eq!(s.accounts.len(), 2);
        assert_eq!(s.accounts[0].readings[0].utilization, Some(62.5));
        assert_eq!(s.accounts[0].readings[1].resets_at, None);
        assert_eq!(s.accounts[0].error.as_deref(), Some("x"));
        assert!(s.accounts[1].readings.is_empty());
        let again = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<LimitsSnapshot>(&again).unwrap(), s);
        assert_eq!(
            serde_json::from_str::<LimitsSnapshot>("{}").unwrap(),
            LimitsSnapshot::default()
        );
    }

    #[test]
    fn the_changed_event_parses() {
        let e: Event = serde_json::from_str(r#"{"event":"limits.changed","data":{}}"#).unwrap();
        assert_eq!(e, Event::LimitsChanged {});
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"event":"limits.changed","data":{}}"#
        );
    }
}
