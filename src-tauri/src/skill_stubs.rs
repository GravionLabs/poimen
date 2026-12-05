//! The Settings button of the skill stubs (#1345): what `poimen skills install` writes, for every
//! agent whose config directory exists (`poimen_core::skill_stubs`, also used by the console).

use std::path::{Path, PathBuf};

use poimen_core::harness::Harness;
use poimen_core::skill_stubs::{self, Outcome};
use serde::Serialize;

/// One agent's skill directory and what happens to each file in it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStubs {
    pub agent: String,
    pub dir: PathBuf,
    pub files: Vec<Outcome>,
}

fn each(
    harnesses: &[Harness],
    home: &Path,
    apply: impl Fn(&Path) -> std::io::Result<Vec<Outcome>>,
) -> Result<Vec<AgentStubs>, String> {
    skill_stubs::targets(harnesses, home, None, skill_stubs::agent_present)?
        .into_iter()
        .map(|(agent, dir)| {
            let files = apply(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            Ok(AgentStubs { agent, dir, files })
        })
        .collect()
}

/// What an install would do, without writing (`write`, `update`, `unchanged`, `skip`).
pub fn plan(harnesses: &[Harness], home: &Path) -> Result<Vec<AgentStubs>, String> {
    let stubs = skill_stubs::stubs();
    each(harnesses, home, |dir| skill_stubs::plan(dir, &stubs))
}

/// Installs the stubs; a file the user changed is skipped with its reason.
pub fn install(harnesses: &[Harness], home: &Path) -> Result<Vec<AgentStubs>, String> {
    let stubs = skill_stubs::stubs();
    each(harnesses, home, |dir| skill_stubs::install(dir, &stubs))
}

async fn blocking(
    f: fn(&[Harness], &Path) -> Result<Vec<AgentStubs>, String>,
) -> Result<Vec<AgentStubs>, String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    let harnesses = crate::settings::load(&home).harnesses;
    tauri::async_runtime::spawn_blocking(move || f(&harnesses, &home))
        .await
        .map_err(|e| e.to_string())?
}

/// The files the Settings button would write per agent.
#[tauri::command]
pub(crate) async fn skill_stubs_plan() -> Result<Vec<AgentStubs>, String> {
    blocking(plan).await
}

/// Installs or updates the stubs and answers what was done per file.
#[tauri::command]
pub(crate) async fn skill_stubs_install() -> Result<Vec<AgentStubs>, String> {
    blocking(install).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use poimen_core::harness::default_harnesses;
    use poimen_core::skill_stubs::Action;

    #[test]
    fn plans_and_installs_for_the_agents_that_are_set_up() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        std::fs::create_dir(home.join(".copilot")).unwrap();
        let hs = default_harnesses();
        let p = plan(&hs, home).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].agent, "copilot");
        assert_eq!(p[0].files[0].action, Action::Write);
        assert_eq!(
            p[0].files[0].path,
            home.join(".copilot/skills/poimen/SKILL.md")
        );
        assert!(!p[0].files[0].path.exists());
        let done = install(&hs, home).unwrap();
        assert_eq!(done[0].files[0].action, Action::Write);
        assert!(done[0].files[0].path.exists());
        assert_eq!(
            plan(&hs, home).unwrap()[0].files[0].action,
            Action::Unchanged
        );
        let wire = serde_json::to_value(&done[0]).unwrap();
        assert_eq!(wire["files"][0]["action"], "write");
    }
}
