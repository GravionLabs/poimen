//! A commit fetched from `origin` under a ref of its own. `FETCH_HEAD` is one file per repository:
//! another fetch between writing and reading it names another commit.

use crate::remote_git;
use crate::sandbox_roots::Records;
use crate::worktree::{git_ok_with, git_with};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The temporary ref of one fetch; dropping it removes the ref.
pub(crate) struct FetchedRef<'a> {
    records: &'a Records,
    root: PathBuf,
    name: String,
}

impl<'a> FetchedRef<'a> {
    /// Fetches `source` of `origin` into `refs/poimen/fetch/<unique>` of the repository at `root`.
    pub(crate) fn fetch(records: &'a Records, root: &Path, source: &str) -> Result<Self, String> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        // Made before the fetch, so that one which failed half way leaves no ref either.
        let fetched = Self {
            records,
            root: root.to_owned(),
            name: format!("refs/poimen/fetch/{}-{time}-{count}", std::process::id()),
        };
        let refspec = format!("{source}:{}", fetched.name);
        // `--no-tags`: a fetch that stores a ref would otherwise bring tags along.
        remote_git::git_with(
            records,
            root,
            &["fetch", "--quiet", "--no-tags", "origin", "--", &refspec],
        )?;
        Ok(fetched)
    }

    /// The commit the fetched ref names; `None` when it is not one (a blob or a tree).
    pub(crate) fn commit(&self) -> Option<String> {
        let name = format!("{}^{{commit}}", self.name);
        git_with(
            self.records,
            &self.root,
            &["rev-parse", "--verify", "--quiet", &name],
        )
        .ok()
    }
}

impl Drop for FetchedRef<'_> {
    fn drop(&mut self) {
        // A ref that stays costs only its commit; the worktree matters more than an error here.
        git_ok_with(self.records, &self.root, &["update-ref", "-d", &self.name]);
    }
}
