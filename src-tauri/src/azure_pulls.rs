//! Pull requests of Azure DevOps repositories through `az repos pr` (ADR 0030, #1001): the pull
//! request of a branch for the sidebar chip and the Changes view, mapped to the neutral
//! `BranchPull` of `github_branches.rs`, its checks from the policy evaluations, the creation
//! of a pull request and the completed ones for "Clean up merged tasks". Every call carries `--organization` and `--project`; no token, no
//! `az devops configure --defaults`, no login.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Mutex;

use poimen_core::azure_devops::{AzError, Client, Runner, argv};
use poimen_core::remote::{Remote, azure_repo_name, azure_url};
use poimen_core::worktree::MergedPr;
use serde_json::Value;

use crate::git;
use crate::github_branches::{BranchPull, skipped};
use crate::github_pulls::Checks;

/// The Azure DevOps repository of a directory's `origin`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub struct AzureRepo {
    pub organization: String,
    pub project: String,
    pub name: String,
}

impl AzureRepo {
    /// The repository of an `origin` URL; `None` for any other provider.
    pub fn from_url(url: &str) -> Option<Self> {
        let Remote::AzureDevOps {
            organization,
            project,
        } = poimen_core::remote::parse(url)?
        else {
            return None;
        };
        Some(Self {
            organization,
            project,
            name: azure_repo_name(url)?,
        })
    }

    /// The web URL of pull request `id`.
    pub fn pull_url(&self, id: u64) -> String {
        format!(
            "{}/pullrequest/{id}",
            azure_url(&self.organization, Some(&self.project), Some(&self.name))
        )
    }
}

/// The Azure DevOps repository of `dir`'s `origin`, if it is one.
pub fn repo_of(dir: &Path) -> Option<AzureRepo> {
    AzureRepo::from_url(&git::origin_url(dir.to_str()?)?)
}

/// What the user reads for an error: the cause and, where there is one, the command that fixes it.
pub fn error_text(error: &AzError) -> String {
    let cause = match error {
        AzError::AzMissing => "The Azure CLI (az) is not installed.",
        AzError::ExtensionMissing => {
            "The azure-devops extension of the Azure CLI is not installed."
        }
        AzError::NotLoggedIn => "The Azure CLI is not logged in to Azure DevOps.",
        AzError::Offline => "Azure DevOps cannot be reached; check the network.",
        AzError::NotFound => "The repository or pull request was not found on Azure DevOps.",
        AzError::Other { message } => return message.clone(),
    };
    match (error, error.fix()) {
        (AzError::AzMissing, Some(fix)) => format!("{cause} Install it: {fix}"),
        (_, Some(fix)) => format!("{cause} Run: {fix}"),
        (_, None) => cause.to_owned(),
    }
}

/// `az repos pr list` argv: every pull request (any status) with source branch `branch`.
pub fn list_argv(repo: &AzureRepo, branch: &str) -> Vec<String> {
    let source = format!("refs/heads/{branch}");
    argv(
        &[
            "repos",
            "pr",
            "list",
            "--repository",
            &repo.name,
            "--source-branch",
            &source,
            "--status",
            "all",
        ],
        &repo.organization,
        Some(&repo.project),
    )
}

/// `az repos pr list` argv: the newest 500 completed pull requests of the repository.
pub fn completed_argv(repo: &AzureRepo) -> Vec<String> {
    argv(
        &[
            "repos",
            "pr",
            "list",
            "--repository",
            &repo.name,
            "--status",
            "completed",
            "--top",
            "500",
        ],
        &repo.organization,
        Some(&repo.project),
    )
}

/// A completed pull request as a candidate of the cleanup; `None` for any other status, without
/// an id or source branch, and from a fork (its head branch is in another repository).
fn completed_pull(node: &Value) -> Option<MergedPr> {
    if node["status"].as_str() != Some("completed")
        || node.get("forkSource").is_some_and(|f| !f.is_null())
    {
        return None;
    }
    let branch = node["sourceRefName"]
        .as_str()?
        .strip_prefix("refs/heads/")?;
    let head = node["lastMergeSourceCommit"]["commitId"]
        .as_str()
        .filter(|c| c.len() == 40 && c.bytes().all(|b| b.is_ascii_hexdigit()));
    Some(MergedPr {
        branch: branch.to_owned(),
        number: node["pullRequestId"].as_u64()?,
        head: head.map(str::to_owned),
    })
}

/// The completed pull requests of `repo`, for "Clean up merged tasks".
pub fn completed<R: Runner>(
    client: &Client<R>,
    repo: &AzureRepo,
) -> Result<Vec<MergedPr>, AzError> {
    let answer = parse_json(&client.read(completed_argv(repo))?, "list")?;
    let list = answer.as_array().ok_or_else(|| AzError::Other {
        message: "unexpected output of az repos pr list: not a list".into(),
    })?;
    Ok(list.iter().filter_map(completed_pull).collect())
}

/// `az repos pr policy list` argv: the policy evaluations of pull request `id`.
pub fn policy_argv(repo: &AzureRepo, id: u64) -> Vec<String> {
    argv(
        &["repos", "pr", "policy", "list", "--id", &id.to_string()],
        &repo.organization,
        None,
    )
}

/// A branch name usable as a ref argument: not empty, no leading `-`, no whitespace or `..`.
fn valid_ref(name: &str) -> bool {
    crate::pull_request::valid_ref(name)
}

/// `az repos pr create` argv. Title and description are `--flag=value`, so a text starting with
/// `-` is never read as an option; no `--auto-complete`, no reviewers, no work items.
pub fn create_argv(
    repo: &AzureRepo,
    branch: &str,
    base: &str,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<Vec<String>, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("A title is required".into());
    }
    if !valid_ref(base) || !valid_ref(branch) {
        return Err("The base or head branch is not valid".into());
    }
    let title = format!("--title={title}");
    let description = format!("--description={}", body.trim());
    let mut parts = vec![
        "repos",
        "pr",
        "create",
        "--repository",
        &repo.name,
        "--source-branch",
        branch,
        "--target-branch",
        base,
        &title,
    ];
    if !body.trim().is_empty() {
        parts.push(&description);
    }
    if draft {
        parts.push("--draft");
    }
    Ok(argv(&parts, &repo.organization, Some(&repo.project)))
}

fn parse_json(stdout: &str, what: &str) -> Result<Value, AzError> {
    serde_json::from_str(stdout).map_err(|e| AzError::Other {
        message: format!("unexpected output of az repos pr {what}: {e}"),
    })
}

fn state_of(status: &str) -> &'static str {
    match status {
        "completed" => "merged",
        "abandoned" => "closed",
        _ => "open",
    }
}

/// The pull request of a branch from the `az repos pr list` answer: the newest active or
/// completed one, else the newest abandoned one (as `github_branches` does with closed ones).
pub fn pick(answer: &Value) -> Option<&Value> {
    let mut list: Vec<&Value> = answer.as_array()?.iter().collect();
    list.sort_by(|a, b| {
        let date = |v: &Value| v["creationDate"].as_str().unwrap_or_default().to_owned();
        date(b).cmp(&date(a))
    });
    list.iter()
        .find(|p| p["status"].as_str() != Some("abandoned"))
        .or_else(|| list.first())
        .copied()
}

/// The neutral shape of one pull request; checks are filled in separately.
pub fn parse_pull(repo: &AzureRepo, node: &Value) -> Option<BranchPull> {
    let id = node["pullRequestId"].as_u64()?;
    let base = node["targetRefName"].as_str().unwrap_or_default();
    Some(BranchPull {
        number: id,
        title: node["title"].as_str().unwrap_or_default().to_owned(),
        url: repo.pull_url(id),
        state: state_of(node["status"].as_str().unwrap_or_default()).into(),
        is_draft: node["isDraft"].as_bool().unwrap_or(false),
        checks: no_checks(),
        head_sha: node["lastMergeSourceCommit"]["commitId"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        base_ref: base.strip_prefix("refs/heads/").unwrap_or(base).to_owned(),
        is_cross_repository: node.get("forkSource").is_some_and(|f| !f.is_null()),
        // Not read from Azure DevOps, so the watch never reports a conflict there.
        mergeable: None,
    })
}

fn no_checks() -> Checks {
    Checks {
        state: "none".into(),
        passed: 0,
        failed: 0,
        pending: 0,
    }
}

/// Checks from the policy evaluations: approved passed; rejected and broken failed; queued and
/// running pending; not applicable is left out.
pub fn parse_checks(answer: &Value) -> Checks {
    let mut checks = no_checks();
    for evaluation in answer.as_array().into_iter().flatten() {
        match evaluation["status"].as_str().unwrap_or_default() {
            "approved" => checks.passed += 1,
            "rejected" | "broken" => checks.failed += 1,
            "queued" | "running" => checks.pending += 1,
            _ => {}
        }
    }
    checks.state = if checks.failed > 0 {
        "failing"
    } else if checks.pending > 0 {
        "pending"
    } else if checks.passed > 0 {
        "passing"
    } else {
        "none"
    }
    .into();
    checks
}

/// The pull request of `branch` with its checks; the checks are asked for an open one only.
pub fn branch_pull<R: Runner>(
    client: &Client<R>,
    repo: &AzureRepo,
    branch: &str,
) -> Result<Option<BranchPull>, AzError> {
    let answer = parse_json(&client.read(list_argv(repo, branch))?, "list")?;
    let Some(mut pull) = pick(&answer).and_then(|node| parse_pull(repo, node)) else {
        return Ok(None);
    };
    if pull.state == "open" {
        let policies = client.read(policy_argv(repo, pull.number))?;
        pull.checks = parse_checks(&parse_json(&policies, "policy list")?);
    }
    Ok(Some(pull))
}

/// The open (active) pull request of `branch`, for "Create pull request...".
pub fn open_pull<R: Runner>(
    client: &Client<R>,
    repo: &AzureRepo,
    branch: &str,
) -> Result<Option<(u64, String)>, AzError> {
    let answer = parse_json(&client.read(list_argv(repo, branch))?, "list")?;
    Ok(answer
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["status"].as_str() == Some("active"))
        .filter_map(|p| p["pullRequestId"].as_u64())
        .max()
        .map(|id| (id, repo.pull_url(id))))
}

/// Creates the pull request of `branch` into `base`; answers its number and web URL.
pub fn create<R: Runner>(
    client: &Client<R>,
    repo: &AzureRepo,
    branch: &str,
    base: &str,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<(u64, String), String> {
    let argv = create_argv(repo, branch, base, title, body, draft)?;
    let out = client.mutate(argv).map_err(|e| error_text(&e))?;
    let id = parse_json(&out, "create")
        .ok()
        .and_then(|v| v["pullRequestId"].as_u64())
        .ok_or_else(|| format!("Unexpected answer of az: {}", out.trim()))?;
    Ok((id, repo.pull_url(id)))
}

/// The last error that was logged, so a failing `az` is reported once, not per refresh.
static LAST_LOGGED: Mutex<Option<String>> = Mutex::new(None);

fn log_once(error: Option<&AzError>) {
    let text = error.map(|e| format!("{e:?}"));
    if let Ok(mut last) = LAST_LOGGED.lock()
        && *last != text
    {
        if let Some(text) = &text {
            eprintln!("Azure DevOps branch pull requests unavailable: {text}");
        }
        *last = text;
    }
}

/// Pull request per directory for the Azure DevOps directories among `dirs` (others are left
/// out). One lookup per repository and branch; a failure leaves its directories out and is
/// logged once, so a missing `az` gives an empty chip.
pub fn load<R: Runner + Sync>(
    client: &Client<R>,
    dirs: Vec<String>,
) -> HashMap<String, BranchPull> {
    let azure: Vec<(String, AzureRepo)> = dirs
        .into_iter()
        .filter_map(|dir| {
            let repo = repo_of(Path::new(&dir))?;
            Some((dir, repo))
        })
        .collect();
    if azure.is_empty() {
        return HashMap::new();
    }
    let repos: HashMap<String, AzureRepo> = azure.iter().cloned().collect();
    let mut groups: BTreeMap<(AzureRepo, String), Vec<String>> = BTreeMap::new();
    for (dir, info) in git::infos(repos.keys().cloned().collect()) {
        let Some(branch) = info.branch.filter(|b| !skipped(b)) else {
            continue;
        };
        groups
            .entry((repos[&dir].clone(), branch))
            .or_default()
            .push(dir);
    }
    let results: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = groups
            .keys()
            .map(|(repo, branch)| scope.spawn(move || branch_pull(client, repo, branch)))
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join().unwrap_or_else(|_| {
                    Err(AzError::Other {
                        message: "the Azure DevOps reader stopped unexpectedly".into(),
                    })
                })
            })
            .collect()
    });
    let mut out = HashMap::new();
    let mut failure = None;
    for (dirs, found) in groups.values().zip(results) {
        match found {
            Ok(Some(pull)) => {
                for dir in dirs {
                    out.insert(dir.clone(), pull.clone());
                }
            }
            Ok(None) => {}
            Err(error) => failure = Some(error),
        }
    }
    log_once(failure.as_ref());
    out
}

#[cfg(test)]
#[path = "azure_pulls_tests.rs"]
pub(crate) mod tests;
