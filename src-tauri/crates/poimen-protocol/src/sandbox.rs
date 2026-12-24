//! `terminal.report_sandbox` (ADR 0044): `poimen-server sandbox-run` says under which profile the
//! agent of its terminal runs and gets the socket of that sandbox. Only for the local socket: a
//! sandboxed process cannot call it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Params of `terminal.report_sandbox`. `profile` is `worktree` or `offline` before the sandboxed
/// process starts, then with `root`; absent once it ended.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalReportSandbox {
    pub terminal_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The directory the process works in and may write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<PathBuf>,
    /// The harness the profile was made for; what the process starts gets the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
}

/// Result of `terminal.report_sandbox`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxSocket {
    /// What the sandboxed process gets as `POIMEN_SOCKET`: it takes only the requests a sandbox
    /// may make. Absent for the end of a sandbox, and from a server that has no such sockets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub socket: Option<PathBuf>,
}

/// `TerminalCreate.sandbox`: how a sandboxed caller wants its new terminal sandboxed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxWish {
    /// Never looser than the caller's own.
    pub profile: String,
    /// The harness that will run there; refused when it is not the caller's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_without_a_profile_ends_the_sandbox() {
        let line = r#"{"terminal_id":"t1","profile":"worktree","root":"/r"}"#;
        let started: TerminalReportSandbox = serde_json::from_str(line).unwrap();
        assert_eq!(started.profile.as_deref(), Some("worktree"));
        assert_eq!(serde_json::to_string(&started).unwrap(), line);
        let ended: TerminalReportSandbox = serde_json::from_str(r#"{"terminal_id":"t1"}"#).unwrap();
        assert_eq!(ended.profile, None);
    }

    #[test]
    fn the_answer_and_the_wish_leave_out_what_they_do_not_say() {
        let line = r#"{"socket":"/run/box/k/s"}"#;
        let opened: SandboxSocket = serde_json::from_str(line).unwrap();
        assert_eq!(serde_json::to_string(&opened).unwrap(), line);
        let older: SandboxSocket = serde_json::from_str("{}").unwrap();
        assert_eq!(older.socket, None);
        let line = r#"{"profile":"offline"}"#;
        let wish: SandboxWish = serde_json::from_str(line).unwrap();
        assert_eq!((wish.profile.as_str(), &wish.harness), ("offline", &None));
        assert_eq!(serde_json::to_string(&wish).unwrap(), line);
    }
}
