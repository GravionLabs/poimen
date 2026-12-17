//! The runs of gh-aw workflows on GitHub Actions (ADR 0038, "Cloud runs"): the run list per
//! `.lock.yml` workflow through `gh api`, the detail of a finished run once with `gh aw audit`.
//! Read-only; nothing is written to GitHub or to `run.events`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::github::{Client, GhError, Repo, Runner};

/// The runs read per page of a workflow's run list (GitHub's largest page).
const PAGE_SIZE: u32 = 100;
/// The pages read per workflow at most; a busy workflow keeps its newest runs of the history.
const MAX_PAGES: u32 = 5;
/// The runs of the last 30 days are read: the longest period the Runs view sums.
const HISTORY_SECS: i64 = 30 * 24 * 60 * 60;
/// The finished runs audited per poll: one `gh aw audit` downloads the artifacts of its run.
pub const AUDITS_PER_POLL: usize = 3;
/// A run whose audit keeps failing is not asked again after this many tries.
const AUDIT_ATTEMPTS: u8 = 3;
/// The workflows directory of a repository.
const WORKFLOWS: &str = ".github/workflows";

/// The names of the gh-aw workflows of the repository at `root`: `<name>.md` with a compiled
/// `<name>.lock.yml` next to it.
pub fn workflows(root: &Path) -> Vec<String> {
    let dir = root.join(WORKFLOWS);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|file| file.strip_suffix(".md").map(str::to_owned))
        // The name goes into an API path.
        .filter(|name| {
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        })
        .filter(|name| dir.join(format!("{name}.lock.yml")).is_file())
        .collect();
    names.sort();
    names
}

/// A gh-aw workflow and the engine its `.md` names (read by the caller).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workflow {
    pub name: String,
    pub engine: Option<String>,
}

/// A repository with a space and its gh-aw workflows.
#[derive(Debug, Clone)]
pub struct Target {
    pub repo: Repo,
    /// The directory of the space the repository was found in.
    pub root: String,
    pub workflows: Vec<Workflow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    Queued,
    Running,
    Success,
    Failure,
    Cancelled,
    Skipped,
    /// Any other conclusion, e.g. `action_required` or `neutral`.
    Other,
}

impl RunState {
    fn of(status: &str, conclusion: Option<&str>) -> Self {
        match (status, conclusion) {
            ("in_progress", _) => Self::Running,
            ("completed", Some("success")) => Self::Success,
            ("completed", Some("failure" | "timed_out" | "startup_failure")) => Self::Failure,
            ("completed", Some("cancelled")) => Self::Cancelled,
            ("completed", Some("skipped")) => Self::Skipped,
            ("completed", _) => Self::Other,
            _ => Self::Queued,
        }
    }

    fn finished(self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }
}

/// What a safe output created on GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedItem {
    /// The safe output type, e.g. `create_issue`.
    pub kind: String,
    pub url: String,
    pub number: Option<u64>,
}

/// The audit of a finished run.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunDetail {
    pub tokens: Option<u64>,
    /// GitHub's AI credits, the cost unit gh-aw reports.
    pub ai_credits: Option<f64>,
    pub created: Vec<CreatedItem>,
    /// A staged run writes nothing; `preview` holds what it would have written.
    pub staged: bool,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudRun {
    pub id: u64,
    pub attempt: u64,
    pub workflow: String,
    pub engine: Option<String>,
    /// The event that started it, e.g. `schedule` or `issue_comment`.
    pub event: String,
    pub actor: String,
    pub state: RunState,
    /// RFC 3339.
    pub started_at: String,
    /// Of a finished run.
    pub duration_secs: Option<u64>,
    pub url: String,
    pub detail: Option<RunDetail>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudRepo {
    /// `host/owner/name`.
    pub key: String,
    /// `owner/name`.
    pub name: String,
    pub root: String,
    pub runs: Vec<CloudRun>,
    pub error: Option<GhError>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudRuns {
    pub repos: Vec<CloudRepo>,
    /// `gh aw` is not installed, so finished runs have no detail.
    pub extension_missing: bool,
}

#[derive(Deserialize)]
struct RunList {
    workflow_runs: Vec<ApiRun>,
}

#[derive(Deserialize)]
struct ApiRun {
    id: u64,
    #[serde(default)]
    run_attempt: u64,
    #[serde(default)]
    event: String,
    #[serde(default)]
    status: Option<String>,
    conclusion: Option<String>,
    run_started_at: Option<String>,
    created_at: Option<String>,
    updated_at: Option<String>,
    html_url: String,
    actor: Option<ApiUser>,
    triggering_actor: Option<ApiUser>,
}

#[derive(Deserialize)]
struct ApiUser {
    login: String,
}

fn seconds_between(from: &str, to: &str) -> Option<u64> {
    let from: jiff::Timestamp = from.parse().ok()?;
    let to: jiff::Timestamp = to.parse().ok()?;
    u64::try_from(to.as_second() - from.as_second()).ok()
}

/// The runs of the answer of `.../actions/workflows/<file>/runs`.
pub fn parse_runs(json: &str, workflow: &Workflow) -> Result<Vec<CloudRun>, GhError> {
    let list: RunList = serde_json::from_str(json).map_err(|e| GhError::Other {
        message: format!("unexpected answer: {e}"),
    })?;
    Ok(list
        .workflow_runs
        .into_iter()
        .map(|run| {
            let state = RunState::of(
                run.status.as_deref().unwrap_or_default(),
                run.conclusion.as_deref(),
            );
            let started_at = run.run_started_at.or(run.created_at).unwrap_or_default();
            let duration_secs = run
                .updated_at
                .filter(|_| state.finished())
                .and_then(|end| seconds_between(&started_at, &end));
            CloudRun {
                id: run.id,
                attempt: run.run_attempt,
                workflow: workflow.name.clone(),
                engine: workflow.engine.clone(),
                event: run.event,
                actor: run
                    .triggering_actor
                    .or(run.actor)
                    .map(|u| u.login)
                    .unwrap_or_default(),
                state,
                started_at,
                duration_secs,
                url: run.html_url,
                detail: None,
            }
        })
        .collect())
}

/// The runs of one workflow started since the Unix second `since`, newest first; a workflow GitHub
/// does not know yet has none. Pages are read while a page is full and holds no older run.
fn list_runs<R: Runner>(
    client: &Client<R>,
    repo: &Repo,
    workflow: &Workflow,
    since: i64,
) -> Result<Vec<CloudRun>, GhError> {
    let mut runs = Vec::new();
    for page in 1..=MAX_PAGES {
        let path = format!(
            "repos/{}/{}/actions/workflows/{}.lock.yml/runs?per_page={PAGE_SIZE}&page={page}",
            repo.owner, repo.name, workflow.name
        );
        let read = match client.rest(&repo.host, &path) {
            Ok(json) => parse_runs(&json, workflow)?,
            Err(GhError::NotFound) if page == 1 => return Ok(Vec::new()),
            Err(GhError::NotFound) => break,
            Err(e) => return Err(e),
        };
        let full = read.len() == PAGE_SIZE as usize;
        let mut older = false;
        for run in read {
            if started_before(&run.started_at, since) {
                older = true;
            } else {
                runs.push(run);
            }
        }
        if !full || older {
            break;
        }
    }
    Ok(runs)
}

/// Whether a run started before the Unix second `since`; a run without a valid start is kept.
fn started_before(started_at: &str, since: i64) -> bool {
    started_at
        .parse::<jiff::Timestamp>()
        .is_ok_and(|t| t.as_second() < since)
}

/// The text a staged run would have written, from its `agent_output.json`.
fn preview_of(output: &Value) -> Option<String> {
    let items = output.get("items")?.as_array()?;
    let text: Vec<String> = items
        .iter()
        .map(|item| {
            let field = |key: &str| item.get(key).and_then(Value::as_str);
            let mut out = field("type").unwrap_or("item").replace('_', " ");
            if let Some(title) = field("title") {
                out.push_str(": ");
                out.push_str(title);
            }
            if let Some(body) = field("body").or_else(|| field("message")) {
                out.push('\n');
                out.push_str(body);
            }
            out
        })
        .collect();
    (!text.is_empty()).then(|| text.join("\n\n"))
}

/// A JSON file the audit downloaded; only below `dir`, whatever the answer says.
fn downloaded(dir: &Path, logs: &Path, name: &str) -> Option<Value> {
    let path = logs.join(name).canonicalize().ok()?;
    if !path.starts_with(dir.canonicalize().ok()?) {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The detail of the answer of `gh aw audit --json`, whose downloads are below `dir`.
pub fn parse_audit(json: &str, dir: &Path) -> Option<RunDetail> {
    let audit: Value = serde_json::from_str(json).ok()?;
    let metrics = audit.get("metrics")?;
    let created = audit
        .get("created_items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(CreatedItem {
                        kind: item.get("type")?.as_str()?.to_owned(),
                        url: item.get("url")?.as_str()?.to_owned(),
                        number: item.get("number").and_then(Value::as_u64),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let logs = audit
        .pointer("/overview/logs_path")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    let file = |name: &str| downloaded(dir, logs.as_deref()?, name);
    let staged = file("aw_info.json")
        .and_then(|info| info.get("staged")?.as_bool())
        .unwrap_or(false);
    Some(RunDetail {
        tokens: metrics.get("token_usage").and_then(Value::as_u64),
        ai_credits: metrics.get("aic").and_then(Value::as_f64),
        created,
        staged,
        preview: staged
            .then(|| file("agent_output.json"))
            .flatten()
            .and_then(|output| preview_of(&output)),
    })
}

/// `gh` says so when the `aw` extension is not installed (older and newer `gh`).
pub fn is_extension_missing(text: &str) -> bool {
    text.contains("unknown command \"aw\"")
        || text.contains("available as an official extension")
        || text.contains("gh extension install github/gh-aw")
}

enum Audit {
    Done(RunDetail),
    Missing,
    Failed,
}

/// The details of finished runs, read once per run attempt and kept on disk below `dir`.
pub struct Details {
    dir: PathBuf,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    read: HashMap<String, RunDetail>,
    failed: HashMap<String, u8>,
}

impl Details {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            state: Mutex::default(),
        }
    }

    fn key(repo: &Repo, run: &CloudRun) -> String {
        format!(
            "{}-{}-{}-{}-{}",
            repo.host, repo.owner, repo.name, run.id, run.attempt
        )
        .to_lowercase()
    }

    fn file(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.json"))
    }

    fn cached(&self, key: &str) -> Option<RunDetail> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(detail) = state.read.get(key) {
            return Some(detail.clone());
        }
        let text = std::fs::read_to_string(self.file(key)).ok()?;
        let detail: RunDetail = serde_json::from_str(&text).ok()?;
        state.read.insert(key.to_owned(), detail.clone());
        Some(detail)
    }

    fn given_up(&self, key: &str) -> bool {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.failed.get(key).is_some_and(|n| *n >= AUDIT_ATTEMPTS)
    }

    fn store(&self, key: &str, detail: &RunDetail) {
        // A cache that cannot be written only reads the run again after a restart.
        if std::fs::create_dir_all(&self.dir).is_ok()
            && let Ok(text) = serde_json::to_string(detail)
        {
            let _ = std::fs::write(self.file(key), text);
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.read.insert(key.to_owned(), detail.clone());
    }

    fn audit<R: Runner>(
        &self,
        client: &Client<R>,
        repo: &Repo,
        run: &CloudRun,
        key: &str,
    ) -> Audit {
        // The URL names host and repository, so the working directory does not matter.
        let out = self.dir.join("downloads").join(key);
        let argv: Vec<String> = [
            "aw",
            "audit",
            &run.url,
            "--json",
            "-o",
            &out.to_string_lossy(),
        ]
        .map(str::to_owned)
        .to_vec();
        let result = match client.read(&repo.host, &argv) {
            Ok(text) => match parse_audit(&text, &out) {
                Some(detail) => Audit::Done(detail),
                None if is_extension_missing(&text) => Audit::Missing,
                None => Audit::Failed,
            },
            Err(GhError::Other { message }) if is_extension_missing(&message) => Audit::Missing,
            Err(_) => Audit::Failed,
        };
        let _ = std::fs::remove_dir_all(&out);
        match &result {
            Audit::Done(detail) => self.store(key, detail),
            Audit::Failed => {
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                *state.failed.entry(key.to_owned()).or_default() += 1;
            }
            Audit::Missing => {}
        }
        result
    }
}

/// Lists the runs of `targets` of the last [`HISTORY_SECS`] before `now` (since the Unix epoch) and
/// fills in the details of finished ones, at most [`AUDITS_PER_POLL`] new audits, the newest first.
pub fn poll<R: Runner>(
    client: &Client<R>,
    details: &Details,
    targets: &[Target],
    now: Duration,
) -> CloudRuns {
    let since = i64::try_from(now.as_secs()).unwrap_or(i64::MAX) - HISTORY_SECS;
    let mut out = CloudRuns::default();
    for target in targets {
        let repo = &target.repo;
        let mut entry = CloudRepo {
            key: format!("{}/{}/{}", repo.host, repo.owner, repo.name),
            name: format!("{}/{}", repo.owner, repo.name),
            root: target.root.clone(),
            runs: Vec::new(),
            error: None,
        };
        for workflow in &target.workflows {
            match list_runs(client, repo, workflow, since) {
                Ok(runs) => entry.runs.extend(runs),
                Err(e) => {
                    // The other workflows would fail the same way and cost rate limit.
                    entry.error = Some(e);
                    break;
                }
            }
        }
        entry.runs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        out.repos.push(entry);
    }

    // A skipped run had no agent: there is nothing to audit.
    let mut pending: Vec<(&Repo, &mut CloudRun)> = Vec::new();
    for (entry, target) in out.repos.iter_mut().zip(targets) {
        for run in &mut entry.runs {
            if !run.state.finished() || run.state == RunState::Skipped {
                continue;
            }
            let key = Details::key(&target.repo, run);
            run.detail = details.cached(&key);
            if run.detail.is_none() && !details.given_up(&key) {
                pending.push((&target.repo, run));
            }
        }
    }
    pending.sort_by(|a, b| b.1.started_at.cmp(&a.1.started_at));
    for (repo, run) in pending.into_iter().take(AUDITS_PER_POLL) {
        let key = Details::key(repo, run);
        match details.audit(client, repo, run, &key) {
            Audit::Done(detail) => run.detail = Some(detail),
            Audit::Missing => {
                out.extension_missing = true;
                break;
            }
            Audit::Failed => {}
        }
    }
    out
}

#[cfg(test)]
#[path = "gh_aw_runs_tests.rs"]
mod tests;
