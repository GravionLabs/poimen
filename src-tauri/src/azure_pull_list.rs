//! Active pull requests of Azure DevOps repositories for the Pull requests page (ADR 0030, #1718):
//! one `az repos pr list` per repository, the policy evaluations of the newest ones and the user of
//! `az account show`. Read-only.

use std::collections::HashSet;
use std::path::Path;

use poimen_core::azure_devops::{AzError, Client, Runner, argv};
use serde::Serialize;
use serde_json::Value;

use crate::azure_pulls::{AzureRepo, error_text, parse_checks, policy_argv, repo_of};
use crate::git;
use crate::github_pulls::Checks;

/// Policies are read for this many pull requests per repository (the newest); one `az` call each.
const POLICY_LIMIT: usize = 20;
/// How many of those calls run at once.
const POLICY_PARALLEL: usize = 5;

/// The neutral row of the Pull requests page. Azure DevOps gives no change counts, so there are
/// no fields for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AzurePull {
    pub number: u64,
    pub title: String,
    pub url: String,
    /// Display name of the creator.
    pub author: Option<String>,
    /// Unique name (sign-in name) of the creator, compared with the viewer.
    pub author_login: Option<String>,
    pub is_draft: bool,
    pub created_at: String,
    pub head_ref: String,
    pub base_ref: String,
    /// The source branch lives in a fork.
    pub is_cross_repository: bool,
    /// Azure DevOps reports merge conflicts with the target branch.
    pub conflicting: bool,
    /// `APPROVED`, `CHANGES_REQUESTED` or `None`, from the reviewer votes.
    pub review_decision: Option<String>,
    /// Unique names of the reviewers who have not voted yet.
    pub review_requests: Vec<String>,
    pub checks: Checks,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum Outcome {
    Ok {
        pulls: Vec<AzurePull>,
    },
    /// `message` names the cause and, where there is one, the command that fixes it.
    Error {
        error: AzError,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RepoPulls {
    pub root: String,
    /// `organization/project/name`.
    pub repo: String,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pulls {
    /// The user of `az account show`; `None` when there is none.
    pub viewer: Option<String>,
    pub repos: Vec<RepoPulls>,
}

/// `az repos pr list` argv: the active pull requests of `repo`.
pub fn list_argv(repo: &AzureRepo) -> Vec<String> {
    argv(
        &[
            "repos",
            "pr",
            "list",
            "--repository",
            &repo.name,
            "--status",
            "active",
        ],
        &repo.organization,
        Some(&repo.project),
    )
}

/// `az account show` argv; it takes no organization.
pub fn account_argv() -> Vec<String> {
    ["account", "show", "--output", "json", "--only-show-errors"]
        .map(str::to_owned)
        .to_vec()
}

/// Any "rejected" (-10) or "waiting for author" (-5) vote requests changes; else any approval
/// (10, or 5 with suggestions) approves.
fn decision(votes: &[i64]) -> Option<String> {
    if votes.iter().any(|v| matches!(v, -10 | -5)) {
        Some("CHANGES_REQUESTED".into())
    } else if votes.iter().any(|v| matches!(v, 10 | 5)) {
        Some("APPROVED".into())
    } else {
        None
    }
}

fn branch(name: &Value) -> String {
    let name = name.as_str().unwrap_or_default();
    name.strip_prefix("refs/heads/").unwrap_or(name).to_owned()
}

fn parse_pull(repo: &AzureRepo, node: &Value) -> Option<AzurePull> {
    let number = node["pullRequestId"].as_u64()?;
    let reviewers: Vec<&Value> = node["reviewers"].as_array().into_iter().flatten().collect();
    let votes: Vec<i64> = reviewers
        .iter()
        .filter_map(|r| r["vote"].as_i64())
        .collect();
    let text = |v: &Value| v.as_str().map(str::to_owned);
    Some(AzurePull {
        number,
        title: text(&node["title"]).unwrap_or_default(),
        url: repo.pull_url(number),
        author: text(&node["createdBy"]["displayName"]),
        author_login: text(&node["createdBy"]["uniqueName"]),
        is_draft: node["isDraft"].as_bool().unwrap_or(false),
        created_at: text(&node["creationDate"]).unwrap_or_default(),
        head_ref: branch(&node["sourceRefName"]),
        base_ref: branch(&node["targetRefName"]),
        is_cross_repository: node.get("forkSource").is_some_and(|f| !f.is_null()),
        conflicting: node["mergeStatus"].as_str() == Some("conflicts"),
        review_decision: decision(&votes),
        review_requests: reviewers
            .iter()
            .filter(|r| r["vote"].as_i64().unwrap_or(0) == 0)
            .filter_map(|r| text(&r["uniqueName"]))
            .collect(),
        checks: parse_checks(&Value::Null),
    })
}

fn parse_json(stdout: &str, what: &str) -> Result<Value, AzError> {
    serde_json::from_str(stdout).map_err(|e| AzError::Other {
        message: format!("unexpected output of az {what}: {e}"),
    })
}

/// The checks of one pull request; a failed read leaves it without checks.
fn checks_of<R: Runner>(client: &Client<R>, repo: &AzureRepo, id: u64) -> Option<Checks> {
    let stdout = client.read(policy_argv(repo, id)).ok()?;
    Some(parse_checks(
        &parse_json(&stdout, "repos pr policy list").ok()?,
    ))
}

/// The active pull requests of `repo`, newest first.
fn repo_pulls<R: Runner + Sync>(
    client: &Client<R>,
    repo: &AzureRepo,
) -> Result<Vec<AzurePull>, AzError> {
    let answer = parse_json(&client.read(list_argv(repo))?, "repos pr list")?;
    let Some(nodes) = answer.as_array() else {
        return Err(AzError::Other {
            message: "unexpected output of az repos pr list".into(),
        });
    };
    let mut pulls: Vec<AzurePull> = nodes.iter().filter_map(|n| parse_pull(repo, n)).collect();
    pulls.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let newest = pulls.len().min(POLICY_LIMIT);
    for chunk in pulls[..newest].chunks_mut(POLICY_PARALLEL) {
        std::thread::scope(|scope| {
            for pull in chunk {
                scope.spawn(move || {
                    if let Some(checks) = checks_of(client, repo, pull.number) {
                        pull.checks = checks;
                    }
                });
            }
        });
    }
    Ok(pulls)
}

fn viewer<R: Runner>(client: &Client<R>) -> Option<String> {
    let answer = parse_json(&client.read(account_argv()).ok()?, "account show").ok()?;
    answer["user"]["name"].as_str().map(str::to_owned)
}

fn failed(error: AzError) -> Outcome {
    Outcome::Error {
        message: error_text(&error),
        error,
    }
}

/// Reads `repos` (root and repository), each with its own result. `az` is not started for none.
pub fn load_repos<R: Runner + Sync>(client: &Client<R>, repos: Vec<(String, AzureRepo)>) -> Pulls {
    if repos.is_empty() {
        return Pulls {
            viewer: None,
            repos: Vec::new(),
        };
    }
    std::thread::scope(|scope| {
        let viewer = scope.spawn(|| viewer(client));
        let handles: Vec<_> = repos
            .iter()
            .map(|(_, repo)| scope.spawn(|| repo_pulls(client, repo)))
            .collect();
        let repos = repos
            .iter()
            .zip(handles)
            .map(|((root, repo), handle)| RepoPulls {
                root: root.clone(),
                repo: format!("{}/{}/{}", repo.organization, repo.project, repo.name),
                outcome: match handle.join() {
                    Ok(Ok(pulls)) => Outcome::Ok { pulls },
                    Ok(Err(error)) => failed(error),
                    Err(_) => failed(AzError::Other {
                        message: "the Azure DevOps reader stopped unexpectedly".into(),
                    }),
                },
            })
            .collect();
        Pulls {
            viewer: viewer.join().ok().flatten(),
            repos,
        }
    })
}

/// The first root of every Azure DevOps remote; Azure DevOps names ignore case.
pub fn unique(roots: Vec<(String, AzureRepo)>) -> Vec<(String, AzureRepo)> {
    let mut seen = HashSet::new();
    roots
        .into_iter()
        .filter(|(_, r)| {
            seen.insert((
                r.organization.to_lowercase(),
                r.project.to_lowercase(),
                r.name.to_lowercase(),
            ))
        })
        .collect()
}

/// Active pull requests of the Azure DevOps repositories among `dirs` (worktrees count as their
/// main repository; other directories are left out).
pub fn load<R: Runner + Sync>(client: &Client<R>, dirs: &[String]) -> Pulls {
    let roots = git::repo_roots(dirs)
        .into_iter()
        .filter_map(|root| {
            let repo = repo_of(Path::new(&root))?;
            Some((root, repo))
        })
        .collect();
    load_repos(client, unique(roots))
}

#[cfg(test)]
#[path = "azure_pull_list_tests.rs"]
mod tests;
