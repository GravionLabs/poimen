//! `terminal.report_sandbox` (ADR 0044): `poimen-server sandbox-run` says under which profile the
//! agent of its terminal runs.

use serde::{Deserialize, Serialize};

/// Params of `terminal.report_sandbox`. `profile` is `worktree` or `offline` while the sandboxed
/// process runs; absent once it ended. The answer is `{}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalReportSandbox {
    pub terminal_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_without_a_profile_ends_the_sandbox() {
        let line = r#"{"terminal_id":"t1","profile":"worktree"}"#;
        let started: TerminalReportSandbox = serde_json::from_str(line).unwrap();
        assert_eq!(started.profile.as_deref(), Some("worktree"));
        assert_eq!(serde_json::to_string(&started).unwrap(), line);
        let ended: TerminalReportSandbox = serde_json::from_str(r#"{"terminal_id":"t1"}"#).unwrap();
        assert_eq!(ended.profile, None);
    }
}
