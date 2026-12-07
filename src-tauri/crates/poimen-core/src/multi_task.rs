//! A multi-repo task (#1437, ADR 0029): a task folder `<tasksDir>/<task>` with one git worktree
//! per repository (`<task>/<repo>`), all on one branch, each from its own base. Each repository's
//! `setup` runs after its trust check, and the task record (`.poimen-task.json` in the folder)
//! lists the repositories, their worktrees and the branch. When one repository fails, every
//! worktree and branch this call created and the folder are removed, and the error names the
//! repository. Existing branches and worktrees of a repository are never modified.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::project::{OUTPUT_CAP, ProcessRunner, RunResult, setup_of, shell_argv};
use crate::trust::{Gate, Sources, gate};
use crate::worktree::{git, git_ok, main_worktree, parse_worktrees};

/// The task record in the task folder; the space store of `poimen-server` holds the same list
/// once a space is created on the folder (ADR 0029) and is authoritative when both exist.
pub const TASK_FILE: &str = ".poimen-task.json";
/// The name of the default `tasksDir` beside the repositories of `reposDir`.
pub const DEFAULT_TASKS_DIR_NAME: &str = ".poimen-tasks";
/// The longest a repository's `setup` may run.
pub const SETUP_TIMEOUT: Duration = Duration::from_secs(600);

/// One repository of a new task: `owner/repo` and the base its branch starts from (`None`: the
/// repository's default branch, `origin/HEAD` after a fetch).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSpec {
    pub owner: String,
    pub repo: String,
    #[serde(default)]
    pub base: Option<String>,
}

impl RepoSpec {
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }
}

/// A repository of a task as the record lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRepo {
    pub owner: String,
    pub repo: String,
    /// The worktree, `<folder>/<repo>` (or `<owner>-<repo>` when two repositories share a name).
    pub path: String,
    pub branch: String,
    /// The base the branch started from; for an existing branch, the base that was asked for.
    /// Optional on read: the space's `repos` field may lack it.
    #[serde(default)]
    pub base: String,
}

/// The task record: written to [`TASK_FILE`] and returned to the caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRecord {
    pub name: String,
    /// The task folder, the working directory of the task's space.
    pub folder: String,
    pub branch: String,
    pub repos: Vec<TaskRepo>,
}

/// What happened to the `setup` of one repository: `none` (the project file has none),
/// `untrusted` (it has one, the project file is not trusted: nothing ran) or `ran`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupReport {
    pub repo: String,
    pub plan: &'static str,
    pub result: Option<RunResult>,
}

/// A created task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    pub record: TaskRecord,
    pub setups: Vec<SetupReport>,
}

/// Why no task was created; `repo` names the repository that failed (`None`: the task itself).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskError {
    pub repo: Option<String>,
    pub message: String,
}

impl TaskError {
    fn task(message: impl Into<String>) -> Self {
        Self {
            repo: None,
            message: message.into(),
        }
    }

    fn repo(spec: &RepoSpec, message: impl Into<String>) -> Self {
        Self {
            repo: Some(spec.full_name()),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for TaskError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.repo {
            Some(repo) => write!(f, "{repo}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

/// `tasksDir` of the user config `config` with a leading `~` replaced by `home`; without one,
/// [`DEFAULT_TASKS_DIR_NAME`] in the directory of `reposDir` before its first placeholder
/// (`~/Source/{owner}/{repo}` gives `~/Source/.poimen-tasks`). The result must be absolute.
pub fn tasks_dir(config: &Value, home: Option<&Path>) -> Result<PathBuf, String> {
    let configured = config
        .get("tasksDir")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let template = match configured {
        Some(dir) => dir.to_owned(),
        None => {
            let repos = crate::repos::repos_dir(config);
            let prefix = repos.split('{').next().unwrap_or_default();
            let parent = prefix.trim_end_matches(['/', '\\']);
            let parent = if prefix.ends_with(['/', '\\']) || prefix == repos {
                parent.to_owned()
            } else {
                // `~/Source/repo-{repo}`: the placeholder is inside the last segment.
                Path::new(parent)
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            format!("{parent}/{DEFAULT_TASKS_DIR_NAME}")
        }
    };
    let path = if template == "~" {
        home.ok_or("tasksDir starts with ~ and there is no home")?
            .to_path_buf()
    } else if let Some(rest) = template
        .strip_prefix("~/")
        .or_else(|| template.strip_prefix("~\\"))
    {
        home.ok_or("tasksDir starts with ~ and there is no home")?
            .join(rest)
    } else {
        PathBuf::from(&template)
    };
    if !path.is_absolute() {
        return Err(format!(
            "tasksDir {template:?} must be an absolute path or start with ~"
        ));
    }
    Ok(path.components().collect())
}

/// [`tasks_dir`] of `~/.config/poimen/config.json` under `home`; a missing or invalid file gives
/// the default.
pub fn user_tasks_dir(home: Option<&Path>) -> Result<PathBuf, String> {
    let config = home
        .and_then(|h| std::fs::read_to_string(crate::settings::config_path(h)).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .unwrap_or(Value::Null);
    tasks_dir(&config, home)
}

/// The task name as a directory name: letters, digits, `.`, `_` and `-`, anything else one `-`.
pub fn folder_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_alphanumeric() || matches!(c, '.' | '_' | '-') {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches(['-', '.']).to_owned();
    let out = if out.is_empty() { "task".into() } else { out };
    crate::worktree_names::dir_name(out, cfg!(windows))
}

/// A worktree this call created, for the rollback.
struct Made {
    root: PathBuf,
    path: PathBuf,
    /// The branch was created by this call (and so is deleted again).
    branch_created: bool,
}

/// Creates the task `name` in `tasks_dir`: the folder, one worktree per repository of `repos`
/// (each with the path of its clone) on `branch`, the setups and the record. `trusted` is
/// `trustedProjects` of the user config; a setup runs only when the project file of the new
/// worktree is trusted at the worktree or at the clone.
pub fn create(
    tasks_dir: &Path,
    name: &str,
    branch: &str,
    repos: &[(RepoSpec, PathBuf)],
    trusted: &BTreeMap<String, String>,
    runner: &dyn ProcessRunner,
) -> Result<Created, TaskError> {
    let name = name.trim();
    let branch = branch.trim();
    if name.is_empty() {
        return Err(TaskError::task("the task has no name"));
    }
    if repos.is_empty() {
        return Err(TaskError::task("the task has no repository"));
    }
    let mut seen = std::collections::HashSet::new();
    for (spec, _) in repos {
        if !seen.insert(spec.full_name().to_lowercase()) {
            return Err(TaskError::repo(spec, "the repository is listed twice"));
        }
    }
    let dirs = repo_dirs(repos);
    std::fs::create_dir_all(tasks_dir)
        .map_err(|e| TaskError::task(format!("{} cannot be created: {e}", tasks_dir.display())))?;
    let folder = unique_folder(tasks_dir, &folder_name(name))?;

    let mut made: Vec<Made> = Vec::new();
    let mut setups = Vec::new();
    let mut listed = Vec::new();
    let result: Result<TaskRecord, TaskError> = (|| {
        for ((spec, clone), dir) in repos.iter().zip(&dirs) {
            let path = folder.join(dir);
            let (entry, setup) =
                add_repo(spec, clone, branch, &path, name, trusted, runner, &mut made)
                    .map_err(|m| TaskError::repo(spec, m))?;
            listed.push(entry);
            setups.push(setup);
        }
        let record = TaskRecord {
            name: name.to_owned(),
            folder: folder.to_string_lossy().into_owned(),
            branch: branch.to_owned(),
            repos: listed.clone(),
        };
        let text =
            serde_json::to_string_pretty(&record).map_err(|e| TaskError::task(e.to_string()))?;
        std::fs::write(folder.join(TASK_FILE), text + "\n")
            .map_err(|e| TaskError::task(format!("the task record cannot be written: {e}")))?;
        Ok(record)
    })();
    match result {
        Ok(record) => Ok(Created { record, setups }),
        Err(mut err) => {
            let left = rollback(&made, &folder, branch);
            if !left.is_empty() {
                err.message = format!("{}; the rollback left: {}", err.message, left.join("; "));
            }
            Err(err)
        }
    }
}

/// The directory name of each repository in the folder: `<repo>`, or `<owner>-<repo>` when two
/// repositories have the same name.
fn repo_dirs(repos: &[(RepoSpec, PathBuf)]) -> Vec<String> {
    repos
        .iter()
        .map(|(spec, _)| {
            let shared = repos
                .iter()
                .filter(|(o, _)| o.repo.eq_ignore_ascii_case(&spec.repo))
                .count()
                > 1;
            let name = if shared {
                format!("{}-{}", spec.owner, spec.repo)
            } else {
                spec.repo.clone()
            };
            crate::worktree_names::dir_name(name, cfg!(windows))
        })
        .collect()
}

/// Creates `<tasks_dir>/<base>`, or `<base>-2`, `<base>-3`, … when it exists.
fn unique_folder(tasks_dir: &Path, base: &str) -> Result<PathBuf, TaskError> {
    for n in 1..1000 {
        let name = if n == 1 {
            base.to_owned()
        } else {
            format!("{base}-{n}")
        };
        let path = tasks_dir.join(name);
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(TaskError::task(format!(
                    "{} cannot be created: {e}",
                    path.display()
                )));
            }
        }
    }
    Err(TaskError::task(format!(
        "no free folder name for {base} in {}",
        tasks_dir.display()
    )))
}

/// Adds the worktree of one repository at `path` and runs its setup.
#[allow(clippy::too_many_arguments)]
fn add_repo(
    spec: &RepoSpec,
    clone: &Path,
    branch: &str,
    path: &Path,
    task: &str,
    trusted: &BTreeMap<String, String>,
    runner: &dyn ProcessRunner,
    made: &mut Vec<Made>,
) -> Result<(TaskRepo, SetupReport), String> {
    let root = main_worktree(clone)?;
    // `@{-1}` and the like pass `--branch` but name another branch.
    if branch.is_empty()
        || git(&root, &["check-ref-format", "--branch", branch])
            .ok()
            .as_deref()
            != Some(branch)
    {
        return Err(format!("{branch:?} is not a valid branch name"));
    }
    let listed = parse_worktrees(&git(&root, &["worktree", "list", "--porcelain"])?);
    if let Some((at, _)) = listed.iter().find(|(_, b)| b.as_deref() == Some(branch)) {
        return Err(format!(
            "the branch {branch} is already checked out at {at}"
        ));
    }
    let base = resolve_base(&root, spec.base.as_deref())?;
    let path_str = path.to_string_lossy().into_owned();
    let local = format!("refs/heads/{branch}");
    let exists = git_ok(&root, &["show-ref", "--verify", "--quiet", &local]);
    if exists {
        git(&root, &["worktree", "add", &path_str, branch])?;
    } else {
        // The new branch does not track its base.
        git(
            &root,
            &[
                "worktree",
                "add",
                "--no-track",
                "-b",
                branch,
                &path_str,
                &base,
            ],
        )?;
    }
    made.push(Made {
        root: root.clone(),
        path: path.to_path_buf(),
        branch_created: !exists,
    });
    let setup = run_setup(spec, clone, &root, path, branch, task, trusted, runner)?;
    let entry = TaskRepo {
        owner: spec.owner.clone(),
        repo: spec.repo.clone(),
        path: path_str,
        branch: branch.to_owned(),
        base,
    };
    Ok((entry, setup))
}

/// The commit a new branch starts from: `base` when it is a commit of the repository, else the
/// default branch of `origin` after a fetch; a repository without `origin` uses its checked-out
/// branch.
fn resolve_base(root: &Path, base: Option<&str>) -> Result<String, String> {
    if let Some(base) = base.map(str::trim).filter(|b| !b.is_empty()) {
        let commit = format!("{base}^{{commit}}");
        if base.starts_with('-') || !git_ok(root, &["rev-parse", "--verify", "--quiet", &commit]) {
            return Err(format!(
                "the base {base:?} is not a commit of this repository"
            ));
        }
        return Ok(base.to_owned());
    }
    if git_ok(root, &["remote", "get-url", "origin"]) {
        git(root, &["fetch", "origin"])?;
        let head = git(
            root,
            &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
        )
        .map_err(|_| {
            "origin has no default branch (refs/remotes/origin/HEAD); give a base".to_owned()
        })?;
        return Ok(head);
    }
    git(root, &["symbolic-ref", "--short", "HEAD"])
        .map_err(|_| "the repository has no origin and no checked-out branch; give a base".into())
}

/// Runs the `setup` of the project file in the new worktree `path` when it is trusted (at the
/// worktree or at the clone, for the same content); a failed setup is an error. The clone is
/// looked up as the caller named it (`clone`, the path the app trusts) and as git prints it
/// (`root`: forward slashes on Windows, symlinks resolved), so either key matches.
#[allow(clippy::too_many_arguments)]
fn run_setup(
    spec: &RepoSpec,
    clone: &Path,
    root: &Path,
    path: &Path,
    branch: &str,
    task: &str,
    trusted: &BTreeMap<String, String>,
    runner: &dyn ProcessRunner,
) -> Result<SetupReport, String> {
    let report = |plan, result| SetupReport {
        repo: spec.full_name(),
        plan,
        result,
    };
    let path_str = path.to_string_lossy().into_owned();
    let root_str = root.to_string_lossy().into_owned();
    let sources = Sources::read(&path_str);
    let Some(command) = setup_of(sources.refs().0) else {
        return Ok(report("none", None));
    };
    let at = |root: String| Sources {
        root,
        ..sources.clone()
    };
    let candidates = [
        sources.clone(),
        at(clone.to_string_lossy().into_owned()),
        at(root_str.clone()),
    ];
    let allowed = candidates
        .iter()
        .any(|s| matches!(gate(s, trusted, None), Gate::Run { .. }));
    if !allowed {
        return Ok(report("untrusted", None));
    }
    let has_pwsh =
        crate::gui_path::resolve_program("pwsh", &crate::gui_path::child_path()).is_some();
    let argv = shell_argv(
        crate::project::platform(),
        std::env::var("SHELL").ok().as_deref(),
        has_pwsh,
        &command,
    );
    let mut env = crate::project::workspace_env(&root_str, &path_str, task);
    env.insert("POIMEN_BRANCH".to_owned(), branch.to_owned());
    let result = runner.run(&argv, path, &env, SETUP_TIMEOUT, OUTPUT_CAP)?;
    if !result.success() {
        let head = match (result.timed_out, result.exit_code) {
            (true, _) => "the setup command timed out".to_owned(),
            (false, Some(c)) => format!("the setup command failed (exit {c})"),
            (false, None) => "the setup command was killed".to_owned(),
        };
        return Err(if result.output.trim().is_empty() {
            head
        } else {
            format!("{head}\n{}", result.output.trim_end())
        });
    }
    Ok(report("ran", Some(result)))
}

/// Removes what this call made, newest first: each worktree (forced: it is new), each branch it
/// created, then the folder. Returns what could not be removed.
fn rollback(made: &[Made], folder: &Path, branch: &str) -> Vec<String> {
    let mut left = Vec::new();
    for m in made.iter().rev() {
        let path = m.path.to_string_lossy();
        if let Err(e) = git(&m.root, &["worktree", "remove", "--force", &path]) {
            left.push(format!("the worktree {path} ({e})"));
            continue;
        }
        if m.branch_created
            && let Err(e) = git(&m.root, &["branch", "-D", branch])
        {
            left.push(format!("the branch {branch} of {} ({e})", m.root.display()));
        }
    }
    if let Err(e) = std::fs::remove_dir_all(folder) {
        left.push(format!("the folder {} ({e})", folder.display()));
    }
    left
}

#[cfg(test)]
#[path = "multi_task_tests.rs"]
mod tests;
