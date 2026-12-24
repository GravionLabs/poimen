//! Where sandbox profiles come from (ADR 0044), for Settings > Sandbox > Profiles. Read only.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use poimen_core::script_trust::trusted_scripts;
use poimen_core::{git, schedules, tasks, trust};
use serde::Serialize;

use crate::scripts::{ScriptRow, list_scripts};

/// A task mode or agent script that sets a profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Use {
    /// `mode` or `script`.
    pub kind: &'static str,
    pub name: String,
    pub profile: String,
    /// `your config`, `your script <file>`, `project file <file>` or `project script <file>`.
    pub source: String,
}

/// A gh-aw workflow with triggers, or with an entry in `triggers.workflowSandbox`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Workflow {
    pub root: String,
    /// Relative to `root`.
    pub path: String,
    pub profile: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Sources {
    pub uses: Vec<Use>,
    pub workflows: Vec<Workflow>,
}

/// The sources of the user below `home` and of the repositories that hold `dirs`.
pub fn collect(
    home: &Path,
    user_scripts: Option<&Path>,
    dirs: &[String],
    user_modes: &tasks::TaskModes,
    trusted_projects: &BTreeMap<String, String>,
) -> Sources {
    let mut out = Sources::default();
    for mode in &user_modes.modes {
        if let Some(profile) = mode.sandbox {
            out.uses.push(Use {
                kind: "mode",
                name: mode.name.clone(),
                profile: profile.name().to_owned(),
                source: "your config".into(),
            });
        }
    }
    let trusted = trusted_scripts(home);
    let script_use = |whose: &str, row: &ScriptRow| {
        let profile = row.declared_sandbox.clone()?;
        Some(Use {
            kind: "script",
            name: row.name.clone(),
            profile,
            source: format!("{whose} {}", row.path),
        })
    };
    let own = list_scripts(None, user_scripts, &trusted);
    out.uses
        .extend(own.user.iter().filter_map(|r| script_use("your script", r)));

    let config = std::fs::read_to_string(poimen_core::settings::config_path(home))
        .ok()
        .and_then(|text| poimen_core::jsonc::from_str(&text).ok())
        .unwrap_or_default();
    let schedules = schedules::parse(&config, Some(home), &mut Vec::new());
    let roots: BTreeSet<String> = dirs.iter().filter_map(|dir| git::toplevel(dir)).collect();
    let mut workflows: BTreeSet<(String, String)> = BTreeSet::new();
    for root in &roots {
        let sources = trust::Sources::read(root);
        let resolved = tasks::for_project(user_modes, &sources, trusted_projects);
        let file = sources.project.as_ref().map(|(path, _)| path.clone());
        for mode in &resolved.modes.modes {
            if let (Some(profile), Some(file)) = (mode.project_sandbox, &file) {
                out.uses.push(Use {
                    kind: "mode",
                    name: mode.name.clone(),
                    profile: profile.name().to_owned(),
                    source: format!("project file {}", Path::new(file).display()),
                });
            }
        }
        for row in list_scripts(Some(Path::new(root)), None, &trusted).project {
            out.uses.extend(script_use("project script", &row));
            if row.gh_aw && !row.triggers.is_empty() {
                let path = format!("{}/{}", agent_scripts::dir::GH_AW_WORKFLOWS, row.file_name);
                workflows.insert((root.clone(), path));
            }
        }
    }
    // Entries of repositories that are not open stay editable.
    for (root, paths) in &schedules.workflow_sandbox {
        workflows.extend(paths.keys().map(|path| (root.clone(), path.clone())));
    }
    out.workflows = workflows
        .into_iter()
        .map(|(root, path)| Workflow {
            profile: schedules.sandbox(&root, &path).to_owned(),
            root,
            path,
        })
        .collect();
    out
}

#[cfg(test)]
#[path = "sandbox_sources_tests.rs"]
mod tests;
