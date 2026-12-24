//! `repo.ensure`, `repo.list` and `repo.clone`.

use serde_json::Value;

use crate::protocol::{
    RepoClone, RepoCloneResult, RepoEnsure, RepoEnsureResult, RepoList, RepoListResult, TaskIssue,
    WorktreeCreate, WorktreeCreateResult,
};
use crate::{Client, ClientError, LONG_REQUEST_TIMEOUT};

impl Client {
    /// `worktree.create`: the worktree of `issue` for task mode `mode` of the repository of
    /// `repo_dir` on the server's machine; waits up to [`LONG_REQUEST_TIMEOUT`].
    pub fn create_worktree(
        &self,
        repo_dir: &str,
        issue: TaskIssue,
        mode: &str,
    ) -> Result<WorktreeCreateResult, ClientError> {
        self.worktree_create(&WorktreeCreate {
            repo_dir: repo_dir.to_owned(),
            issue,
            mode: mode.to_owned(),
            ..WorktreeCreate::default()
        })
    }

    /// [`Client::create_worktree`] with all its parameters, also for a branch or a ref.
    pub fn worktree_create(
        &self,
        params: &WorktreeCreate,
    ) -> Result<WorktreeCreateResult, ClientError> {
        let params = serde_json::to_value(params).unwrap_or(Value::Null);
        let value = self.request_within("worktree.create", params, LONG_REQUEST_TIMEOUT)?;
        serde_json::from_value(value)
            .map_err(|e| ClientError::Protocol(format!("worktree.create: {e}")))
    }

    /// `repo.ensure`: the clone of `owner/repo` under the server's `reposDir`, cloned when absent
    /// and fetched when present; waits up to [`LONG_REQUEST_TIMEOUT`].
    pub fn ensure_repo(&self, owner: &str, repo: &str) -> Result<RepoEnsureResult, ClientError> {
        let params = serde_json::to_value(RepoEnsure {
            owner: owner.to_owned(),
            repo: repo.to_owned(),
        })
        .unwrap_or(Value::Null);
        let value = self.request_within("repo.ensure", params, LONG_REQUEST_TIMEOUT)?;
        serde_json::from_value(value)
            .map_err(|e| ClientError::Protocol(format!("repo.ensure: {e}")))
    }

    /// `repo.list`: the repositories of the source root at `path` and which are cloned; waits up
    /// to [`LONG_REQUEST_TIMEOUT`] (the provider's CLI answers).
    pub fn list_repos(&self, path: &str) -> Result<RepoListResult, ClientError> {
        let params = serde_json::to_value(RepoList {
            path: path.to_owned(),
        })
        .unwrap_or(Value::Null);
        let value = self.request_within("repo.list", params, LONG_REQUEST_TIMEOUT)?;
        serde_json::from_value(value).map_err(|e| ClientError::Protocol(format!("repo.list: {e}")))
    }

    /// `repo.clone`: the repository `name` of the source root at `path`, cloned to
    /// `<root>/<folder>`; waits up to [`LONG_REQUEST_TIMEOUT`].
    pub fn clone_repo(&self, path: &str, name: &str) -> Result<RepoCloneResult, ClientError> {
        let params = serde_json::to_value(RepoClone {
            path: path.to_owned(),
            name: name.to_owned(),
        })
        .unwrap_or(Value::Null);
        let value = self.request_within("repo.clone", params, LONG_REQUEST_TIMEOUT)?;
        serde_json::from_value(value).map_err(|e| ClientError::Protocol(format!("repo.clone: {e}")))
    }
}
