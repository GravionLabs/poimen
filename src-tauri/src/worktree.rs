//! The worktree rules live in `poimen_core::worktree`; the app adds the cleanup over its `Backend`.

use crate::backend::SpaceBackend;
use poimen_core::snapshot::Snapshot;
use poimen_core::worktree::Spaces;
pub use poimen_core::worktree::*;

/// The spaces of the running backend as the spaces the cleanup may close (`cleanup_merged`).
pub struct BackendSpaces<'a>(pub &'a dyn SpaceBackend);

impl Spaces for BackendSpaces<'_> {
    fn view(&self) -> Result<Snapshot, String> {
        self.0.snapshot()
    }

    fn close_space(&self, id: &str) -> Result<(), String> {
        self.0.close_space(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend_fake::FakeBackend;
    use poimen_core::snapshot::Terminal;

    #[test]
    fn the_backend_snapshot_and_close_reach_the_cleanup() {
        let backend = FakeBackend::default();
        backend.snapshot.lock().unwrap().terminals = vec![Terminal {
            space_id: "w2".into(),
            cwd: Some("/elsewhere".into()),
            ..Terminal::default()
        }];
        let spaces = BackendSpaces(&backend);
        assert_eq!(spaces.view().unwrap().terminals[0].space_id, "w2");
        spaces.close_space("w2").unwrap();
        assert!(
            backend
                .calls()
                .iter()
                .any(|c| c.starts_with("close_space w2"))
        );
        backend.fail_on("close_space");
        assert_eq!(spaces.close_space("w2"), Err("boom".into()));
    }
}
