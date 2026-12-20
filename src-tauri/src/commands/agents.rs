//! The agent commands: start, rename and the agent actions.

use tauri::State;

use poimen_core::{agent_actions, git, sandbox_profile, trust};

use crate::commands::settings::get_settings;
use crate::{Shared, SharedMachines, on_routed};

/// Starts a supported agent in an existing pane at a shell prompt, with an account when one is
/// chosen (#1351); can take a while.
#[tauri::command]
pub(crate) async fn agent_start(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
    kind: String,
    name: Option<String>,
    args: Vec<String>,
    account: Option<crate::backend::AccountChoice>,
) -> Result<(), String> {
    let sandbox = get_settings().sandbox;
    let under = sandbox_profile::line_prefix(sandbox.profile, &kind, &sandbox.hosts);
    on_routed(
        backend.inner(),
        machines.inner(),
        &terminal_id,
        move |b, id| b.agent_start(id, &kind, name.as_deref(), &args, account.as_ref(), &under),
    )
    .await
}

/// Renames an agent; an empty name clears it.
#[tauri::command]
pub(crate) async fn agent_rename(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    target: String,
    name: Option<String>,
) -> Result<(), String> {
    on_routed(backend.inner(), machines.inner(), &target, move |b, id| {
        b.agent_rename(id, name.as_deref())
    })
    .await
}

/// The agent actions for the repository of `root`: defaults, the user's `github.agentActions` and
/// the trusted project file's, each entry with its source; without `root` only the first two.
#[tauri::command]
pub(crate) async fn get_agent_actions(root: Option<String>) -> agent_actions::Resolved {
    tauri::async_runtime::spawn_blocking(move || resolved_agent_actions(root))
        .await
        .unwrap_or_default()
}

pub(crate) fn resolved_agent_actions(root: Option<String>) -> agent_actions::Resolved {
    let settings = get_settings();
    let Some(dir) = root else {
        return agent_actions::Resolved {
            actions: agent_actions::resolve(&settings.agent_actions, &[]),
            note: None,
        };
    };
    let root = git::toplevel(&dir).unwrap_or(dir);
    let sources = trust::Sources::read(&root);
    agent_actions::for_project(
        &settings.agent_actions,
        &settings.harnesses,
        &sources,
        &settings.trusted_projects,
    )
}

/// The programs to start for the action `id` on `items` in the repository of `root`; `harness` and
/// `model` replace the action's own (the dialog of Shift+click).
#[tauri::command]
pub(crate) async fn agent_action_plan(
    root: String,
    id: String,
    repo: String,
    items: Vec<agent_actions::Item>,
    harness: Option<String>,
    model: Option<String>,
    suffix: Option<String>,
) -> Result<Vec<agent_actions::Launch>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let resolved = resolved_agent_actions(Some(root));
        let action = resolved
            .actions
            .iter()
            .find(|a| a.spec.id == id)
            .ok_or_else(|| format!("unknown agent action {id:?}"))?;
        agent_actions::plan(
            &action.spec,
            &get_settings().harnesses,
            &repo,
            &items,
            harness.as_deref(),
            model.as_deref(),
            suffix.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The program to start for "Agent with prompt" of the deliver dialog; the error is why it cannot
/// start (an unknown placeholder, for one).
#[tauri::command]
pub(crate) async fn agent_prompt_plan(
    start: agent_actions::PromptStart,
) -> Result<Vec<agent_actions::Launch>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        agent_actions::plan_prompt(&get_settings().harnesses, &start)
    })
    .await
    .map_err(|e| e.to_string())?
}
