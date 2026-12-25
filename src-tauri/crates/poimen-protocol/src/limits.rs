//! Wire types of the limit readings (ADR 0033, #1509): the server reads the usage endpoint per
//! account and keeps the newest reading in memory. `limits.get` answers them, `limits.changed`
//! tells a client to ask again. Additive: an older server answers `unknown_method`.

use serde::{Deserialize, Serialize};

/// The account the default login of a harness goes by (no `CLAUDE_CONFIG_DIR`, `~/.claude`).
pub const DEFAULT_ACCOUNT: &str = "default";

/// The harnesses with a limit source (#1514). Their accounts are apart: both have a `default`.
pub const CLAUDE_AGENT: &str = "claude";
pub const COPILOT_AGENT: &str = "copilot";
/// Its accounts are the providers with a budget (#1809).
pub const OPENCODE_AGENT: &str = "opencode";
/// Read from its session files, for its default login.
pub const CODEX_AGENT: &str = "codex";

/// The harness of a reading of an older server, which read Claude only.
fn claude_agent() -> String {
    CLAUDE_AGENT.to_owned()
}

/// The use of one limit window of an account, as last read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitReading {
    /// The harness of the account: `claude` (also when absent), `copilot`, `opencode` or `codex`.
    #[serde(default = "claude_agent")]
    pub agent: String,
    pub account: String,
    /// `five_hour`, `seven_day`, `seven_day_opus` or `seven_day_sonnet` of Claude,
    /// `premium_monthly` of Copilot, `budget_day` or `budget_month` of opencode, `five_hour` or
    /// `seven_day` of Codex.
    pub window: String,
    /// Used share 0 to 1, above 1 for an exceeded budget; absent when the provider did not say.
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
    /// As [`LimitReading::agent`].
    #[serde(default = "claude_agent")]
    pub agent: String,
    pub account: String,
    /// The windows of the last success; kept when a later request fails. Empty before one.
    #[serde(default)]
    pub readings: Vec<LimitReading>,
    /// Why the last request failed (never the token); absent after a success.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Result of `limits.get`: the accounts read so far, by harness and name. Claude's come first, so
/// an older client that looks an account up by name alone finds Claude's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LimitsSnapshot {
    #[serde(default)]
    pub accounts: Vec<AccountLimits>,
}

impl LimitsSnapshot {
    /// The account `account` of the harness `agent`.
    pub fn find(&self, agent: &str, account: &str) -> Option<&AccountLimits> {
        self.accounts
            .iter()
            .find(|a| a.agent == agent && a.account == account)
    }
}

/// Params of `limits.hold` (#1511): the pause hook of the Claude agent in `terminal_id` asks whether
/// to hold it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitsHold {
    pub terminal_id: String,
    /// `CLAUDE_CONFIG_DIR` of the agent; absent on the default login. An agent whose directory is
    /// not the one of the terminal's account is never held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_dir: Option<String>,
}

/// Result of `limits.hold`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum LimitsHoldAnswer {
    /// The agent proceeds. `reason` is set when there is no valid reading; the hook logs it.
    Go {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// The agent waits; the hook asks again.
    Hold(Paused),
}

/// Params of `limits.release` (#1512): the user lets the held agent in `terminal_id` continue. Until
/// the window it is held for resets, `limits.hold` answers `go` for that terminal. The result is
/// `{}`, also for a terminal that is not held.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitsRelease {
    pub terminal_id: String,
}

/// One window of `limits.report`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportedWindow {
    /// As [`LimitReading::window`], of Claude.
    pub window: String,
    /// Used share 0 to 1.
    pub utilization: f64,
    /// When the window resets (RFC 3339); absent when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<String>,
}

/// Params of `limits.report` (#1798): the readings a runner saw in the stream-json output of a
/// Claude run. The account is `account`, else the one of the terminal `terminal_id`, else
/// [`DEFAULT_ACCOUNT`]. The result is `{}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LimitsReport {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_id: Option<String>,
    pub windows: Vec<ReportedWindow>,
    /// When the runner got them, milliseconds since the epoch.
    pub read_at: u64,
}

/// Params of `limits.spend` (#1809): the cost of a completed assistant message of opencode. The
/// server adds it to the budgets of the provider; without one nothing happens. The result is `{}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LimitsSpend {
    /// A message counts once.
    pub message_id: String,
    /// The provider id of opencode, such as `anthropic`.
    pub provider: String,
    /// US dollars, not negative.
    pub cost: f64,
    /// When the message was completed, milliseconds since the epoch; it counts in that period only.
    pub completed_at: u64,
    /// The terminal of the opencode that wrote it, which is on this provider from then on (#1847).
    /// Absent from an older hook.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_id: Option<String>,
}

/// Why an agent is paused: the window at its threshold (the one that resets last).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paused {
    /// As [`LimitReading::window`].
    pub window: String,
    /// When it resets (RFC 3339); absent when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Event;

    #[test]
    fn a_snapshot_parses_with_and_without_optional_fields() {
        let s: LimitsSnapshot = serde_json::from_str(
            r#"{"accounts":[{"account":"default","readings":[{"account":"default","window":"five_hour","utilization":0.625,"resetsAt":"2026-12-06T20:00:00Z","readAt":5},{"account":"default","window":"seven_day","readAt":6}],"error":"x"},{"account":"work"}]}"#,
        )
        .unwrap();
        assert_eq!(s.accounts.len(), 2);
        assert_eq!(s.accounts[0].readings[0].utilization, Some(0.625));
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
    fn a_reading_carries_its_harness_and_one_without_is_claude() {
        let s: LimitsSnapshot = serde_json::from_str(
            r#"{"accounts":[{"account":"default"},{"agent":"copilot","account":"default","readings":[{"agent":"copilot","account":"default","window":"premium_monthly","utilization":0.13,"resetsAt":"2027-01-01T00:00:00Z","readAt":5}]}]}"#,
        )
        .unwrap();
        assert_eq!(
            s.find(CLAUDE_AGENT, DEFAULT_ACCOUNT).unwrap().agent,
            "claude"
        );
        let copilot = s.find(COPILOT_AGENT, DEFAULT_ACCOUNT).unwrap();
        assert_eq!(copilot.readings[0].agent, "copilot");
        assert_eq!(copilot.readings[0].window, "premium_monthly");
        assert!(s.find(COPILOT_AGENT, "work").is_none());
        let wire = serde_json::to_value(&s).unwrap();
        assert_eq!(wire["accounts"][1]["agent"], "copilot");
        assert_eq!(wire["accounts"][1]["readings"][0]["agent"], "copilot");
    }

    #[test]
    fn the_hold_request_and_its_answers_parse() {
        use serde_json::{from_value, json, to_value};
        let plain = json!({"terminal_id": "t1"});
        let p: LimitsHold = from_value(plain.clone()).unwrap();
        assert_eq!(p.config_dir, None);
        assert_eq!(to_value(&p).unwrap(), plain);
        let p: LimitsHold = from_value(json!({"terminal_id": "t1", "config_dir": "/c"})).unwrap();
        assert_eq!(p.config_dir.as_deref(), Some("/c"));

        let hold =
            json!({"decision": "hold", "window": "five_hour", "resets_at": "2026-12-06T20:00:00Z"});
        let a: LimitsHoldAnswer = from_value(hold.clone()).unwrap();
        assert_eq!(
            a,
            LimitsHoldAnswer::Hold(Paused {
                window: "five_hour".into(),
                resets_at: Some("2026-12-06T20:00:00Z".into()),
            })
        );
        assert_eq!(to_value(&a).unwrap(), hold);
        for go in [
            json!({"decision": "go"}),
            json!({"decision": "go", "reason": "no limit reading"}),
        ] {
            let a: LimitsHoldAnswer = from_value(go.clone()).unwrap();
            assert!(matches!(a, LimitsHoldAnswer::Go { .. }));
            assert_eq!(to_value(&a).unwrap(), go);
        }
    }

    #[test]
    fn the_release_request_parses() {
        let json = serde_json::json!({"terminal_id": "t1"});
        let p: LimitsRelease = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(p.terminal_id, "t1");
        assert_eq!(serde_json::to_value(&p).unwrap(), json);
        assert!(serde_json::from_str::<LimitsRelease>("{}").is_err());
    }

    #[test]
    fn the_report_request_parses() {
        use serde_json::{from_value, json, to_value};
        let full = json!({"account": "work", "terminal_id": "t1", "read_at": 5, "windows": [
            {"window": "five_hour", "utilization": 0.4, "resetsAt": "2026-12-06T20:00:00Z"},
            {"window": "seven_day", "utilization": 1.0}]});
        let p: LimitsReport = from_value(full.clone()).unwrap();
        assert_eq!(p.windows[0].utilization, 0.4);
        assert_eq!(p.windows[1].resets_at, None);
        assert_eq!(to_value(&p).unwrap(), full);
        let plain = json!({"windows": [], "read_at": 5});
        let p: LimitsReport = from_value(plain.clone()).unwrap();
        assert_eq!((p.account.clone(), p.terminal_id.clone()), (None, None));
        assert_eq!(to_value(&p).unwrap(), plain);
        assert!(from_value::<LimitsReport>(json!({"windows": []})).is_err());
    }

    #[test]
    fn the_spend_request_parses() {
        use serde_json::{from_value, json, to_value};
        let json = json!({"message_id": "msg_1", "provider": "anthropic", "cost": 0.25, "completed_at": 5});
        let p: LimitsSpend = from_value(json.clone()).unwrap();
        assert_eq!((p.cost, p.completed_at), (0.25, 5));
        assert_eq!(to_value(&p).unwrap(), json);
        assert_eq!(p.terminal_id, None);
        let mut full = json;
        full["terminal_id"] = json!("t1");
        let p: LimitsSpend = from_value(full.clone()).unwrap();
        assert_eq!(p.terminal_id.as_deref(), Some("t1"));
        assert_eq!(to_value(&p).unwrap(), full);
        assert!(from_value::<LimitsSpend>(json!({"message_id": "msg_1"})).is_err());
    }

    #[test]
    fn a_client_that_knows_no_harness_reads_an_answer_with_a_budget() {
        // `limits.get` as a client before #1514 reads it: accounts by name alone.
        #[derive(Deserialize)]
        struct OldSnapshot {
            accounts: Vec<OldAccount>,
        }
        #[derive(Deserialize)]
        struct OldAccount {
            account: String,
            readings: Vec<OldReading>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct OldReading {
            window: String,
            utilization: Option<f64>,
            resets_at: Option<String>,
        }
        let budget = AccountLimits {
            agent: OPENCODE_AGENT.into(),
            account: "anthropic".into(),
            readings: vec![LimitReading {
                agent: OPENCODE_AGENT.into(),
                account: "anthropic".into(),
                window: "budget_month".into(),
                utilization: Some(1.2),
                resets_at: Some("2027-01-01T00:00:00Z".into()),
                read_at: 5,
            }],
            error: None,
        };
        let wire = serde_json::to_string(&LimitsSnapshot {
            accounts: vec![budget],
        })
        .unwrap();
        let old: OldSnapshot = serde_json::from_str(&wire).unwrap();
        let account = &old.accounts[0];
        assert_eq!(account.account, "anthropic");
        assert_eq!(account.readings[0].window, "budget_month");
        assert_eq!(account.readings[0].utilization, Some(1.2));
        assert_eq!(
            account.readings[0].resets_at.as_deref(),
            Some("2027-01-01T00:00:00Z")
        );
    }

    #[test]
    fn a_terminal_shows_its_pause_and_an_older_one_has_none() {
        let mut json = serde_json::json!({
            "id": "t1", "space_id": "s1", "name": "n", "cwd": "/", "cols": 80, "rows": 24,
            "status": "running", "paused": {"window": "seven_day"}
        });
        let t: crate::Terminal = serde_json::from_value(json.clone()).unwrap();
        let paused = t.paused.clone().unwrap();
        assert_eq!(
            (paused.window.as_str(), paused.resets_at),
            ("seven_day", None)
        );
        assert_eq!(serde_json::to_value(&t).unwrap()["paused"], json["paused"]);
        json.as_object_mut().unwrap().remove("paused");
        let t: crate::Terminal = serde_json::from_value(json).unwrap();
        assert!(t.paused.is_none());
        assert!(serde_json::to_value(&t).unwrap().get("paused").is_none());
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
