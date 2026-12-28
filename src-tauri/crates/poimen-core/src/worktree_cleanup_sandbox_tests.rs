//! "Clean up merged tasks" where a sandboxed agent wrote a worktree.

use super::cleanup_tests::FakeBackend;
use super::tests::Fixture;
use super::*;
use crate::sandbox_roots::{Roots, load_from, record};

/// The trusted `teardown` starts files of the worktree, and a cleanup command git: neither runs
/// where a sandboxed agent could write.
#[test]
fn nothing_of_a_worktree_a_sandboxed_agent_wrote_runs_in_the_cleanup() {
    let f = Fixture::new(true);
    let (theirs, own) = (f.task(7), f.task(8));
    let settings = f.base.join("settings");
    let roots = Roots {
        common: vec![f.repo.join(".git")],
        write: vec![theirs.clone(), f.repo.join(".git")],
    };
    record(&settings, &theirs, roots, Vec::new()).unwrap();
    let ran = f.base.join("ran");
    let line = format!("basename \"$PWD\" >> '{}'", ran.display());
    let text = serde_json::json!({ "teardown": line }).to_string();
    std::fs::create_dir_all(f.repo.join(".poimen")).unwrap();
    std::fs::write(f.repo.join(".poimen/config.json"), &text).unwrap();
    let root = f.repo.to_string_lossy().into_owned();
    let trusted = [(root, crate::trust::sha256_hex(&text))].into();
    let clean = |modes: &crate::tasks::TaskModes| {
        let merged = Fixture::merged(&[7, 8]);
        let spaces = FakeBackend::default();
        let trust = crate::trust::Trust {
            projects: &trusted,
            records: &load_from(&settings),
        };
        cleanup_merged(&f.repo, &merged, modes, trust, &spaces, None, false).unwrap()
    };
    let report = clean(&crate::tasks::TaskModes::default());
    let removed: Vec<_> = report.removed.iter().map(|r| r.pr).collect();
    assert_eq!(removed, [108], "{report:?}");
    assert!(report.left[0].reason.contains("teardown did not run"));
    assert!(theirs.exists() && !own.exists());
    let name = own.file_name().unwrap().to_string_lossy();
    assert_eq!(std::fs::read_to_string(&ran).unwrap(), format!("{name}\n"));

    std::fs::remove_dir_all(f.repo.join(".poimen")).unwrap();
    std::fs::remove_file(&ran).unwrap();
    let mut modes = crate::tasks::TaskModes::default();
    modes.modes[0].cleanup = Some(crate::tasks::CommandSpec::Shell(line));
    let report = clean(&modes);
    assert!(
        report.left[0].reason.contains("cleanup command"),
        "{report:?}"
    );
    assert!(theirs.exists() && !ran.exists());
}
