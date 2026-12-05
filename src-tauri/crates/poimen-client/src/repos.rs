//! `repo.ensure`, `repo.list` and `repo.clone`.

use serde_json::Value;

use crate::protocol::{
    RepoClone, RepoCloneResult, RepoEnsure, RepoEnsureResult, RepoList, RepoListResult,
};
use crate::{Client, ClientError, LONG_REQUEST_TIMEOUT};

impl Client {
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
