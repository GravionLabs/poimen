//! The issue list read from the local pinax mirror instead of a GraphQL page per load (#2383): the
//! mirror, its token from `gh`, the mapping to the wire shape of [`Issue`] and the linked pull
//! requests the mirror does not hold.

use std::path::PathBuf;

use pinax::sync::{Api, Environment, System, Token};
use pinax::{IssuesFilter, ListedIssue, Mirror, RefreshOptions, State, StateFilter};
use serde_json::{Value, json};

use crate::github::{Client, Repo, Runner};
use crate::github_issues::{
    Issue, IssueMirror, LinkedPr, MAX_ISSUES, Mirrors, PR_FIELDS, Parent, linked_pr,
};
use crate::github_pulls::Pull;
use crate::gui_path;

/// Variables `gh` would answer from instead of the account it is asked for (as pinax's `System`).
const TOKEN_VARIABLES: [&str; 4] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
];

/// The mirrors in the shared pinax state directory, so the CLI, the skills and poimen keep one copy.
pub struct PinaxMirrors;

impl Mirrors for PinaxMirrors {
    fn open<'a>(&'a self, repo: &Repo) -> Result<Box<dyn IssueMirror + 'a>, String> {
        let mirror =
            Mirror::open(&repo.host, &repo.owner, &repo.name).map_err(|e| e.to_string())?;
        Ok(Box::new(Pinax(mirror)))
    }
}

/// A pinax store as an [`IssueMirror`].
pub struct Pinax(pub Mirror);

impl IssueMirror for Pinax {
    fn refresh(&mut self, options: &RefreshOptions) -> Result<(), String> {
        self.0
            .refresh_in(&GhEnvironment, options)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn issues(
        &self,
        closed: bool,
        limit: usize,
    ) -> Result<pinax::Answer<Vec<ListedIssue>>, String> {
        let state = if closed {
            StateFilter::Closed
        } else {
            StateFilter::Open
        };
        let filter = IssuesFilter {
            state,
            limit: Some(limit),
        };
        self.0.issues(&filter).map_err(|e| e.to_string())
    }

    fn mark_stale(&mut self, numbers: &[u64]) -> Result<(), String> {
        self.0.mark_stale(numbers).map_err(|e| e.to_string())
    }
}

/// pinax's environment with `gh` started as poimen starts it: the `PATH` of the login shell and no
/// console window on Windows. The variables, the configuration file and the endpoints of a host
/// stay pinax's.
pub struct GhEnvironment;

impl Environment for GhEnvironment {
    fn var(&self, name: &str) -> Option<String> {
        System.var(name)
    }

    fn gh_token(&self, host: &str, user: Option<&str>) -> Result<Token, String> {
        let output = gh_token_command(host, user)
            .output()
            .map_err(|error| format!("cannot run gh: {error}"))?;
        token_of(
            output.status.success(),
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        )
    }

    fn config_file(&self) -> Option<PathBuf> {
        System.config_file()
    }

    fn api(&self, host: &str) -> Api {
        System.api(host)
    }
}

/// `gh auth token` for `host` and the account `user`, without the token variables.
pub(crate) fn gh_token_command(host: &str, user: Option<&str>) -> std::process::Command {
    let path = gui_path::child_path();
    let program = gui_path::resolve_program("gh", &path).unwrap_or_else(|| "gh".into());
    let mut command = gui_path::command(program);
    command
        .args(["auth", "token", "--hostname", host])
        .env("PATH", &path)
        .env("GH_PROMPT_DISABLED", "1");
    if let Some(user) = user {
        command.args(["--user", user]);
    }
    for variable in TOKEN_VARIABLES {
        command.env_remove(variable);
    }
    command
}

/// The token `gh` printed; a failure says why with its error output only, never its standard output.
pub(crate) fn token_of(success: bool, stdout: &str, stderr: &str) -> Result<Token, String> {
    if !success {
        return Err(stderr.trim().to_owned());
    }
    let token = stdout.trim();
    if token.is_empty() {
        return Err("gh printed no token".to_owned());
    }
    Ok(Token::new(token))
}

/// The issues of `repo` from its mirror, refreshed first (`force` asks GitHub although the last
/// refresh is recent): the issues, whether the mirror holds more than [`MAX_ISSUES`] and `as_of`.
pub fn read(
    mirrors: &dyn Mirrors,
    repo: &Repo,
    closed: bool,
    force: bool,
) -> Result<(Vec<Issue>, bool, Option<String>), String> {
    let mut mirror = mirrors.open(repo)?;
    let options = RefreshOptions {
        force,
        ..RefreshOptions::default()
    };
    mirror.refresh(&options)?;
    let answer = mirror.issues(closed, MAX_ISSUES + 1)?;
    let truncated = answer.result.len() > MAX_ISSUES;
    let issues = answer
        .result
        .iter()
        .take(MAX_ISSUES)
        .map(|listed| issue_of(repo, listed))
        .collect();
    Ok((issues, truncated, answer.as_of))
}

/// An issue of the mirror in the wire shape of the GraphQL read, without pull requests.
pub fn issue_of(repo: &Repo, listed: &ListedIssue) -> Issue {
    // pinax stores the repository of a link in lower case, without the owner when it is the same.
    let parent = listed.parent.as_ref().map(|p| Parent {
        number: p.number,
        repo: if p.repo.eq_ignore_ascii_case(&repo.name) {
            format!("{}/{}", repo.owner, repo.name)
        } else if p.repo.contains('/') {
            p.repo.clone()
        } else {
            format!("{}/{}", repo.owner, p.repo)
        },
    });
    Issue {
        number: listed.number,
        title: listed.title.clone(),
        url: format!(
            "https://{}/{}/{}/issues/{}",
            repo.host, repo.owner, repo.name, listed.number
        ),
        state: match listed.state {
            State::Open => "OPEN",
            State::Closed => "CLOSED",
        }
        .to_owned(),
        labels: listed.labels.clone(),
        assignees: listed.assignees.clone(),
        milestone: listed.milestone.clone(),
        parent,
        sub_total: listed.sub_issues_total as u64,
        sub_completed: listed.sub_issues_completed as u64,
        // An unknown state counts as open.
        blocked_by: listed
            .blocked_by
            .iter()
            .filter(|b| b.state != Some(State::Closed))
            .filter_map(|b| b.issue.rsplit_once('#')?.1.parse().ok())
            .collect(),
        prs: Vec::new(),
    }
}

/// Makes the next load read the issues a write changed again; with no mirror (`None`) nothing is
/// marked. A failing mark is logged and never fails the write: the next full resync of the mirror
/// reads them anyway.
pub fn mark_written(mirrors: Option<&dyn Mirrors>, repo: &Repo, numbers: &[u64]) {
    let Some(mirrors) = mirrors else {
        return;
    };
    let marked = mirrors
        .open(repo)
        .and_then(|mut mirror| mirror.mark_stale(numbers));
    if let Err(reason) = marked {
        eprintln!(
            "issue mirror of {}/{}: cannot mark {numbers:?} as changed: {reason}",
            repo.owner, repo.name
        );
    }
}

/// Adds the open pull requests that close an issue of `repo` (`closingIssuesReferences`).
pub fn add_closing_pulls(issues: &mut [Issue], pulls: &[Pull], repo: &Repo) {
    let slug = format!("{}/{}", repo.owner, repo.name);
    for pull in pulls {
        for (owner_name, number) in &pull.closing_issues {
            let issue = issues
                .iter_mut()
                .find(|i| i.number == *number && owner_name.eq_ignore_ascii_case(&slug));
            if let Some(issue) = issue
                && !issue.prs.iter().any(|p| p.number == pull.number)
            {
                issue.prs.push(LinkedPr {
                    number: pull.number,
                    url: pull.url.clone(),
                    state: "OPEN".into(),
                    checks: pull.checks.clone(),
                });
            }
        }
    }
}

/// The pull requests of the closed issues, open, merged and closed ones, and nothing else.
fn closed_pulls_query() -> String {
    format!(
        "query($owner: String!, $name: String!, $cursor: String) {{ repository(owner: $owner, name: $name) {{ \
issues(states: CLOSED, first: 100, after: $cursor, orderBy: {{field: UPDATED_AT, direction: DESC}}) {{ \
pageInfo {{ hasNextPage endCursor }} nodes {{ number \
closedByPullRequestsReferences(first: 5, includeClosedPrs: true) {{ nodes {{ {PR_FIELDS} }} }} }} }} }} }}"
    )
}

/// Adds the pull requests of the closed issues from [`closed_pulls_query`]; a failure only loses
/// those links.
pub fn add_closed_pulls<R: Runner>(client: &Client<R>, repo: &Repo, issues: &mut [Issue]) {
    let query = closed_pulls_query();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_ISSUES.div_ceil(100) {
        let mut vars = json!({ "owner": repo.owner, "name": repo.name });
        if let Some(c) = &cursor {
            vars["cursor"] = json!(c);
        }
        let Ok(answer) = client.graphql(&repo.host, &query, &vars) else {
            return;
        };
        let page = &answer["data"]["repository"]["issues"];
        for node in page["nodes"].as_array().into_iter().flatten() {
            add_pulls_of(issues, node);
        }
        cursor = page["pageInfo"]["hasNextPage"]
            .as_bool()
            .unwrap_or(false)
            .then(|| page["pageInfo"]["endCursor"].as_str().map(str::to_owned))
            .flatten();
        if cursor.is_none() {
            return;
        }
    }
}

fn add_pulls_of(issues: &mut [Issue], node: &Value) {
    let Some(issue) = issues
        .iter_mut()
        .find(|i| Some(i.number) == node["number"].as_u64())
    else {
        return;
    };
    let pulls = node["closedByPullRequestsReferences"]["nodes"].as_array();
    for pr in pulls.into_iter().flatten().filter_map(linked_pr) {
        if !issue.prs.iter().any(|p| p.number == pr.number) {
            issue.prs.push(pr);
        }
    }
}

#[cfg(test)]
#[path = "github_issues_mirror_tests.rs"]
mod tests;
