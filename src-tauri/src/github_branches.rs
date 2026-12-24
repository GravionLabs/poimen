//! The pull request of each space's branch for the sidebar (ADR 0005, #250): branches from
//! `git::infos`, grouped per repository, one GraphQL query per repository with one aliased
//! `pullRequests(headRefName: …)` for the open and merged ones and one for the closed ones per
//! branch. Branch names travel as variables, never inside the query text. Read-only.

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::git;
use crate::github::{Client, GhError, Repo, Runner, repo_of};
use crate::github_pulls::{Checks, parse_checks};

/// The newest open or merged pull request of a branch, else its newest closed one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchPull {
    pub number: u64,
    pub title: String,
    pub url: String,
    /// `open`, `merged` or `closed`.
    pub state: String,
    pub is_draft: bool,
    pub checks: Checks,
    /// The head commit the checks belong to (#995: a result is reported once per commit).
    pub head_sha: String,
    pub base_ref: String,
    /// The head branch lives in a fork, where poimen cannot push.
    pub is_cross_repository: bool,
    /// `MERGEABLE`, `CONFLICTING` or `UNKNOWN` as GitHub answers; absent where the host gives
    /// none (Azure DevOps).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mergeable: Option<String>,
}

/// Branches that never get a lookup: the trunk and release branches.
pub fn skipped(branch: &str) -> bool {
    matches!(branch, "main" | "master") || branch.starts_with("release/")
}

/// The query for `count` branches: the aliases `b<i>` (open or merged) and `c<i>` (closed) take
/// the variable `$b<i>`. Two lookups, so a closed pull request updated later never hides an open
/// or merged one.
pub fn build_query(count: usize) -> String {
    let decls: String = (0..count).map(|i| format!(", $b{i}: String!")).collect();
    let aliases: String = (0..count)
        .map(|i| {
            lookup(&format!("b{i}"), i, "OPEN, MERGED") + &lookup(&format!("c{i}"), i, "CLOSED")
        })
        .collect();
    format!(
        "query($owner: String!, $name: String!{decls}) {{ repository(owner: $owner, name: $name) {{{aliases} }} }}"
    )
}

/// The newest pull request in `states` of the branch in `$b<branch>`, as `alias`.
fn lookup(alias: &str, branch: usize, states: &str) -> String {
    format!(
        " {alias}: pullRequests(headRefName: $b{branch}, states: [{states}], first: 1, \
orderBy: {{field: UPDATED_AT, direction: DESC}}) {{ nodes {{ number title url state isDraft headRefOid baseRefName isCrossRepository mergeable \
commits(last: 1) {{ nodes {{ commit {{ statusCheckRollup {{ state contexts(first: 1) {{ \
checkRunCountsByState {{ state count }} statusContextCountsByState {{ state count }} }} }} }} }} }} }} }}"
    )
}

/// Variables of the query: owner, name and one `b<i>` per branch.
pub fn build_vars(repo: &Repo, branches: &[String]) -> Value {
    let mut vars = Map::new();
    vars.insert("owner".into(), json!(repo.owner));
    vars.insert("name".into(), json!(repo.name));
    for (i, branch) in branches.iter().enumerate() {
        vars.insert(format!("b{i}"), json!(branch));
    }
    Value::Object(vars)
}

fn parse_node(node: &Value) -> Option<BranchPull> {
    Some(BranchPull {
        number: node["number"].as_u64()?,
        title: node["title"].as_str().unwrap_or_default().to_owned(),
        url: node["url"].as_str()?.to_owned(),
        state: match node["state"].as_str() {
            Some("MERGED") => "merged",
            Some("CLOSED") => "closed",
            _ => "open",
        }
        .into(),
        is_draft: node["isDraft"].as_bool().unwrap_or(false),
        checks: parse_checks(node),
        head_sha: node["headRefOid"].as_str().unwrap_or_default().to_owned(),
        base_ref: node["baseRefName"].as_str().unwrap_or_default().to_owned(),
        is_cross_repository: node["isCrossRepository"].as_bool().unwrap_or(false),
        mergeable: node["mergeable"].as_str().map(str::to_owned),
    })
}

/// Pull request per branch (by position in `branches`) from one query answer; branches without a
/// pull request are left out.
pub fn parse_answer(
    answer: &Value,
    branches: &[String],
) -> Result<HashMap<String, BranchPull>, GhError> {
    let repository = &answer["data"]["repository"];
    if !repository.is_object() {
        let message = answer["errors"][0]["message"]
            .as_str()
            .unwrap_or("the repository is not readable")
            .to_owned();
        return Err(GhError::Other { message });
    }
    Ok(branches
        .iter()
        .enumerate()
        .filter_map(|(i, branch)| {
            let node = ["b", "c"]
                .iter()
                .find_map(|alias| repository[format!("{alias}{i}")]["nodes"].get(0))?;
            Some((branch.clone(), parse_node(node)?))
        })
        .collect())
}

fn load_repo<R: Runner>(
    client: &Client<R>,
    repo: &Repo,
    branches: &[String],
) -> Result<HashMap<String, BranchPull>, GhError> {
    let answer = client.graphql(
        &repo.host,
        &build_query(branches.len()),
        &build_vars(repo, branches),
    )?;
    parse_answer(&answer, branches)
}

/// The last error that was logged, so a failing `gh` is reported once, not per refresh.
static LAST_LOGGED: Mutex<Option<String>> = Mutex::new(None);

fn log_once(error: Option<&GhError>) {
    let text = error.map(|e| format!("{e:?}"));
    if let Ok(mut last) = LAST_LOGGED.lock()
        && *last != text
    {
        if let Some(text) = &text {
            eprintln!("branch pull requests unavailable: {text}");
        }
        *last = text;
    }
}

type Group = (Repo, HashMap<String, Vec<String>>);

/// Pull request per directory for the branches among `dirs`. Failing repositories leave their
/// directories out (the error is logged once).
pub fn load<R: Runner + Sync>(
    client: &Client<R>,
    dirs: Vec<String>,
) -> HashMap<String, BranchPull> {
    // repository -> (repository, branch -> directories on it)
    let mut groups: HashMap<(String, String), Group> = HashMap::new();
    for (dir, info) in git::infos(dirs) {
        let Some(branch) = info.branch.filter(|b| !skipped(b)) else {
            continue;
        };
        let Some(repo) = repo_of(std::path::Path::new(&dir)) else {
            continue;
        };
        let key = (repo.owner.to_lowercase(), repo.name.to_lowercase());
        groups
            .entry(key)
            .or_insert_with(|| (repo, HashMap::new()))
            .1
            .entry(branch)
            .or_default()
            .push(dir);
    }
    let groups: Vec<Group> = groups.into_values().collect();
    let results: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = groups
            .iter()
            .map(|(repo, by_branch)| {
                let branches: Vec<String> = by_branch
                    .keys()
                    .cloned()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                scope.spawn(move || load_repo(client, repo, &branches))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join().unwrap_or_else(|_| {
                    Err(GhError::Other {
                        message: "the GitHub reader stopped unexpectedly".into(),
                    })
                })
            })
            .collect()
    });
    let mut out = HashMap::new();
    let mut failure = None;
    for ((_, by_branch), found) in groups.iter().zip(results) {
        match found {
            Ok(found) => {
                for (branch, pull) in found {
                    for dir in by_branch.get(&branch).into_iter().flatten() {
                        out.insert(dir.clone(), pull.clone());
                    }
                }
            }
            Err(error) => failure = Some(error),
        }
    }
    log_once(failure.as_ref());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    fn repo() -> Repo {
        Repo {
            host: "github.com".into(),
            owner: "o".into(),
            name: "r".into(),
        }
    }

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../fixtures/github-branch-pulls.json")).unwrap()
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn trunk_and_release_branches_are_skipped() {
        assert!(skipped("main") && skipped("master") && skipped("release/next"));
        assert!(!skipped("feat/x") && !skipped("releases") && !skipped("mainline"));
    }

    #[test]
    fn the_query_has_one_alias_and_variable_per_branch() {
        let query = build_query(2);
        assert!(
            query.starts_with("query($owner: String!, $name: String!, $b0: String!, $b1: String!)")
        );
        assert!(
            query.contains("b0: pullRequests(headRefName: $b0, states: [OPEN, MERGED], first: 1")
        );
        assert!(query.contains("b1: pullRequests(headRefName: $b1"));
        assert!(query.contains("c0: pullRequests(headRefName: $b0, states: [CLOSED], first: 1"));
        assert!(query.contains("c1: pullRequests(headRefName: $b1, states: [CLOSED]"));
        assert!(!query.contains("b2") && !query.contains("c2"));
        assert!(query.contains("orderBy: {field: UPDATED_AT, direction: DESC}"));
    }

    #[test]
    fn the_query_asks_for_the_head_commit() {
        let query = build_query(1);
        assert!(query.contains("headRefOid baseRefName isCrossRepository mergeable"));
    }

    #[test]
    fn the_query_has_balanced_braces() {
        for count in [1, 3] {
            let query = build_query(count);
            let open = query.matches('{').count();
            let close = query.matches('}').count();
            assert_eq!(open, close, "unbalanced braces for {count} branches");
        }
    }

    #[test]
    fn branch_names_needing_escaping_travel_as_variables() {
        let branches = names(&["fix/\"quoted\"", "feat/ünï\\code", "a'b$c"]);
        let vars = build_vars(&repo(), &branches);
        assert_eq!(vars["owner"], "o");
        assert_eq!(vars["b0"], "fix/\"quoted\"");
        assert_eq!(vars["b1"], "feat/ünï\\code");
        assert_eq!(vars["b2"], "a'b$c");
        let query = build_query(branches.len());
        assert!(!query.contains("quoted") && !query.contains("code"));
    }

    #[test]
    fn the_answer_maps_to_branches_with_state_draft_and_checks() {
        let found = parse_answer(&fixture(), &names(&["feat/a", "feat/none", "old"])).unwrap();
        assert_eq!(found.len(), 2);
        let a = &found["feat/a"];
        assert_eq!((a.number, a.state.as_str(), a.is_draft), (12, "open", true));
        assert_eq!(a.title, "Add the thing");
        assert_eq!(a.head_sha, "abc123");
        assert_eq!(a.base_ref, "release/next");
        assert!(!a.is_cross_repository);
        assert_eq!(a.url, "https://github.com/o/r/pull/12");
        assert_eq!(
            (
                a.checks.state.as_str(),
                a.checks.passed,
                a.checks.failed,
                a.checks.pending
            ),
            ("failing", 3, 1, 2)
        );
        let old = &found["old"];
        assert_eq!((old.number, old.state.as_str()), (7, "merged"));
        assert_eq!(old.checks.state, "none");
        assert!(!found.contains_key("feat/none"));
    }

    #[test]
    fn the_answer_carries_the_mergeable_state_when_there_is_one() {
        let node = |extra: Value| {
            let mut node = json!({"number": 1, "url": "u", "state": "OPEN"});
            node.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            parse_node(&node).unwrap()
        };
        for state in ["MERGEABLE", "CONFLICTING", "UNKNOWN"] {
            let pull = node(json!({ "mergeable": state }));
            assert_eq!(pull.mergeable.as_deref(), Some(state));
            assert_eq!(serde_json::to_value(&pull).unwrap()["mergeable"], state);
        }
        let none = node(json!({ "mergeable": null }));
        assert_eq!(none.mergeable, None);
        assert!(
            serde_json::to_value(&none)
                .unwrap()
                .get("mergeable")
                .is_none()
        );
    }

    #[test]
    fn a_closed_pull_request_counts_only_without_an_open_or_merged_one() {
        let node = |number: u64, state: &str| json!({"nodes": [{"number": number, "url": "u", "state": state}]});
        let none = json!({"nodes": []});
        let answer = json!({"data": {"repository": {
            "b0": node(1, "OPEN"), "c0": node(2, "CLOSED"),
            "b1": node(3, "MERGED"), "c1": node(4, "CLOSED"),
            "b2": none, "c2": node(5, "CLOSED"),
            "b3": none, "c3": none,
        }}});
        let found = parse_answer(&answer, &names(&["open", "merged", "closed", "none"])).unwrap();
        let pick = |branch: &str| (found[branch].number, found[branch].state.clone());
        assert_eq!(pick("open"), (1, "open".to_owned()));
        assert_eq!(pick("merged"), (3, "merged".to_owned()));
        assert_eq!(pick("closed"), (5, "closed".to_owned()));
        assert_eq!(found.len(), 3);
    }

    #[test]
    fn an_answer_without_a_repository_is_an_error() {
        let answer =
            json!({"data": {"repository": null}, "errors": [{"message": "Could not resolve"}]});
        assert_eq!(
            parse_answer(&answer, &names(&["x"])),
            Err(GhError::Other {
                message: "Could not resolve".into()
            })
        );
    }

    #[test]
    fn a_missing_gh_is_an_error_not_a_panic() {
        struct Broken;
        impl Runner for &Broken {
            fn gh(&self, _: &[String]) -> std::io::Result<crate::github::Output> {
                Err(std::io::ErrorKind::NotFound.into())
            }
            fn now(&self) -> std::time::Duration {
                std::time::Duration::from_secs(1)
            }
        }
        let cache = TestDir::new("poimen-branches-");
        let client = Client::new(&Broken, cache.to_path_buf());
        assert_eq!(
            load_repo(&client, &repo(), &names(&["feat/a"])),
            Err(GhError::GhMissing)
        );
    }
}
