//! Stacked pull requests (#1341): the head branches of the open pull requests a new pull request
//! can be stacked on. Nothing is stored; they come from `gh pr list`.

use serde::Serialize;
use serde_json::Value;

use crate::github::Repo;
use crate::pull_request::valid_ref;

/// The head branch of an open pull request: a branch another one can be stacked on (#1341).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StackBase {
    pub number: u64,
    pub branch: String,
}

/// `gh pr list` argv for the head branches of all open pull requests.
pub(crate) fn heads_argv(repo: &Repo) -> Vec<String> {
    [
        "pr",
        "list",
        "--state",
        "open",
        "--json",
        "number,headRefName,isCrossRepository",
        "--limit",
        "100",
        "-R",
        &format!("{}/{}", repo.owner, repo.name),
    ]
    .map(String::from)
    .to_vec()
}

/// The open pull requests as stack bases, without the pull requests of `own` itself.
pub(crate) fn parse_heads(body: &str, own: &str) -> Vec<StackBase> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|p| {
            // A fork's head branch does not exist in the repository.
            if p.get("isCrossRepository")?.as_bool()? {
                return None;
            }
            Some(StackBase {
                number: p.get("number")?.as_u64()?,
                branch: p.get("headRefName")?.as_str()?.to_owned(),
            })
        })
        .filter(|b| b.branch != own && valid_ref(&b.branch))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> Repo {
        Repo {
            host: "github.com".into(),
            owner: "o".into(),
            name: "n".into(),
        }
    }

    #[test]
    fn heads_list_the_other_open_pull_requests_as_stack_bases() {
        let body = r#"[{"number":4,"headRefName":"feat/lower","isCrossRepository":false},
            {"number":5,"headRefName":"feat/top","isCrossRepository":false},{"number":6,"headRefName":"-x","isCrossRepository":false},
            {"number":7,"headRefName":"main","isCrossRepository":true}]"#;
        assert_eq!(
            parse_heads(body, "feat/top"),
            vec![StackBase {
                number: 4,
                branch: "feat/lower".into()
            }]
        );
        assert!(parse_heads("nope", "feat/top").is_empty());
        assert!(heads_argv(&repo()).contains(&"number,headRefName,isCrossRepository".to_owned()));
    }
}
