//! `schedule.list` (#1000, ADR 0020): the schedules of the user config with their next run, last
//! result and the runs the server started for them. `schedule.alerts` and `schedule.ack_alerts`
//! (#1308): the failed runs and skips no app has acknowledged. `schedule.register` and
//! `schedule.unregister` (#1096, protocol 14): the schedules of trusted project agent scripts.

use serde::{Deserialize, Serialize};

/// What became of a due time or of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleOutcome {
    Running,
    /// The command exited with 0.
    Ok,
    /// It exited with another code, could not be started, or its end is unknown.
    Failed,
    /// Nothing was started; the reason says why.
    Skipped,
}

/// The last thing that happened to a schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleResult {
    pub outcome: ScheduleOutcome,
    /// Milliseconds since the epoch.
    pub at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// A run the server started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRun {
    pub terminal_id: String,
    /// The due time the run belongs to.
    pub due_ms: u64,
    pub started_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
    /// Absent while it runs, and when its end is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<u32>,
    pub outcome: ScheduleOutcome,
}

/// What a schedule starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleKind {
    /// The command of a task mode, an entry of `schedules[]` of the user config (#1000).
    #[default]
    Command,
    /// A trigger of a registered agent script (#1096).
    Script,
}

/// One schedule as the server sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleInfo {
    /// Identifies the schedule: for a command its directory, mode, cron expression and time zone;
    /// for a script `script|<root>|<path>|<cron>|<timezone>`.
    pub key: String,
    /// Absent from a server before protocol 14: `command`.
    #[serde(default)]
    pub kind: ScheduleKind,
    /// Empty for a script whose triggers cannot be read.
    pub cron: String,
    pub timezone: String,
    /// The directory of the run; the repository root for a script.
    pub dir: String,
    /// The task mode; the script path relative to the root for a script.
    pub mode: String,
    /// A script: the repository root of the registration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// A script: its path relative to the root, `/` separated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub enabled: bool,
    /// Why the schedule cannot run (a script only); it then has no next due time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The next due time; absent for a switched off schedule, during the global pause, for one
    /// that cannot run and for an expression that never matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<ScheduleResult>,
    /// Newest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<ScheduleRun>,
}

/// Result of `schedule.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleList {
    /// `triggers.paused` of the user config: nothing starts.
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub schedules: Vec<ScheduleInfo>,
}

/// A failed run or collapsed skips that no app has acknowledged yet (#1308).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleAlert {
    /// Stays the same while skips are added to the alert.
    pub id: u64,
    /// Grows with every change of any alert; `schedule.ack_alerts` removes up to one.
    pub seq: u64,
    /// The key of the schedule.
    pub key: String,
    pub dir: String,
    pub mode: String,
    /// `failed` or `skipped`.
    pub outcome: ScheduleOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The last time, milliseconds since the epoch.
    pub at_ms: u64,
    /// How often it happened; always 1 for a failed run.
    pub count: u32,
}

/// Result of `schedule.alerts`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleAlerts {
    /// In the order of `seq`, newest last.
    #[serde(default)]
    pub alerts: Vec<ScheduleAlert>,
}

/// Params of `schedule.ack_alerts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleAckAlerts {
    /// Every alert with a `seq` up to this one is removed.
    pub up_to: u64,
}

/// Params of `schedule.register`: the schedule of a trusted project script (#1096). Registering
/// the same `root` and `path` again replaces the hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRegister {
    /// The repository root, absolute.
    pub root: String,
    /// The script file relative to `root`, `/` separated.
    pub path: String,
    /// The SHA-256 (lowercase hex) of the content the user trusted with the schedule consent.
    pub sha256: String,
}

/// Params of `schedule.unregister`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleUnregister {
    pub root: String,
    pub path: String,
}

/// Result of `schedule.unregister`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleUnregistered {
    /// `false` when nothing was registered for the script.
    pub removed: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schedule_list_parses_with_runs_and_without_the_optional_fields() {
        let full = r#"{"paused":true,"schedules":[{"key":"/r|loop|0 9 * * *|Europe/Zurich",
            "cron":"0 9 * * *","timezone":"Europe/Zurich","dir":"/r","mode":"loop",
            "enabled":true,"next_ms":2000,
            "last":{"outcome":"skipped","at_ms":1000,"reason":"paused"},
            "runs":[{"terminal_id":"t3","due_ms":900,"started_ms":901,"ended_ms":950,
            "exit_code":1,"outcome":"failed"},
            {"terminal_id":"t4","due_ms":960,"started_ms":961,"outcome":"running"}]}]}"#;
        let list: ScheduleList = serde_json::from_str(full).unwrap();
        assert!(list.paused);
        let s = &list.schedules[0];
        assert_eq!(s.next_ms, Some(2000));
        assert_eq!(s.last.as_ref().unwrap().outcome, ScheduleOutcome::Skipped);
        assert_eq!(s.runs[0].exit_code, Some(1));
        assert_eq!(s.runs[1].outcome, ScheduleOutcome::Running);
        assert_eq!(s.runs[1].ended_ms, None);
        let back: ScheduleList =
            serde_json::from_str(&serde_json::to_string(&list).unwrap()).unwrap();
        assert_eq!(back, list);

        let bare: ScheduleList = serde_json::from_str(
            r#"{"schedules":[{"key":"k","cron":"* * * * *","timezone":"UTC","dir":"/r",
                "mode":"m","enabled":false}]}"#,
        )
        .unwrap();
        assert!(!bare.paused);
        assert_eq!(bare.schedules[0].next_ms, None);
        assert!(bare.schedules[0].runs.is_empty());
    }

    #[test]
    fn a_script_schedule_parses_and_an_old_entry_is_a_command() {
        let text = r#"{"paused":false,"schedules":[{"key":"script|/r|.agents/scripts/a.md|0 9 * * *|UTC",
            "kind":"script","cron":"0 9 * * *","timezone":"UTC","dir":"/r",
            "mode":".agents/scripts/a.md","root":"/r","path":".agents/scripts/a.md",
            "enabled":true,"reason":"the harness copilot refuses a triggered run"}]}"#;
        let list: ScheduleList = serde_json::from_str(text).unwrap();
        let s = &list.schedules[0];
        assert_eq!(s.kind, ScheduleKind::Script);
        assert_eq!(s.root.as_deref(), Some("/r"));
        assert_eq!(s.path.as_deref(), Some(".agents/scripts/a.md"));
        assert_eq!(
            s.reason.as_deref(),
            Some("the harness copilot refuses a triggered run")
        );
        let back: ScheduleList =
            serde_json::from_str(&serde_json::to_string(&list).unwrap()).unwrap();
        assert_eq!(back, list);

        let old: ScheduleInfo = serde_json::from_str(
            r#"{"key":"k","cron":"* * * * *","timezone":"UTC","dir":"/r","mode":"m","enabled":true}"#,
        )
        .unwrap();
        assert_eq!(old.kind, ScheduleKind::Command);
        assert_eq!((old.root, old.path, old.reason), (None, None, None));
        let json = serde_json::to_value(ScheduleInfo::default()).unwrap();
        assert_eq!(json["kind"], "command");
    }

    #[test]
    fn schedule_register_and_unregister_parse() {
        let register: ScheduleRegister =
            serde_json::from_str(r#"{"root":"/r","path":".agents/scripts/a.md","sha256":"ab12"}"#)
                .unwrap();
        assert_eq!(
            register,
            ScheduleRegister {
                root: "/r".into(),
                path: ".agents/scripts/a.md".into(),
                sha256: "ab12".into(),
            }
        );
        assert!(
            serde_json::from_str::<ScheduleRegister>(r#"{"root":"/r","path":"a.md"}"#).is_err()
        );
        let unregister: ScheduleUnregister =
            serde_json::from_str(r#"{"root":"/r","path":".agents/scripts/a.md"}"#).unwrap();
        assert_eq!(unregister.path, ".agents/scripts/a.md");
        assert!(serde_json::from_str::<ScheduleUnregister>(r#"{"root":"/r"}"#).is_err());
        let removed: ScheduleUnregistered = serde_json::from_str(r#"{"removed":true}"#).unwrap();
        assert!(removed.removed);
    }

    #[test]
    fn schedule_alerts_and_their_acknowledgement_parse() {
        let text = r#"{"alerts":[{"id":1,"seq":4,"key":"k","dir":"/r","mode":"loop",
            "outcome":"skipped","reason":"paused","at_ms":1000,"count":3},
            {"id":5,"seq":5,"key":"k","dir":"/r","mode":"loop","outcome":"failed",
            "at_ms":2000,"count":1}]}"#;
        let alerts: ScheduleAlerts = serde_json::from_str(text).unwrap();
        assert_eq!(alerts.alerts[0].count, 3);
        assert_eq!(alerts.alerts[0].seq, 4);
        assert_eq!(alerts.alerts[0].reason.as_deref(), Some("paused"));
        assert_eq!(alerts.alerts[1].outcome, ScheduleOutcome::Failed);
        assert_eq!(alerts.alerts[1].reason, None);
        let back: ScheduleAlerts =
            serde_json::from_str(&serde_json::to_string(&alerts).unwrap()).unwrap();
        assert_eq!(back, alerts);
        let ack: ScheduleAckAlerts = serde_json::from_str(r#"{"up_to":5}"#).unwrap();
        assert_eq!(ack, ScheduleAckAlerts { up_to: 5 });
    }
}
