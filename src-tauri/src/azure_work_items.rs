//! Open work items of the current iteration of each Azure DevOps project's default team, for the
//! Issues page (ADR 0030, #1848). Read-only: `az devops project show`, `az boards iteration team
//! list`, `az devops invoke` (the state categories) and `az boards query`.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use poimen_core::azure_devops::{AzError, Client, Runner, argv};
use poimen_core::remote::azure_url;
use serde::Serialize;
use serde_json::Value;

use crate::azure_pulls::{AzureRepo, error_text, repo_of};
use crate::git;

/// At most this many items per project are listed.
pub const ITEM_LIMIT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkItem {
    pub id: u64,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub state: String,
    /// Display name of the assignee.
    pub assignee: Option<String>,
    pub parent: Option<u64>,
    /// Assigned to the signed-in user (`@Me`).
    pub mine: bool,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum Outcome {
    Ok {
        items: Vec<WorkItem>,
        truncated: bool,
    },
    /// The default team has no current iteration.
    NoIteration { team: String },
    /// `message` names the cause and, where there is one, the command that fixes it.
    Error { error: AzError, message: String },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectItems {
    /// `organization/project`.
    pub project: String,
    /// The known repositories of the project (`organization/project/name`), for the filter.
    pub repos: Vec<String>,
    /// The repository root of each of `repos`, in the same order.
    pub roots: Vec<String>,
    /// The address of a work item of the project without its id.
    #[serde(rename = "itemUrl")]
    pub item_url: String,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkItems {
    pub projects: Vec<ProjectItems>,
}

/// One project with the names and roots of its known repositories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub organization: String,
    pub name: String,
    pub repos: Vec<String>,
    /// `roots[i]` is the repository root of `repos[i]`.
    pub roots: Vec<String>,
}

/// A project counts once, however many of its repositories are known; names ignore case.
/// `repos` are each repository with its root; of two clones of one repository the first counts.
pub fn projects(repos: Vec<(String, AzureRepo)>) -> Vec<Project> {
    let mut found: Vec<Project> = Vec::new();
    let mut seen = HashSet::new();
    for (root, repo) in repos {
        let same = |p: &Project| {
            p.organization.to_lowercase() == repo.organization.to_lowercase()
                && p.name.to_lowercase() == repo.project.to_lowercase()
        };
        let index = found.iter().position(same).unwrap_or_else(|| {
            found.push(Project {
                organization: repo.organization.clone(),
                name: repo.project.clone(),
                repos: Vec::new(),
                roots: Vec::new(),
            });
            found.len() - 1
        });
        let project = &mut found[index];
        let full = format!("{}/{}/{}", project.organization, project.name, repo.name);
        if seen.insert(full.to_lowercase()) {
            project.repos.push(full);
            project.roots.push(root);
        }
    }
    found
}

/// A WIQL string literal: a single quote is doubled.
fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The WIQL of the current iteration of `team`. `closed` are state names left out; `mine` narrows
/// to the signed-in user.
pub fn wiql(project: &str, team: &str, closed: &[String], mine: bool) -> String {
    let mut query = format!(
        "SELECT [System.Id], [System.WorkItemType], [System.Title], [System.State], \
         [System.AssignedTo], [System.Parent] FROM WorkItems \
         WHERE [System.TeamProject] = {} AND [System.IterationPath] = @CurrentIteration({})",
        literal(project),
        literal(&format!("[{project}]\\{team}")),
    );
    if !closed.is_empty() {
        let states: Vec<String> = closed.iter().map(|s| literal(s)).collect();
        query.push_str(&format!(
            " AND [System.State] NOT IN ({})",
            states.join(", ")
        ));
    }
    if mine {
        query.push_str(" AND [System.AssignedTo] = @Me");
    }
    query.push_str(" ORDER BY [System.Id]");
    query
}

fn parse_json(stdout: &str, what: &str) -> Result<Value, AzError> {
    // `az` prints nothing for an empty result.
    if stdout.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(stdout).map_err(|e| AzError::Other {
        message: format!("unexpected output of az {what}: {e}"),
    })
}

fn default_team<R: Runner>(client: &Client<R>, project: &Project) -> Result<String, AzError> {
    let args = argv(
        &["devops", "project", "show"],
        &project.organization,
        Some(&project.name),
    );
    let answer = parse_json(&client.read(args)?, "devops project show")?;
    answer["defaultTeam"]["name"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| AzError::Other {
            message: "the project has no default team".into(),
        })
}

fn has_iteration<R: Runner>(
    client: &Client<R>,
    project: &Project,
    team: &str,
) -> Result<bool, AzError> {
    let args = argv(
        &[
            "boards",
            "iteration",
            "team",
            "list",
            "--team",
            team,
            "--timeframe",
            "current",
        ],
        &project.organization,
        Some(&project.name),
    );
    let answer = parse_json(&client.read(args)?, "boards iteration team list")?;
    Ok(answer.as_array().is_some_and(|a| !a.is_empty()))
}

/// The states per work item type and whether each is completed or removed. A state name means
/// something per type only.
fn state_categories<R: Runner>(
    client: &Client<R>,
    project: &Project,
) -> Result<BTreeMap<(String, String), bool>, AzError> {
    let answer = client.invoke(
        &project.organization,
        "wit",
        "workitemtypes",
        &[("project", &project.name)],
        &[],
        "7.1",
    )?;
    let mut states = BTreeMap::new();
    for kind in answer["value"].as_array().into_iter().flatten() {
        for state in kind["states"].as_array().into_iter().flatten() {
            if let (Some(kind), Some(name)) = (kind["name"].as_str(), state["name"].as_str()) {
                let closed = matches!(state["category"].as_str(), Some("Completed" | "Removed"));
                states.insert((kind.to_owned(), name.to_owned()), closed);
            }
        }
    }
    Ok(states)
}

/// The state names that are completed or removed in every type that has them: safe to leave out
/// in the query itself.
fn always_closed(states: &BTreeMap<(String, String), bool>) -> Vec<String> {
    let mut names: BTreeMap<&str, bool> = BTreeMap::new();
    for ((_, name), closed) in states {
        *names.entry(name).or_insert(true) &= closed;
    }
    names
        .into_iter()
        .filter(|(_, closed)| *closed)
        .map(|(name, _)| name.to_owned())
        .collect()
}

fn query<R: Runner>(
    client: &Client<R>,
    project: &Project,
    wiql: &str,
) -> Result<Vec<Value>, AzError> {
    let args = argv(
        &["boards", "query", "--wiql", wiql],
        &project.organization,
        Some(&project.name),
    );
    match parse_json(&client.read(args)?, "boards query")? {
        Value::Array(nodes) => Ok(nodes),
        Value::Null => Ok(Vec::new()),
        _ => Err(AzError::Other {
            message: "unexpected output of az boards query".into(),
        }),
    }
}

/// What the id of a work item of `project` is appended to for its address.
fn item_url(project: &Project) -> String {
    format!(
        "{}/_workitems/edit/",
        azure_url(&project.organization, Some(&project.name), None)
    )
}

fn parse_item(project: &Project, node: &Value) -> Option<WorkItem> {
    let id = node["id"].as_u64()?;
    let fields = &node["fields"];
    let text = |name: &str| fields[name].as_str().unwrap_or_default().to_owned();
    let assignee = &fields["System.AssignedTo"];
    Some(WorkItem {
        id,
        kind: text("System.WorkItemType"),
        title: text("System.Title"),
        state: text("System.State"),
        assignee: assignee["displayName"]
            .as_str()
            .or_else(|| assignee.as_str())
            .map(str::to_owned),
        parent: fields["System.Parent"].as_u64(),
        mine: false,
        url: format!("{}{id}", item_url(project)),
    })
}

fn read_project<R: Runner>(client: &Client<R>, project: &Project) -> Result<Outcome, AzError> {
    let team = default_team(client, project)?;
    if !has_iteration(client, project, &team)? {
        return Ok(Outcome::NoIteration { team });
    }
    let states = state_categories(client, project)?;
    let closed = always_closed(&states);
    let nodes = query(client, project, &wiql(&project.name, &team, &closed, false))?;
    let mut items: Vec<WorkItem> = nodes
        .iter()
        .filter_map(|n| parse_item(project, n))
        .filter(|i| states.get(&(i.kind.clone(), i.state.clone())) != Some(&true))
        .collect();
    let truncated = items.len() > ITEM_LIMIT;
    items.truncate(ITEM_LIMIT);
    if !items.is_empty() {
        let mine: HashSet<u64> =
            query(client, project, &wiql(&project.name, &team, &closed, true))?
                .iter()
                .filter_map(|n| n["id"].as_u64())
                .collect();
        for item in &mut items {
            item.mine = mine.contains(&item.id);
        }
    }
    Ok(Outcome::Ok { items, truncated })
}

fn failed(error: AzError) -> Outcome {
    let message = match error {
        AzError::NotFound => "The project or team was not found on Azure DevOps.".into(),
        _ => error_text(&error),
    };
    Outcome::Error { message, error }
}

/// Reads `projects`, each with its own result. `az` is not started for none.
pub fn load_projects<R: Runner + Sync>(client: &Client<R>, projects: Vec<Project>) -> WorkItems {
    std::thread::scope(|scope| {
        let handles: Vec<_> = projects
            .iter()
            .map(|project| scope.spawn(|| read_project(client, project)))
            .collect();
        WorkItems {
            projects: projects
                .iter()
                .zip(handles)
                .map(|(project, handle)| ProjectItems {
                    project: format!("{}/{}", project.organization, project.name),
                    repos: project.repos.clone(),
                    roots: project.roots.clone(),
                    item_url: item_url(project),
                    outcome: match handle.join() {
                        Ok(Ok(outcome)) => outcome,
                        Ok(Err(error)) => failed(error),
                        Err(_) => failed(AzError::Other {
                            message: "the Azure DevOps reader stopped unexpectedly".into(),
                        }),
                    },
                })
                .collect(),
        }
    })
}

/// The work items of the Azure DevOps projects of the repositories among `dirs`.
pub fn load<R: Runner + Sync>(client: &Client<R>, dirs: &[String]) -> WorkItems {
    let repos = git::repo_roots(dirs)
        .into_iter()
        .filter_map(|root| repo_of(Path::new(&root)).map(|repo| (root, repo)))
        .collect();
    load_projects(client, projects(repos))
}

#[cfg(test)]
#[path = "azure_work_items_tests.rs"]
mod tests;
