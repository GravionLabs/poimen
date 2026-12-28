//! Read-only checks of a computer: `machine.check` of a connected machine or of this one, and the
//! agent detection of the first-run setup (ADR 0022).

use std::collections::BTreeMap;

use poimen_client::protocol::MachineCheckResult;
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::{Shared, SharedMachines, gui_path, home_dir, layout, settings, templates};

/// What a connected machine has for tasks (git, gh and its login, agents, hooks) and the command
/// to fix each gap (#281); fails while the machine is not connected. Nothing is run or installed
/// by poimen beyond the read-only checks of the machine's own server.
#[tauri::command]
pub(crate) async fn machine_check(
    machines: State<'_, SharedMachines>,
    name: String,
) -> Result<MachineCheckResult, String> {
    let backend = machines.backend(&name)?;
    tauri::async_runtime::spawn_blocking(move || backend.machine_check())
        .await
        .map_err(|e| e.to_string())?
}

/// The same checks of the local server, for the setup dialog.
#[tauri::command]
pub(crate) async fn local_check(backend: State<'_, Shared>) -> Result<MachineCheckResult, String> {
    let backend = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || check_of(&*backend))
        .await
        .map_err(|e| e.to_string())?
}

fn check_of(backend: &dyn crate::backend::ServerBackend) -> Result<MachineCheckResult, String> {
    backend
        .agent_client()
        .ok_or("this backend cannot check the computer")?
        .machine_check()
        .map_err(|e| e.to_string())
}

/// What the agent step of the setup needs.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct SetupAgents {
    /// The installed agents among those the first start seeds, in its order.
    agents: Vec<String>,
    /// Whether `spaces.layout` of the user config is a seeded one.
    seeded: bool,
    /// Per installed agent, the `spaces.layout` seeded with that agent in the root pane.
    layouts: BTreeMap<String, Value>,
}

fn agents_for(current: Option<&layout::Layout>, available: impl Fn(&str) -> bool) -> SetupAgents {
    let agents = templates::installed_agents(available);
    let layouts = agents
        .iter()
        .map(|first| {
            let mut order = agents.clone();
            order.sort_by_key(|a| a != first);
            let seeded = templates::seeded_layout(&order);
            (first.clone(), layout::to_config(&seeded))
        })
        .collect();
    SetupAgents {
        seeded: current.is_some_and(templates::is_seeded_layout),
        agents,
        layouts,
    }
}

/// The installed agents, detected as `seed_space_defaults` does, and the seeded layouts. Writes
/// nothing.
#[tauri::command]
pub(crate) async fn setup_agents() -> Result<SetupAgents, String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    tauri::async_runtime::spawn_blocking(move || {
        let path = gui_path::child_path();
        agents_for(settings::load(&home).spaces_layout.as_ref(), |p| {
            gui_path::resolve_program(p, &path).is_some()
        })
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(found: &SetupAgents, agent: &str) -> Vec<String> {
        found.layouts[agent]["panes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn each_installed_agent_gets_a_layout_with_it_first() {
        let found = agents_for(None, |p| p == "claude" || p == "copilot");
        assert_eq!(found.agents, ["claude", "copilot"]);
        assert_eq!(roots(&found, "claude"), ["claude", "copilot", "shell"]);
        assert_eq!(roots(&found, "copilot"), ["copilot", "claude", "shell"]);
        assert!(!found.seeded, "there is no spaces.layout to call seeded");
    }

    #[test]
    fn an_installed_opencode_is_offered_and_can_take_the_root_pane() {
        let found = agents_for(None, |p| p == "claude" || p == "opencode");
        assert_eq!(found.agents, ["claude", "opencode"]);
        assert_eq!(roots(&found, "opencode"), ["opencode", "claude", "shell"]);
    }

    #[test]
    fn a_seeded_layout_is_recognised_also_after_an_agent_was_added_or_removed() {
        let seeded = templates::seeded(|p| p == "claude").0;
        assert!(agents_for(Some(&seeded), |p| p == "copilot").seeded);
        assert!(!agents_for(Some(&layout::default_layout()), |_| true).seeded);
    }

    #[test]
    fn without_an_agent_there_is_nothing_to_choose() {
        let found = agents_for(None, |_| false);
        assert!(found.agents.is_empty() && found.layouts.is_empty());
    }

    #[test]
    fn the_local_check_needs_a_backend_with_a_server() {
        let fake = crate::backend_fake::FakeBackend::default();
        assert!(check_of(&fake).unwrap_err().contains("cannot check"));
    }
}
