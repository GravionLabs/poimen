//! Worktrees whose repository a sandboxed agent wrote: what it planted leaves the file `ran`
//! behind when git runs it.

use super::*;
use crate::sandbox_roots::{Roots, record, with_dir};
use crate::test_dir::TestDir;
use crate::worktree::tests::run;
use std::path::PathBuf;

struct Case {
    _dir: TestDir,
    root: PathBuf,
}

impl Case {
    /// `main` with the linked worktrees `wt`, in which an agent worked, and `later`, which was made
    /// while it ran.
    fn new() -> Self {
        let dir = TestDir::new("poimen-worktree-remove-");
        let root = dir.canonicalize().unwrap();
        let main = root.join("main");
        std::fs::create_dir(&main).unwrap();
        run(&main, &["init", "-q", "-b", "main"]);
        std::fs::write(main.join("a.txt"), "a\n").unwrap();
        std::fs::write(main.join(".gitattributes"), "a.txt filter=x\n").unwrap();
        run(&main, &["add", "."]);
        run(&main, &["commit", "-q", "-m", "init"]);
        for name in ["wt", "later"] {
            let path = root.join(name).display().to_string();
            run(&main, &["worktree", "add", "-q", "-b", name, &path]);
        }
        let common = main.join(".git");
        let roots = Roots {
            write: vec![root.join("wt"), common.clone()],
            common: vec![common],
        };
        record(&root.join("settings"), &root.join("wt"), roots, Vec::new()).unwrap();
        Self { _dir: dir, root }
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        let path = self.root.join(name).display().to_string();
        with_dir(&self.root.join("settings"), || {
            remove_worktree(&self.root.join("main"), &path)
        })
    }

    /// Makes git take the configuration of the agent for the worktree `name`.
    fn plant(&self, name: &str) {
        // A copy, so git finds the same commits there.
        let evil = self.root.join("wt/evil");
        let common = self.root.join("main/.git");
        let copied = crate::gui_path::command("cp")
            .arg("-R")
            .args([&common, &evil])
            .status();
        assert!(copied.unwrap().success());
        let clean = format!("touch '{}'; cat", self.root.join("ran").display());
        run(&evil, &["config", "filter.x.clean", &clean]);
        let commondir = self.admin(name).join("commondir");
        std::fs::write(commondir, evil.display().to_string()).unwrap();
        // As new as the index, so git reads the file.
        std::fs::write(self.root.join(name).join("a.txt"), "a\n").unwrap();
    }

    fn admin(&self, name: &str) -> PathBuf {
        self.root.join("main/.git/worktrees").join(name)
    }
}

#[test]
fn a_removal_runs_nothing_an_agent_configured() {
    let c = Case::new();
    c.plant("later");
    c.remove("later").unwrap();
    assert!(!c.root.join("ran").exists());
    assert!(!c.root.join("later").exists());
}

#[test]
fn a_removal_checks_the_configuration_of_the_worktree_itself() {
    let c = Case::new();
    let main = c.root.join("main");
    run(&main, &["config", "extensions.worktreeConfig", "true"]);
    let file = c.admin("later").join("config.worktree");
    let clean = format!("touch '{}'; cat", c.root.join("ran").display());
    let file = file.to_str().unwrap();
    run(&main, &["config", "--file", file, "filter.x.clean", &clean]);
    // As new as the index, so git reads the file.
    std::fs::write(c.root.join("later/a.txt"), "a\n").unwrap();
    let error = c.remove("later").unwrap_err();
    assert!(!c.root.join("ran").exists());
    assert!(error.contains("config.worktree"), "{error}");
    assert!(c.root.join("later/a.txt").exists());
}

#[test]
fn a_clean_worktree_goes_with_its_git_directory_and_the_others_stay() {
    let c = Case::new();
    // git lists a worktree that is not there for the moment, and so it is not pruned.
    std::fs::rename(c.root.join("later"), c.root.join("away")).unwrap();
    c.remove("wt").unwrap();
    assert!(!c.root.join("wt").exists() && !c.admin("wt").exists());
    assert!(c.admin("later").exists());
    std::fs::rename(c.root.join("away"), c.root.join("later")).unwrap();
    c.remove("later").unwrap();
    assert!(!c.root.join("main/.git/worktrees").exists());
    let listed = run(&c.root.join("main"), &["worktree", "list", "--porcelain"]);
    assert_eq!(listed.matches("worktree ").count(), 1, "{listed}");
}

#[test]
fn whatever_git_keeps_is_kept() {
    let c = Case::new();
    let wt = c.root.join("wt");
    let kept = |why: &str| {
        let error = c.remove("wt").unwrap_err();
        assert!(error.contains(why), "{error}");
        assert!(wt.join("a.txt").exists());
    };
    run(
        &c.root.join("main"),
        &["config", "status.showUntrackedFiles", "no"],
    );
    std::fs::write(wt.join("new"), "x").unwrap();
    kept("uncommitted or untracked");
    std::fs::remove_file(wt.join("new")).unwrap();

    run(
        &c.root.join("main"),
        &["worktree", "lock", wt.to_str().unwrap()],
    );
    kept("locked");
    run(
        &c.root.join("main"),
        &["worktree", "unlock", wt.to_str().unwrap()],
    );

    let commit = run(&wt, &["rev-parse", "HEAD"]);
    let link = format!("160000,{commit},sub");
    run(&wt, &["update-index", "--add", "--cacheinfo", &link]);
    kept("submodule");
    run(&wt, &["rm", "-q", "--cached", "sub"]);

    // Its `.git` names the git directory of another worktree.
    let own = std::fs::read(wt.join(".git")).unwrap();
    std::fs::copy(c.root.join("later/.git"), wt.join(".git")).unwrap();
    kept("belongs to another worktree");
    std::fs::write(wt.join(".git"), own).unwrap();

    assert!(c.remove("main").unwrap_err().contains("the main worktree"));
    c.remove("wt").unwrap();
}
