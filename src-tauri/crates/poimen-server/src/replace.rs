//! What a server asks its outside with, replaced by tests so none needs the network or a tool.

use std::sync::Arc;

use crate::{Server, limits, repos};

impl Server {
    /// Replaces the `gh` that `repo.ensure` clones with (tests map `gh repo clone` onto a local
    /// origin, so they need no network).
    pub fn set_gh(&self, gh: Arc<dyn repos::Gh>) {
        *self.shared.gh.write().unwrap_or_else(|e| e.into_inner()) = gh;
    }

    /// Replaces where the limit readings come from (#1509; tests, no network).
    pub fn set_limit_source(&self, source: Arc<dyn limits::LimitSource>) {
        *self
            .shared
            .limits
            .source
            .write()
            .unwrap_or_else(|e| e.into_inner()) = source;
    }

    /// Replaces the `az` that `repo.list` and `repo.clone` list Azure DevOps with (tests).
    pub fn set_az(&self, az: Arc<dyn poimen_core::azure_devops::Runner + Send + Sync>) {
        *self.shared.az.write().unwrap_or_else(|e| e.into_inner()) = az;
    }

    /// Replaces the `git` that `repo.clone` clones Azure DevOps repositories with (tests).
    pub fn set_git(&self, git: Arc<dyn poimen_core::repo_list::GitRunner>) {
        *self.shared.git.write().unwrap_or_else(|e| e.into_inner()) = git;
    }

    /// Replaces what `terminal.list` reads processes and ports with (tests).
    #[cfg(test)]
    pub(crate) fn set_readers(&self, readers: Arc<dyn crate::memory::Readers>) {
        *self
            .shared
            .readers
            .write()
            .unwrap_or_else(|e| e.into_inner()) = readers;
    }
}
