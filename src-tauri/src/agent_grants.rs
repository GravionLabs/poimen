//! The commands of the app's answers to agents: the confirmation of a write into another space
//! (ADR 0012, #615), the scoped write grant of a lead agent (ADR 0018, #1211) and the worktree
//! start rule (ADR 0026, #1554), whose setting the settings view reads and writes here too. The
//! server holds the agent's call until the answer arrives.

use std::path::Path;

use poimen_client::protocol::{
    AgentGrantAnswer, AgentGrants, AgentWorktreeRuleAnswer, WorktreeStartMode,
};
use serde::Serialize;
use tauri::State;

use crate::{Shared, on_backend};

/// The user's answer to an agent that asks to write into another space (#615).
#[tauri::command]
pub async fn agent_confirm_answer(
    backend: State<'_, Shared>,
    id: String,
    approve: bool,
) -> Result<(), String> {
    on_backend(backend.inner(), move |b| {
        b.agent_confirm_answer(&id, approve)
    })
    .await
}

/// The user's answer to a lead agent that asks for a grant: no, or yes with fewer spaces, a lower
/// limit or without worktree starts; the server refuses a wider one.
#[tauri::command]
pub async fn agent_grant_answer(
    backend: State<'_, Shared>,
    id: String,
    approve: bool,
    spaces: Option<Vec<String>>,
    max_agents: Option<u32>,
    worktrees: Option<bool>,
) -> Result<(), String> {
    let answer = AgentGrantAnswer {
        id,
        approve,
        spaces,
        max_agents,
        worktrees,
    };
    on_backend(backend.inner(), move |b| b.agent_grant_answer(&answer)).await
}

/// Revokes an active grant; running agents are left alone.
#[tauri::command]
pub async fn agent_grant_revoke(backend: State<'_, Shared>, id: String) -> Result<(), String> {
    on_backend(backend.inner(), move |b| b.agent_grant_revoke(&id)).await
}

/// The active grants.
#[tauri::command]
pub async fn agent_grants(backend: State<'_, Shared>) -> Result<AgentGrants, String> {
    on_backend(backend.inner(), |b| b.agent_grants()).await
}

/// The user's answer to the first worktree start of an agent: the server saves it, with the limit
/// of a yes.
#[tauri::command]
pub async fn agent_worktree_rule_answer(
    backend: State<'_, Shared>,
    id: String,
    allow: bool,
    limit: Option<u32>,
) -> Result<(), String> {
    let answer = AgentWorktreeRuleAnswer { id, allow, limit };
    on_backend(backend.inner(), move |b| {
        b.agent_client()
            .ok_or("this backend has no confirmations")?
            .answer_worktree_rule(&answer)
            .map_err(|e| e.to_string())
    })
    .await
}

/// The setting of the worktree start rule as the settings view shows it.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct WorktreeRule {
    pub mode: WorktreeStartMode,
    pub limit: u32,
    /// `agents.crossSpaceStarts` is `allow` (ADR 0034).
    pub cross_space: bool,
}

fn read_rule(home: &Path) -> WorktreeRule {
    let setting = poimen_core::worktree_rule::load(home);
    WorktreeRule {
        mode: setting.mode,
        limit: setting.limit,
        cross_space: setting.cross_space,
    }
}

fn home() -> Result<std::path::PathBuf, String> {
    crate::home_dir().ok_or_else(|| "the home directory is not known (HOME or USERPROFILE)".into())
}

/// `agents.worktreeStarts` and `agents.worktreeStartLimit` of this computer's config.json.
#[tauri::command]
pub fn get_worktree_rule() -> Result<WorktreeRule, String> {
    Ok(read_rule(&home()?))
}

/// Writes the choice, the limit and the cross-space switch that are given; the server reads them
/// at the next start.
#[tauri::command]
pub fn set_worktree_rule(
    allow: Option<bool>,
    limit: Option<u32>,
    cross_space: Option<bool>,
) -> Result<WorktreeRule, String> {
    let home = home()?;
    poimen_core::worktree_rule::save(&home, allow, limit, cross_space)?;
    Ok(read_rule(&home))
}
