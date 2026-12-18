//! The preview and the apply of the safe outputs of a local gh-aw run (#2111, ADR 0038).
//! `poimen-server` holds the items (#1889); this reads them from there, never from the frontend,
//! and applies one item the user approved with `gh` under the user's login. Every body goes to
//! `gh api` as JSON on stdin, never through argv. A `create_pull_request` builds its commit in a
//! private index, so the checkout of the run is not touched, and is refused when its diff changes
//! `.github/workflows/` (gh-aw's protected files), before anything is written.

use crate::changes_git::run_git_env;
use poimen_client::ClientError;
use poimen_core::gh_aw::LOCAL_RUN;
use poimen_core::github::{Output, Runner, SystemRunner};
use poimen_core::trust::sha256_hex;
use poimen_protocol::{
    ErrorCode, SafeOutputItem, SafeOutputKind, SafeOutputResolve, SafeOutputRun, SafeOutputsList,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::io;
use std::path::Path;
use std::time::Duration;
use tauri::State;

/// Why a pull request that changes `.github/workflows/` is not opened.
pub const PROTECTED: &str =
    "refused: the changes touch .github/workflows/, which a safe output may not change";

/// Longest a git step of a pull request may take; a push to a slow remote included.
const GIT_TIMEOUT: Duration = Duration::from_secs(120);

/// The run may have written hooks or a hook manager's configuration into the checkout: no git step
/// of an apply runs any.
const NO_HOOKS: [&str; 4] = [
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.hooksPath=/dev/null",
];

/// What the preview of a run shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub run: String,
    pub workflow: String,
    pub repository: Option<String>,
    pub number: Option<u64>,
    /// What a local run does not have: [`LOCAL_RUN`].
    pub notice: String,
    /// The outputs of the workflow poimen does not apply.
    pub unsupported: Vec<String>,
    /// Not approved within 7 days: nothing of it can be applied.
    pub expired: bool,
    /// The items neither applied nor dropped.
    pub items: Vec<PreviewItem>,
}

/// One item and, when it would be refused at apply, why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewItem {
    #[serde(flatten)]
    pub item: SafeOutputItem,
    pub refused: Option<String>,
}

/// What an applied item became.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    /// The issue, comment or pull request on GitHub.
    pub url: String,
    /// A later step that failed after the write (the labels of an opened pull request).
    pub note: Option<String>,
}

pub fn preview(run: SafeOutputRun) -> Preview {
    let items = run
        .items
        .into_iter()
        .filter(|item| !item.done)
        .map(|item| PreviewItem {
            refused: checked(&item).err(),
            item,
        })
        .collect();
    Preview {
        run: run.run,
        workflow: run.workflow,
        repository: run.repository,
        number: run.number,
        notice: LOCAL_RUN.to_owned(),
        unsupported: run.unsupported,
        expired: run.expired,
        items,
    }
}

/// `owner/name` with only the characters GitHub allows, so it is safe in an API path.
fn valid_repository(repository: &str) -> bool {
    let valid = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    repository
        .split_once('/')
        .is_some_and(|(owner, name)| valid(owner) && valid(name))
}

/// A path gh-aw protects: `.github` itself (a link put in its place) and `.github/workflows/`.
fn protected(path: &str) -> bool {
    let path = path.trim_matches('"').to_ascii_lowercase();
    path == ".github" || path == ".github/workflows" || path.starts_with(".github/workflows/")
}

/// Whether a line of `diff` that names a file (`diff --git`, `---`, `+++`, a rename or copy)
/// names `.github/workflows`. Deliberately coarse: a content line that looks like one refuses the
/// diff too, and the tree that would be pushed is checked again ([`push_branch`]).
fn diff_touches_protected(diff: &str) -> bool {
    const NAMING: [&str; 5] = ["diff --git ", "--- ", "+++ ", "rename ", "copy "];
    diff.lines().any(|line| {
        NAMING.iter().any(|p| line.starts_with(p))
            && line.to_ascii_lowercase().contains(".github/workflows")
    })
}

/// The repository an item writes to, or why it is not applied.
fn checked(item: &SafeOutputItem) -> Result<&str, String> {
    let repository = item
        .repository
        .as_deref()
        .ok_or("the run's directory has no GitHub repository")?;
    if !valid_repository(repository) {
        return Err(format!("{repository:?} is not a GitHub repository"));
    }
    match item.kind {
        SafeOutputKind::AddComment | SafeOutputKind::AddLabels if item.number.is_none() => {
            Err("no issue or pull request to write to".into())
        }
        SafeOutputKind::CreateIssue | SafeOutputKind::CreatePullRequest
            if item.title.as_deref().is_none_or(|t| t.trim().is_empty()) =>
        {
            Err("the title is empty".into())
        }
        SafeOutputKind::CreatePullRequest => match item.diff.as_deref() {
            None | Some("") => Err("the run's directory had no changes".into()),
            Some(diff) if diff_touches_protected(diff) => Err(PROTECTED.into()),
            Some(_) => Ok(repository),
        },
        _ => Ok(repository),
    }
}

fn gh_error(e: io::Error) -> String {
    if e.kind() == io::ErrorKind::NotFound {
        "gh is not installed".into()
    } else {
        format!("gh: {e}")
    }
}

fn answer(out: Output) -> Result<Value, String> {
    if out.code != Some(0) {
        let reason = if out.stderr.trim().is_empty() {
            out.stdout.trim()
        } else {
            out.stderr.trim()
        };
        return Err(format!("gh: {reason}"));
    }
    serde_json::from_str(&out.stdout).map_err(|e| format!("gh answered no JSON: {e}"))
}

/// `gh api --method POST <path>` with `body` as JSON on stdin.
fn post<R: Runner>(gh: &R, path: &str, body: &Value) -> Result<Value, String> {
    let args = ["api", "--method", "POST", path, "--input", "-"].map(String::from);
    answer(gh.gh_input(&args, &body.to_string()).map_err(gh_error)?)
}

fn html_url(value: &Value) -> Result<String, String> {
    value["html_url"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "gh answered no html_url".into())
}

/// Applies the item `id` of `run`, which the user approved, from the checkout `dir`.
/// `origin_repository` maps a URL of `dir`'s `origin` to `owner/name`; a pull request is only
/// pushed when every push URL of `origin` is the item's repository.
pub fn apply<R: Runner>(
    gh: &R,
    run: &SafeOutputRun,
    id: u64,
    dir: &Path,
    origin_repository: &dyn Fn(&str) -> Option<String>,
) -> Result<Applied, String> {
    if run.expired {
        return Err("the preview expired: it was not approved within 7 days".into());
    }
    let item = run
        .items
        .iter()
        .find(|i| i.id == id)
        .ok_or_else(|| format!("the run {} has no item {id}", run.run))?;
    let repository = checked(item)?;
    let issues = format!("repos/{repository}/issues");
    let text = |v: &Option<String>| v.clone().unwrap_or_default();
    let applied = |url| Applied { url, note: None };
    match item.kind {
        SafeOutputKind::CreateIssue => {
            let body = json!({"title": text(&item.title), "body": text(&item.body), "labels": item.labels});
            html_url(&post(gh, &issues, &body)?).map(applied)
        }
        SafeOutputKind::AddComment => {
            let number = item.number.unwrap_or_default();
            let body = json!({"body": text(&item.body)});
            html_url(&post(gh, &format!("{issues}/{number}/comments"), &body)?).map(applied)
        }
        SafeOutputKind::AddLabels => {
            let number = item.number.unwrap_or_default();
            post(
                gh,
                &format!("{issues}/{number}/labels"),
                &json!({"labels": item.labels}),
            )?;
            Ok(applied(format!(
                "https://github.com/{repository}/issues/{number}"
            )))
        }
        SafeOutputKind::CreatePullRequest => {
            pull_request(gh, run, item, repository, dir, origin_repository)
        }
    }
}

/// The branch of a pull request: the one the agent asked for, made safe, with a suffix of the run
/// and the item, so an existing branch (`main`) is never the one pushed to.
pub fn branch_name(asked: Option<&str>, run: &str, id: u64) -> String {
    let mut base = String::new();
    for c in asked.unwrap_or_default().chars() {
        let c = if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/') {
            c
        } else {
            '-'
        };
        // No `//`, `/-` or `--`-runs that git or a reader would stumble over.
        if !(matches!(c, '/' | '-') && base.ends_with(['/', '-'])) {
            base.push(c);
        }
    }
    let base: String = base.trim_matches(['/', '-']).chars().take(60).collect();
    let base = base.trim_end_matches(['/', '-']);
    let base = if base.is_empty() { "gh-aw" } else { base };
    let run = &sha256_hex(run.as_bytes())[..8];
    format!("{base}-{run}-{id}")
}

/// A local git step of `dir`: its standard output, or its error.
fn git(dir: &str, args: &[&str], env: &[(&str, &str)]) -> Result<String, String> {
    let out = crate::gui_path::command("git")
        .args(["-C", dir])
        .args(NO_HOOKS)
        .args(args)
        .envs(env.iter().copied())
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("git could not be started: {e}"))?;
    if !out.status.success() {
        let reason = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git {}: {}", args[0], reason.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// A git step that reaches `origin`: no prompts, a deadline.
fn git_remote(dir: &str, args: &[&str]) -> Result<String, String> {
    let args = [&NO_HOOKS[..], args].concat();
    run_git_env(dir, &args, GIT_TIMEOUT, "git step", &[])
}

/// Commits the item's diff on `HEAD` of `dir` in a private index and pushes it as the new branch
/// `branch` of `origin`; the checkout and its index stay as they are.
fn push_branch(dir: &str, item: &SafeOutputItem, branch: &str) -> Result<(), String> {
    let scratch = tempfile::Builder::new()
        .prefix("poimen-safe-output-")
        .tempdir()
        .map_err(|e| format!("a scratch directory: {e}"))?;
    let index = scratch.path().join("index");
    let patch = scratch.path().join("diff.patch");
    std::fs::write(&patch, item.diff.as_deref().unwrap_or_default())
        .map_err(|e| format!("the diff: {e}"))?;
    let index = index.to_string_lossy().into_owned();
    let env = [("GIT_INDEX_FILE", index.as_str())];
    let head = git(dir, &["rev-parse", "--verify", "HEAD^{commit}"], &[])?;
    git(dir, &["read-tree", &head], &env)?;
    let patch = patch.to_string_lossy();
    git(
        dir,
        &["apply", "--cached", "--whitespace=nowarn", &patch],
        &env,
    )
    .map_err(|e| format!("the diff does not apply to HEAD: {e}"))?;
    let tree = git(dir, &["write-tree"], &env)?;
    // The paths of the tree that is pushed, not of the diff text: the last word on what changes.
    let changed = git(
        dir,
        &[
            "diff-tree",
            "-r",
            "--name-only",
            "--no-renames",
            "-z",
            &head,
            &tree,
        ],
        &[],
    )?;
    if changed.split('\0').any(protected) {
        return Err(PROTECTED.into());
    }
    if changed.is_empty() {
        return Err("the diff changes nothing on HEAD".into());
    }
    let title = item.title.as_deref().unwrap_or_default().trim();
    let commit = git(dir, &["commit-tree", &tree, "-p", &head, "-m", title], &[])?;
    let full = format!("refs/heads/{branch}");
    if !git_remote(dir, &["ls-remote", "--heads", "origin", &full])?.is_empty() {
        return Err(format!("the branch {branch} exists on origin already"));
    }
    let refspec = format!("{commit}:{full}");
    let args = ["-c", "push.followTags=false", "push", "origin", &refspec];
    git_remote(dir, &args).map(|_| ())
}

fn pull_request<R: Runner>(
    gh: &R,
    run: &SafeOutputRun,
    item: &SafeOutputItem,
    repository: &str,
    dir: &Path,
    origin_repository: &dyn Fn(&str) -> Option<String>,
) -> Result<Applied, String> {
    let dir = dir.to_string_lossy();
    // The URLs `git push origin` writes to: a `pushurl` or `pushInsteadOf` of the checkout, which
    // the agent could set, wins over the fetch URL, and git expands both here.
    let urls = git(
        &dir,
        &["remote", "get-url", "--push", "--all", "origin"],
        &[],
    )
    .map_err(|e| format!("the checkout has no origin remote: {e}"))?;
    let urls: Vec<&str> = urls
        .lines()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .collect();
    if urls.is_empty()
        || urls
            .iter()
            .any(|url| origin_repository(url).as_deref() != Some(repository))
    {
        return Err(format!(
            "the origin of {dir} is not {repository}; the branch is only pushed there"
        ));
    }
    let info = answer(
        gh.gh(&["api".to_owned(), format!("repos/{repository}")])
            .map_err(gh_error)?,
    )?;
    let base = info["default_branch"]
        .as_str()
        .ok_or("gh answered no default branch")?
        .to_owned();
    let branch = branch_name(item.branch.as_deref(), &run.run, item.id);
    push_branch(&dir, item, &branch)?;
    let body = json!({
        "title": item.title.as_deref().unwrap_or_default().trim(),
        "body": item.body.clone().unwrap_or_default(),
        "head": branch,
        "base": base,
    });
    let opened = post(gh, &format!("repos/{repository}/pulls"), &body)
        .map_err(|e| format!("the branch {branch} was pushed, the pull request failed: {e}"))?;
    let url = html_url(&opened)?;
    let note = match (item.labels.is_empty(), opened["number"].as_u64()) {
        (true, _) => None,
        (false, Some(number)) => post(
            gh,
            &format!("repos/{repository}/issues/{number}/labels"),
            &json!({"labels": item.labels}),
        )
        .err()
        .map(|e| format!("the labels were not added: {e}")),
        (false, None) => Some("the labels were not added: gh answered no number".into()),
    };
    Ok(Applied { url, note })
}

/// The run `run` from `poimen-server`.
fn fetch(b: &dyn crate::backend::Backend, run: &str) -> Result<SafeOutputRun, String> {
    let client = b
        .agent_client()
        .ok_or("this backend has no poimen-server")?;
    let params = serde_json::to_value(SafeOutputsList {
        run: Some(run.to_owned()),
    })
    .map_err(|e| e.to_string())?;
    let value = client
        .request("scripts.safe_outputs_list", params)
        .map_err(|e| e.to_string())?;
    let runs: Vec<SafeOutputRun> = serde_json::from_value(value).map_err(|e| e.to_string())?;
    runs.into_iter()
        .next()
        .ok_or_else(|| format!("poimen-server has no run {run}"))
}

/// Marks the item in `poimen-server` applied or dropped, or opens it again. A server before #2200
/// has no such request and no triggered runs: nothing to mark there.
fn resolve(
    b: &dyn crate::backend::Backend,
    run: &str,
    item: u64,
    done: bool,
) -> Result<(), String> {
    let client = b
        .agent_client()
        .ok_or("this backend has no poimen-server")?;
    let params = serde_json::to_value(SafeOutputResolve {
        run: run.to_owned(),
        item,
        done,
    })
    .map_err(|e| e.to_string())?;
    match client.request("scripts.safe_output_resolve", params) {
        Ok(_) => Ok(()),
        Err(ClientError::Server {
            code: ErrorCode::UnknownMethod,
            ..
        }) => Ok(()),
        Err(ClientError::Server { message, .. }) => Err(message),
        Err(e) => Err(e.to_string()),
    }
}

/// Runs `write` for an item the server marks as taken first, so that no item is written twice and
/// none of an expired preview at all; a failed write opens it again.
pub fn claimed<T>(
    mark: &dyn Fn(bool) -> Result<(), String>,
    write: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    mark(true)?;
    write().inspect_err(|_| {
        // Best effort: the error of the write is the one to show.
        let _ = mark(false);
    })
}

/// Drops the item `item` of the run `run`: it is not written.
#[tauri::command]
pub async fn scripts_safe_output_drop(
    backend: State<'_, crate::Shared>,
    run: String,
    item: u64,
) -> Result<(), String> {
    crate::on_backend(backend.inner(), move |b| resolve(b, &run, item, true)).await
}

/// The preview of the local gh-aw run `run`: its items, why one would be refused, and what the
/// local run did not have.
#[tauri::command]
pub async fn scripts_safe_outputs_preview(
    backend: State<'_, crate::Shared>,
    run: String,
) -> Result<Preview, String> {
    crate::on_backend(backend.inner(), move |b| fetch(b, &run).map(preview)).await
}

/// Applies the item `item` of the run `run`, which the user approved in the preview; `dir` is the
/// directory the run ran in. The item is read from `poimen-server` again here.
#[tauri::command]
pub async fn scripts_safe_output_apply(
    backend: State<'_, crate::Shared>,
    run: String,
    item: u64,
    dir: String,
) -> Result<Applied, String> {
    crate::on_backend(backend.inner(), move |b| {
        let found = fetch(b, &run)?;
        let origin = |url: &str| {
            poimen_core::github_remote::parse_remote(url)
                .filter(|r| poimen_core::github::is_github_com(&r.host))
                .map(|r| format!("{}/{}", r.owner, r.name))
        };
        claimed(&|done| resolve(b, &run, item, done), || {
            apply(&SystemRunner, &found, item, Path::new(&dir), &origin)
        })
    })
    .await
}

#[cfg(test)]
#[path = "scripts_safe_outputs_tests.rs"]
mod tests;
