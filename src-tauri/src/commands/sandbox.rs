//! The sandbox commands: whether this computer or a machine has `srt`, and its setup (ADR 0044).

use crate::sandbox_sources;
use std::sync::Arc;

use tauri::{Emitter, State};

use poimen_core::sandbox_checks;
use poimen_core::sandbox_runtime::{self, Setup};

use crate::sandbox_install::{self, Status};
use crate::{SharedMachines, gui_path, poimen_server, server_install};

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

/// The lookup result of this computer.
#[tauri::command]
pub(crate) async fn sandbox_status() -> Result<Status, String> {
    blocking(|| Ok(Status::of(sandbox_runtime::find()))).await
}

/// `poimen sandbox setup` on this computer; returns the lookup result afterwards.
#[tauri::command]
pub(crate) async fn sandbox_setup() -> Result<Status, String> {
    blocking(|| {
        let path = gui_path::child_path();
        sandbox_runtime::setup(&Setup {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            data_dir: sandbox_runtime::data_dir().as_deref(),
            search_path: &path,
            release: poimen_server::BUNDLED_VERSION,
            fetch: &server_install::Curl,
            version_of: &|program| sandbox_runtime::run_version(program, &path),
        })?;
        Ok(Status::of(sandbox_runtime::find()))
    })
    .await
}

/// The sandbox checks of `poimen doctor` for this computer; none where there is no sandbox.
#[tauri::command]
pub(crate) async fn sandbox_checks() -> Result<Vec<sandbox_checks::Check>, String> {
    blocking(|| {
        let path = gui_path::child_path();
        let run = |program: &std::path::Path, args: &[&str]| {
            let mut command = poimen_core::gui_path::command(program);
            command.args(args);
            if !cfg!(windows) {
                command.env("PATH", &path);
            }
            let output = command.output().map_err(|e| e.to_string())?;
            match output.status.success() {
                true => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
                false => Err(String::from_utf8_lossy(&output.stderr).trim().to_owned()),
            }
        };
        let data_dir = sandbox_runtime::data_dir();
        let os = std::env::consts::OS;
        let read = |file: &std::path::Path| std::fs::read_to_string(file).ok();
        let probe = sandbox_checks::probe(os, data_dir.as_deref(), &path, &run, &read);
        Ok(sandbox_checks::checks(&probe, true))
    })
    .await
}

/// The task modes, agent scripts and triggered gh-aw workflows with a sandbox profile, of the
/// user and of the repositories of `dirs`.
#[tauri::command]
pub(crate) async fn sandbox_sources(dirs: Vec<String>) -> Result<sandbox_sources::Sources, String> {
    blocking(move || {
        let home = crate::home_dir().ok_or("the home directory is not known")?;
        let settings = crate::commands::settings::get_settings();
        Ok(sandbox_sources::collect(
            &home,
            agent_scripts::dir::user_scripts_dir().as_deref(),
            &dirs,
            &settings.tasks,
            &settings.trusted_projects,
        ))
    })
    .await
}

/// The same lookup on a machine, read over ssh.
#[tauri::command]
pub(crate) async fn machine_sandbox_status(
    machines: State<'_, SharedMachines>,
    name: String,
) -> Result<Status, String> {
    let config = machines.config(&name)?;
    blocking(move || sandbox_install::status(&server_install::Ssh, &config)).await
}

/// Plans the setup of `srt` on a machine: reads it and downloads and verifies the archive here.
/// Nothing is written on the machine; the plan is kept until `machine_sandbox_run`.
#[tauri::command]
pub(crate) async fn machine_sandbox_plan(
    machines: State<'_, SharedMachines>,
    pending: State<'_, Arc<sandbox_install::Pending>>,
    name: String,
) -> Result<sandbox_install::Plan, String> {
    let config = machines.config(&name)?;
    let pending = pending.inner().clone();
    blocking(move || {
        let prepared = sandbox_install::prepare(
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
}

/// Runs the plan after the user confirmed it; progress is the event `machine:sandbox_step`.
#[tauri::command]
pub(crate) async fn machine_sandbox_run(
    app: tauri::AppHandle,
    pending: State<'_, Arc<sandbox_install::Pending>>,
    name: String,
) -> Result<(), String> {
    let prepared = pending
        .take(&name)
        .ok_or("the setup was not planned (or was started already)")?;
    blocking(move || {
        sandbox_install::run(&server_install::Ssh, &prepared, &|step| {
            let _ = app.emit("machine:sandbox_step", step);
        })
    })
    .await
}

/// Drops the plan of `machine_sandbox_plan` (the dialog was cancelled).
#[tauri::command]
pub(crate) fn machine_sandbox_cancel(
    pending: State<'_, Arc<sandbox_install::Pending>>,
    name: String,
) {
    let _ = pending.take(&name);
}
