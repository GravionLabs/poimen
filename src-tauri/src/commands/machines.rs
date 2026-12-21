//! The machine commands: list, save, install, connect and the tasks on a machine.

use tauri::{Emitter, Manager, State};

use poimen_core::github;

use crate::backend;
use crate::{Shared, SharedMachines, deliver, home_dir, machines, on_backend, poimen_server};
use crate::{remote_runs, schedules, server_install, task_start, worktree};

/// The machines of the settings with their connection state (#279).
#[tauri::command]
pub(crate) fn list_machines(machines: State<'_, SharedMachines>) -> Vec<machines::MachineStatus> {
    machines.list()
}

/// Adds a machine or, with `original`, edits the one of that name (#861). Field errors come back
/// as `{field, message}` for the form; the settings watcher connects the machine.
#[tauri::command]
pub(crate) fn machine_save(
    original: Option<String>,
    name: String,
    ssh: String,
    repos_dir: String,
) -> Result<(), Vec<machines::FieldError>> {
    let home = home_dir().ok_or_else(|| {
        vec![machines::FieldError {
            field: None,
            message: "the home directory is not known (HOME or USERPROFILE)".into(),
        }]
    })?;
    machines::save_machine(&home, original.as_deref(), &name, &ssh, &repos_dir)
}

/// Plans the install or update of `poimen-server` on a machine (ADR 0013, #865): reads the
/// machine (`uname -sm`, `command -v`) and downloads and verifies the archive here. Nothing is
/// written on the machine; the plan is kept until `machine_install_run` or the next plan.
#[tauri::command]
pub(crate) async fn machine_install_plan(
    machines: State<'_, SharedMachines>,
    pending: State<'_, std::sync::Arc<server_install::Pending>>,
    name: String,
) -> Result<server_install::Plan, String> {
    let config = machines.config(&name)?;
    let pending = pending.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let prepared = server_install::prepare(
            &server_install::Ssh,
            &server_install::Curl,
            &config,
            poimen_server::BUNDLED_VERSION,
        )?;
        let plan = prepared.plan.clone();
        pending.put(prepared);
        Ok(plan)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Runs the plan of `machine_install_plan` after the user confirmed it; progress is the event
/// `machine:install_step`. On success the machine connects again (its check runs then).
#[tauri::command]
pub(crate) async fn machine_install_run(
    app: tauri::AppHandle,
    machines: State<'_, SharedMachines>,
    pending: State<'_, std::sync::Arc<server_install::Pending>>,
    name: String,
) -> Result<(), String> {
    let prepared = pending
        .take(&name)
        .ok_or("the install was not planned (or was started already)")?;
    let machines = machines.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let installed = server_install::run(&server_install::Ssh, &prepared, &|step| {
            let _ = app.emit("machine:install_step", step);
        })?;
        // The settings watcher restarts the machine when its entry changes; else reconnect.
        let changed = machines.config(&name)?.server_path != installed.server_path;
        if changed {
            let home = home_dir().ok_or("the home directory is not known")?;
            machines::record_install(&home, &name, installed.server_path.as_deref())
        } else {
            machines.reconnect(&name)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Drops the plan of `machine_install_plan` (the dialog was cancelled).
#[tauri::command]
pub(crate) fn machine_install_cancel(
    pending: State<'_, std::sync::Arc<server_install::Pending>>,
    name: String,
) {
    let _ = pending.take(&name);
}

/// The concrete hosts of `~/.ssh/config` for the add form (#863): names only, configured ones
/// marked; no SSH config is an empty list.
#[tauri::command]
pub(crate) fn ssh_config_hosts(machines: State<'_, SharedMachines>) -> Vec<machines::SshHost> {
    let Some(home) = home_dir() else {
        return Vec::new();
    };
    let configured: Vec<_> = machines.list().into_iter().map(|m| m.config).collect();
    machines::ssh_hosts(&home, &configured)
}

/// Removes a machine from the settings; its remote terminals keep running (#861).
#[tauri::command]
pub(crate) fn machine_remove(name: String) -> Result<(), String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    machines::remove_machine(&home, &name)
}

/// Tries to connect an offline or incompatible machine at once.
#[tauri::command]
pub(crate) fn reconnect_machine(
    machines: State<'_, SharedMachines>,
    name: String,
) -> Result<(), String> {
    machines.reconnect(&name)
}

/// The spaces of a machine's server; fails while the machine is not connected.
#[tauri::command]
pub(crate) async fn machine_snapshot(
    machines: State<'_, SharedMachines>,
    name: String,
) -> Result<backend::Snapshot, String> {
    let backend: Shared = machines.backend(&name)?;
    on_backend(&backend, |b| b.snapshot()).await
}

/// `repo.ensure` on a machine: its clone of `owner/repo`, cloned when absent (#283).
#[tauri::command]
pub(crate) async fn machine_repo_ensure(
    machines: State<'_, SharedMachines>,
    name: String,
    owner: String,
    repo: String,
) -> Result<poimen_client::protocol::RepoEnsureResult, String> {
    let backend = machines.backend(&name)?;
    tauri::async_runtime::spawn_blocking(move || backend.ensure_repo(&owner, &repo))
        .await
        .map_err(|e| e.to_string())?
}

/// `worktree.create` on a machine: the worktree of a task issue in its clone (#283).
#[tauri::command]
pub(crate) async fn machine_worktree_create(
    machines: State<'_, SharedMachines>,
    name: String,
    repo_dir: String,
    issue: poimen_client::protocol::TaskIssue,
    mode: String,
) -> Result<poimen_client::protocol::WorktreeCreateResult, String> {
    let backend = machines.backend(&name)?;
    tauri::async_runtime::spawn_blocking(move || backend.create_worktree(&repo_dir, issue, &mode))
        .await
        .map_err(|e| e.to_string())?
}

/// A tab with a command in a space of a machine (a task mode without a worktree).
#[tauri::command]
pub(crate) async fn machine_task_tab(
    machines: State<'_, SharedMachines>,
    name: String,
    space_id: String,
    dir: String,
    tab: String,
    command: String,
) -> Result<(), String> {
    let backend: Shared = machines.backend(&name)?;
    on_backend(&backend, move |b| {
        task_start::start_tab(b, &space_id, &dir, &tab, &command)
    })
    .await
}

/// "Clean up merged tasks" on a machine (#284): the merged pull requests come from the local `gh`
/// for the GitHub repository of the local clone at `dir`; the git work runs on the machine's
/// server (`worktree.cleanup` in its clone of that repository, the rules of #192). Only while the
/// machine is `connected`. Destructive, so only on a user action.
#[tauri::command]
pub(crate) async fn machine_task_cleanup(
    machines: State<'_, SharedMachines>,
    name: String,
    dir: String,
    focused_space: Option<String>,
    skip_teardown: Option<bool>,
) -> Result<worktree::CleanupReport, String> {
    let backend = machines.connected_backend(&name)?;
    tauri::async_runtime::spawn_blocking(move || {
        let root = worktree::main_worktree(std::path::Path::new(&dir))?;
        let repo = github::repo_of(&root)
            .ok_or_else(|| "the repository has no GitHub origin".to_owned())?;
        let merged = worktree::merged_prs(&github::SystemRunner, &repo)?;
        let result = backend.cleanup_worktrees(remote_cleanup_params(
            &repo,
            &merged,
            focused_space,
            skip_teardown == Some(true),
        ))?;
        Ok(remote_cleanup_report(result))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The `worktree.cleanup` request for `repo` and its merged pull requests.
pub(crate) fn remote_cleanup_params(
    repo: &github::Repo,
    merged: &[worktree::MergedPr],
    focused_space: Option<String>,
    skip_teardown: bool,
) -> poimen_client::protocol::WorktreeCleanup {
    poimen_client::protocol::WorktreeCleanup {
        owner: repo.owner.clone(),
        repo: repo.name.clone(),
        merged: merged
            .iter()
            .map(|m| poimen_client::protocol::MergedPull {
                branch: m.branch.clone(),
                number: m.number,
            })
            .collect(),
        focused_space,
        skip_teardown,
    }
}

/// A machine's `worktree.cleanup` result as the report of the local `task_cleanup`.
pub(crate) fn remote_cleanup_report(
    result: poimen_client::protocol::WorktreeCleanupResult,
) -> worktree::CleanupReport {
    worktree::CleanupReport {
        removed: result
            .removed
            .into_iter()
            .map(|r| worktree::Removed {
                path: r.path,
                branch: r.branch,
                pr: r.pr,
                branch_deleted: r.branch_deleted,
                note: r.note,
            })
            .collect(),
        left: result
            .left
            .into_iter()
            .map(|l| worktree::Left {
                path: l.path,
                branch: l.branch,
                pr: l.pr,
                reason: l.reason,
                command: l.command,
            })
            .collect(),
        teardown_untrusted: result.teardown_untrusted,
    }
}

/// Starts, keeps or stops the machine connections for `configs`; state changes go to the
/// frontend as `machine:state_changed`, the runs of a machine (`run.events`, #692) as `deliver`
/// with its name, every other event as `machine:event`; `server.awake_changed` of a machine also
/// keeps this machine awake (#2399).
pub(crate) fn sync_machines(
    machines: &machines::Machines,
    configs: &[machines::MachineConfig],
    handle: &tauri::AppHandle,
) {
    let runs = handle
        .state::<std::sync::Arc<remote_runs::RemoteRuns>>()
        .inner()
        .clone();
    let awake = handle
        .state::<std::sync::Arc<crate::remote_awake::RemoteAwake>>()
        .inner()
        .clone();
    machines.sync(configs, |config| {
        let handle = handle.clone();
        machines::Machine::start(
            config.clone(),
            std::sync::Arc::new(machines::SshConnector::new(&config.ssh, config.server_path.as_deref())),
            {
                let handle = handle.clone();
                let awake = awake.clone();
                move |status| {
                    // A machine that is not connected no longer keeps this one awake (#2399).
                    let connected = matches!(status.state, machines::State::Connected { .. });
                    awake.on_state(&status.config.name, connected);
                    schedules::remote::on_machine_state(&handle, status);
                    let _ = handle.emit("machine:state_changed", status);
                }
            },
            {
                let handle = handle.clone();
                let machine = config.name.clone();
                let runs = runs.clone();
                let awake = awake.clone();
                move |event| {
                    awake.on_event(&machine, &event.kind, &event.data);
                    // Progress events of the machine's runs go to the Deliver panel (#692).
                    if event.kind == "run.events" {
                        if let Some(payload) = runs.apply(&machine, &event.data, deliver::now_secs())
                        {
                            let _ = handle.emit("deliver", payload);
                        }
                        return;
                    }
                    schedules::remote::on_machine_event(&handle, &machine, event);
                    let _ = handle.emit(
                        "machine:event",
                        serde_json::json!({"machine": machine, "kind": event.kind, "data": event.data}),
                    );
                }
            },
        )
    });
    let names: Vec<&str> = configs.iter().map(|c| c.name.as_str()).collect();
    runs.retain(&names);
    awake.retain(&names);
}

#[cfg(test)]
mod tests {
    use super::*;

    // Clean up merged tasks on a machine (#284).

    #[test]
    fn remote_cleanup_sends_the_local_merged_pulls_and_maps_the_report_back() {
        let repo = github::Repo {
            host: "github.com".into(),
            owner: "o".into(),
            name: "app".into(),
        };
        let merged = [worktree::MergedPr {
            branch: "feat/7-x".into(),
            number: 70,
        }];
        let p = remote_cleanup_params(&repo, &merged, Some("s1".into()), true);
        assert_eq!((p.owner.as_str(), p.repo.as_str()), ("o", "app"));
        assert_eq!(p.merged[0].branch, "feat/7-x");
        assert_eq!(p.merged[0].number, 70);
        assert_eq!(p.focused_space.as_deref(), Some("s1"));
        assert!(p.skip_teardown);

        let result: poimen_client::protocol::WorktreeCleanupResult =
            serde_json::from_value(serde_json::json!({
                "path": "/srv/o/app",
                "removed": [{"path": "/srv/o/app-7", "branch": "feat/7-x", "pr": 70,
                             "branch_deleted": false, "note": "branch kept: protected"}],
                "left": [{"path": "/srv/o/app-8", "branch": "feat/8-y", "pr": 80,
                          "reason": "it has uncommitted or untracked changes", "command": "c"}],
                "teardown_untrusted": false
            }))
            .unwrap();
        let report = serde_json::to_value(remote_cleanup_report(result)).unwrap();
        assert_eq!(
            report,
            serde_json::json!({
                "removed": [{"path": "/srv/o/app-7", "branch": "feat/7-x", "pr": 70,
                             "branchDeleted": false, "note": "branch kept: protected"}],
                "left": [{"path": "/srv/o/app-8", "branch": "feat/8-y", "pr": 80,
                          "reason": "it has uncommitted or untracked changes", "command": "c"}],
                "teardownUntrusted": false
            })
        );
    }
}
