//! Running, trying and cancelling a gh-aw workflow on GitHub (#1892). Each write is asked for in
//! the frontend with a confirmation and goes through `gh` with the repository's host; the argv is
//! built in `poimen_core::gh_aw` and never passes through a shell. A trial runs in a pane with its
//! working directory below poimen's state directory, so `trials/` is not written into the
//! repository.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use poimen_core::gh_aw;
use poimen_core::gh_aw_runs::is_extension_missing;
use poimen_core::github::{self, Client, GhError, Repo, Runner, is_github_com};
use serde::Serialize;
use tauri::State;

use crate::backend::TerminalBackend;
use crate::{GithubClient, Shared};

/// What the confirmation dialog names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// `owner/name`.
    pub repo: String,
    /// The repository `gh aw trial` creates or reuses; asked for a trial only.
    pub trial_repo: Option<String>,
}

/// The answer of a run or a trial.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Outcome {
    /// Started on GitHub; `url` is the Actions run when GitHub named it.
    Started { url: Option<String> },
    /// The pane of the trial; its result file is in `result_dir`.
    #[serde(rename_all = "camelCase")]
    Trial {
        terminal_id: String,
        result_dir: String,
    },
    /// The `gh aw` extension is not installed.
    ExtensionMissing,
}

fn message(error: GhError) -> String {
    match error {
        GhError::GhMissing => "gh is not installed".into(),
        GhError::NotLoggedIn { host } => match host {
            Some(host) => format!("gh is not logged in to {host}"),
            None => "gh is not logged in".into(),
        },
        GhError::Offline => "GitHub cannot be reached".into(),
        GhError::RateLimited { .. } => "the rate limit of GitHub is reached".into(),
        GhError::NotFound => "not found on GitHub".into(),
        GhError::Other { message } => message,
    }
}

fn missing_extension(error: &GhError) -> bool {
    matches!(error, GhError::Other { message } if is_extension_missing(message))
}

/// The workflow name of the file `file` of `.github/workflows/`, which is what `gh aw` takes.
fn workflow_name(file: &str) -> Result<&str, String> {
    file.strip_suffix(".md")
        .filter(|n| !n.is_empty() && !n.starts_with('-') && !n.contains(['/', '\\']))
        .ok_or_else(|| format!("{file}: not a workflow file"))
}

fn workflows_dir(dir: &str) -> PathBuf {
    agent_scripts::dir::project_root(Path::new(dir)).join(agent_scripts::dir::GH_AW_WORKFLOWS)
}

fn repo_of(dir: &str) -> Result<Repo, String> {
    github::repo_of(Path::new(dir)).ok_or_else(|| format!("{dir}: no GitHub repository"))
}

pub fn info<R: Runner>(client: &Client<R>, repo: &Repo, trial: bool) -> Result<Info, String> {
    let trial_repo = if trial {
        let argv = ["api", "user", "--jq", ".login"].map(str::to_owned);
        let login = client.read(&repo.host, &argv).map_err(message)?;
        Some(format!("{}/gh-aw-trial", login.trim()))
    } else {
        None
    };
    Ok(Info {
        repo: format!("{}/{}", repo.owner, repo.name),
        trial_repo,
    })
}

pub fn run<R: Runner>(
    client: &Client<R>,
    repo: &Repo,
    dir: &str,
    file: &str,
    inputs: &BTreeMap<String, String>,
) -> Result<Outcome, String> {
    let name = workflow_name(file)?;
    if !workflows_dir(dir)
        .join(format!("{name}.lock.yml"))
        .is_file()
    {
        return Err(gh_aw::NOT_COMPILED.into());
    }
    let inputs: BTreeMap<String, String> = inputs
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    match client.mutate(repo, &gh_aw::run_argv(name, repo, &inputs)) {
        Ok(json) => Ok(Outcome::Started {
            url: gh_aw::run_url(&json)?,
        }),
        Err(e) if missing_extension(&e) => Ok(Outcome::ExtensionMissing),
        Err(e) => Err(message(e)),
    }
}

static TRIALS: AtomicU64 = AtomicU64::new(0);

/// A new directory of one trial below `trials_root`, so its `trials/` holds its result only.
fn trial_dir(trials_root: &Path) -> Result<PathBuf, String> {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let n = TRIALS.fetch_add(1, Ordering::Relaxed);
    let dir = trials_root.join(format!("{stamp}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

/// Where and what a trial runs.
pub struct Trial<'a> {
    pub space_id: &'a str,
    pub dir: &'a str,
    pub file: &'a str,
    pub trigger_context: Option<&'a str>,
    /// The `gh` program of the pane.
    pub gh: &'a str,
    pub trials_root: &'a Path,
}

pub fn trial<R: Runner>(
    client: &Client<R>,
    backend: &dyn TerminalBackend,
    repo: &Repo,
    trial: &Trial,
) -> Result<Outcome, String> {
    if trial.space_id.contains("::") {
        return Err("only a space on this machine tries a workflow".into());
    }
    let name = workflow_name(trial.file)?;
    let path = workflows_dir(trial.dir).join(trial.file);
    if !path.is_file() {
        return Err(format!("{}: no such workflow", path.display()));
    }
    // The pane would only show the hint of `gh`; ask first.
    let version = ["aw", "version"].map(str::to_owned);
    if let Err(e) = client.read(&repo.host, &version) {
        return if missing_extension(&e) {
            Ok(Outcome::ExtensionMissing)
        } else {
            Err(message(e))
        };
    }
    let result_dir = trial_dir(trial.trials_root)?;
    let mut argv = vec![trial.gh.to_owned()];
    argv.extend(gh_aw::trial_argv(
        &path.to_string_lossy(),
        repo,
        trial.trigger_context,
    ));
    let mut env = BTreeMap::new();
    if !is_github_com(&repo.host) {
        env.insert("GH_HOST".to_owned(), repo.host.clone());
    }
    let cwd = result_dir.to_string_lossy().into_owned();
    let terminal_id = backend
        .create_program_terminal_env(trial.space_id, &cwd, &format!("trial {name}"), &argv, env)?
        .ok_or("the backend did not report the new pane")?;
    Ok(Outcome::Trial {
        terminal_id,
        result_dir: cwd,
    })
}

/// The newest result file a trial wrote below `dir`, which has to be a directory of
/// `trials_root`.
pub fn result_file(trials_root: &Path, dir: &str) -> Result<Option<String>, String> {
    let canonical = |p: &Path| {
        p.canonicalize()
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    let dir = Path::new(dir);
    if canonical(dir)?.parent() != Some(canonical(trials_root)?.as_path()) {
        return Err(format!("{}: not a trial directory", dir.display()));
    }
    let Ok(entries) = std::fs::read_dir(dir.join("trials")) else {
        return Ok(None);
    };
    Ok(entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path().to_string_lossy().into_owned()))
}

pub fn cancel<R: Runner>(client: &Client<R>, repo: &Repo, run_id: u64) -> Result<(), String> {
    client
        .mutate(repo, &gh_aw::cancel_argv(run_id, repo))
        .map(drop)
        .map_err(message)
}

fn trials_root() -> Result<PathBuf, String> {
    poimen_client::protocol::files::state_file_path()
        .parent()
        .map(|p| p.join("gh-aw-trials"))
        .ok_or_else(|| "poimen has no state directory".to_owned())
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

/// The repository of `dir` for the confirmation; with `trial` also the trial host repository.
/// Read-only.
#[tauri::command]
pub async fn gh_aw_cloud_info(
    client: State<'_, GithubClient>,
    dir: String,
    trial: bool,
) -> Result<Info, String> {
    let client = client.inner().clone();
    blocking(move || info(&client, &repo_of(&dir)?, trial)).await
}

/// `gh aw run` of the workflow `file` of the repository of `dir`, after the confirmation.
#[tauri::command]
pub async fn gh_aw_cloud_run(
    client: State<'_, GithubClient>,
    dir: String,
    file: String,
    inputs: Option<BTreeMap<String, String>>,
) -> Result<Outcome, String> {
    let client = client.inner().clone();
    blocking(move || {
        run(
            &client,
            &repo_of(&dir)?,
            &dir,
            &file,
            &inputs.unwrap_or_default(),
        )
    })
    .await
}

/// `gh aw trial` of the workflow `file` in a new pane of the space, after the confirmation.
#[tauri::command]
pub async fn gh_aw_cloud_trial(
    backend: State<'_, Shared>,
    client: State<'_, GithubClient>,
    space_id: String,
    dir: String,
    file: String,
    trigger_context: Option<String>,
) -> Result<Outcome, String> {
    let client = client.inner().clone();
    crate::on_backend(backend.inner(), move |b| {
        let path = poimen_core::gui_path::child_path();
        let gh = poimen_core::gui_path::resolve_program("gh", &path)
            .ok_or("gh is not installed")?
            .to_string_lossy()
            .into_owned();
        let root = trials_root()?;
        trial(
            &client,
            b,
            &repo_of(&dir)?,
            &Trial {
                space_id: &space_id,
                dir: &dir,
                file: &file,
                trigger_context: trigger_context.as_deref(),
                gh: &gh,
                trials_root: &root,
            },
        )
    })
    .await
}

/// The result file of a finished trial; `None` when it wrote none.
#[tauri::command]
pub async fn gh_aw_cloud_result(dir: String) -> Result<Option<String>, String> {
    blocking(move || result_file(&trials_root()?, &dir)).await
}

/// `gh run cancel` of a run of the repository of `dir`, after the confirmation.
#[tauri::command]
pub async fn gh_aw_cloud_cancel(
    client: State<'_, GithubClient>,
    dir: String,
    run_id: u64,
) -> Result<(), String> {
    let client = client.inner().clone();
    blocking(move || cancel(&client, &repo_of(&dir)?, run_id)).await
}

#[cfg(test)]
#[path = "gh_aw_cloud_tests.rs"]
mod tests;
