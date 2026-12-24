//! The task commands: the plan of a task and the task modes.

use poimen_core::{git, tasks, trust, typed_line::Shell};

use crate::commands::settings::get_settings;
use crate::{task_start, worktree};

/// The shell a task is typed into. Windows is no remote machine (ADR 0035).
fn target_shell(machine: Option<&str>) -> Shell {
    match machine {
        Some(_) => Shell::Posix,
        None => Shell::local(),
    }
}

/// The expanded command, space label and tab name of `issue` in the task mode `mode` of the
/// repository of `repo_dir` (see `task_start::plan`), for the shell of `machine` or of this one.
#[tauri::command]
pub(crate) async fn task_plan(
    repo_dir: String,
    issue: worktree::Issue,
    mode: String,
    machine: Option<String>,
) -> Result<task_start::Plan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let settings = get_settings();
        let root = git::toplevel(&repo_dir).unwrap_or_else(|| repo_dir.clone());
        let sources = trust::Sources::read(&root);
        let resolved = tasks::for_project(&settings.tasks, &sources, &settings.trusted_projects);
        let repo = std::path::Path::new(&root)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        task_start::plan(
            &resolved.modes,
            &settings.harnesses,
            &settings.sandbox,
            task_start::Place {
                dir: std::path::Path::new(&repo_dir),
                repo: &repo,
                shell: target_shell(machine.as_deref()),
            },
            &issue,
            &mode,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The task modes for the repository of `dir` (the user's `tasks` in config.json with the trusted
/// project file's `tasks` merged over them); without `dir` only the user's.
#[tauri::command]
pub(crate) async fn get_task_modes(dir: Option<String>) -> tasks::Resolved {
    tauri::async_runtime::spawn_blocking(move || {
        let settings = get_settings();
        let Some(dir) = dir else {
            return tasks::Resolved {
                modes: settings.tasks,
                note: None,
            };
        };
        let root = git::toplevel(&dir).unwrap_or(dir);
        let sources = trust::Sources::read(&root);
        tasks::for_project(&settings.tasks, &sources, &settings.trusted_projects)
    })
    .await
    .unwrap_or_else(|_| tasks::Resolved {
        modes: tasks::TaskModes::default(),
        note: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_reads_a_task_with_its_own_shell() {
        assert_eq!(target_shell(Some("dev")), Shell::Posix);
        assert_eq!(target_shell(None), Shell::local());
    }
}
