//! The result of `machine.check`.

use serde::{Deserialize, Serialize};

/// The outcome of one check of `machine.check`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Ok,
    /// Something tasks need is missing.
    Missing,
    /// Something optional is missing (one of two agents, a hook integration).
    Warning,
}

/// One check of `machine.check`: `id` is `server`, `git`, `gh`, `gh_auth`, `claude`, `copilot`,
/// `hooks_claude` or `hooks_copilot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineCheckItem {
    pub id: String,
    pub status: CheckStatus,
    /// What was found (a path, a version) or why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The command to run on the machine to fix it; poimen never runs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// Result of `machine.check` (since protocol 6, additive).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineCheckResult {
    pub version: String,
    pub protocol: u32,
    pub checks: Vec<MachineCheckItem>,
}

impl MachineCheckResult {
    /// No check is `missing` (warnings do not count).
    pub fn ok(&self) -> bool {
        self.checks.iter().all(|c| c.status != CheckStatus::Missing)
    }
}
