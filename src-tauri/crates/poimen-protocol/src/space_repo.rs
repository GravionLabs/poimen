//! The repositories of a multi-repo task space (#1907, ADR 0029), set by `space.create` and kept
//! with the space.

use serde::{Deserialize, Serialize};

/// One repository of a multi-repo task: its worktree in the task folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceRepo {
    pub owner: String,
    pub repo: String,
    /// The worktree, `<folder>/<repo>` (or `<owner>-<repo>` when two repositories share a name).
    pub path: String,
    pub branch: String,
    /// The base the branch started from; for an existing branch, the base that was asked for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base: String,
}

impl SpaceRepo {
    /// Whether it names a repository, a worktree and a branch.
    pub fn is_valid(&self) -> bool {
        [&self.owner, &self.repo, &self.path, &self.branch]
            .iter()
            .all(|s| !s.trim().is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Space, SpaceCreate};
    use serde_json::json;

    #[test]
    fn the_repositories_of_a_space_are_optional_and_round_trip() {
        let old: Space = serde_json::from_value(json!({"id":"s1","name":"a","cwd":"/x"})).unwrap();
        assert_eq!(old.repos, []);
        assert_eq!(serde_json::to_value(&old).unwrap().get("repos"), None);

        let repos = json!([
            {"owner":"acme","repo":"api","path":"/t/x/api","branch":"feat/x","base":"main"},
            {"owner":"acme","repo":"web","path":"/t/x/web","branch":"feat/x"}
        ]);
        let wire = json!({"id":"s1","name":"x","cwd":"/t/x","tabs":[],"repos":repos});
        let space: Space = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(
            (space.repos[0].repo.as_str(), space.repos[0].base.as_str()),
            ("api", "main")
        );
        assert_eq!(space.repos[1].base, "");
        assert_eq!(serde_json::to_value(&space).unwrap(), wire);

        let old: SpaceCreate = serde_json::from_value(json!({"name":"a","cwd":"/x"})).unwrap();
        assert_eq!(old.repos, []);
        assert_eq!(serde_json::to_value(&old).unwrap().get("repos"), None);
        let with: SpaceCreate =
            serde_json::from_value(json!({"name":"x","cwd":"/t/x","repos":repos})).unwrap();
        assert!(with.repos.iter().all(SpaceRepo::is_valid));
        assert_eq!(serde_json::to_value(&with).unwrap()["repos"], repos);
    }

    #[test]
    fn a_repository_needs_every_field_but_the_base() {
        let repo = |owner: &str, path: &str| SpaceRepo {
            owner: owner.into(),
            repo: "api".into(),
            path: path.into(),
            branch: "feat/x".into(),
            base: String::new(),
        };
        assert!(repo("acme", "/t/x/api").is_valid());
        assert!(!repo("", "/t/x/api").is_valid());
        assert!(!repo("acme", " ").is_valid());
    }
}
