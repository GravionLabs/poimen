//! Worktrees whose repository a sandboxed agent wrote: what it planted leaves the file `ran`
//! behind when git runs it.

use super::*;
use crate::sandbox_roots::{Roots, load_from, record};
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
        let records = load_from(&self.root.join("settings"));
        remove_worktree(&records, &self.root.join("main"), &path)
    }

    /// Makes git take the configuration of the agent for the worktree `name`.
    fn plant(&self, name: &str) {
        // A copy, so git finds the same commits there.
        let evil = self.root.join("wt/evil");
        let common = self.root.join("main/.git");
        let copied = crate::test_env::command("cp", &self.root)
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

/// The worktree `later` with an ignored file, which no status shows.
fn with_ignored(c: &Case) -> PathBuf {
    let later = c.root.join("later");
    std::fs::write(c.root.join("main/.git/info/exclude"), ".env\n").unwrap();
    std::fs::write(later.join(".env"), "KEY=1").unwrap();
    later
}

#[test]
fn a_link_in_the_place_of_a_worktree_removes_no_other_one() {
    let c = Case::new();
    let later = with_ignored(&c);
    let wt = c.root.join("wt");
    std::fs::rename(&wt, c.root.join("away")).unwrap();
    std::os::unix::fs::symlink(&later, &wt).unwrap();
    let error = c.remove("wt").unwrap_err();
    assert!(error.contains("over a link"), "{error}");
    assert!(later.join(".env").exists() && c.admin("later").exists());
    assert!(c.root.join("away/a.txt").exists() && c.admin("wt").exists());
}

/// `later` at `<root>/<dir>/later`, moved there by git.
fn moved(c: &Case, dir: &str) -> PathBuf {
    let later = with_ignored(c);
    let dir = c.root.join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let to = dir.join("later");
    let args = [
        "worktree",
        "move",
        later.to_str().unwrap(),
        to.to_str().unwrap(),
    ];
    run(&c.root.join("main"), &args);
    to
}

#[test]
fn a_link_of_the_user_above_a_worktree_does_not_keep_it() {
    let c = Case::new();
    let later = moved(&c, "real");
    std::os::unix::fs::symlink(c.root.join("real"), c.root.join("linked")).unwrap();
    c.remove("linked/later").unwrap();
    assert!(!later.exists() && !c.admin("later").exists());
    assert!(c.root.join("wt/a.txt").exists() && c.admin("wt").exists());
}

#[test]
fn a_link_an_agent_could_have_made_above_a_worktree_keeps_it() {
    let c = Case::new();
    let later = moved(&c, "real");
    // `wt` is where the agent writes.
    std::os::unix::fs::symlink(c.root.join("real"), c.root.join("wt/linked")).unwrap();
    for path in ["wt/linked/later", "WT/linked/later"] {
        assert!(c.remove(path).is_err());
        assert!(later.join(".env").exists() && c.admin("later").exists());
    }
}

#[test]
fn a_link_above_two_worktrees_of_one_name_removes_neither() {
    let c = Case::new();
    let later = moved(&c, "real");
    // git lists `wt` at `linked/later`; the link was put in the place of that folder.
    let linked = c.root.join("linked");
    std::fs::create_dir(&linked).unwrap();
    let (wt, at) = (c.root.join("wt"), linked.join("later"));
    let args = [
        "worktree",
        "move",
        wt.to_str().unwrap(),
        at.to_str().unwrap(),
    ];
    run(&c.root.join("main"), &args);
    std::fs::rename(&linked, c.root.join("away")).unwrap();
    std::os::unix::fs::symlink(c.root.join("real"), &linked).unwrap();
    let error = c.remove("linked/later").unwrap_err();
    assert!(error.contains("belongs to another worktree"), "{error}");
    assert!(later.join(".env").exists() && c.admin("later").exists());
    assert!(c.root.join("away/later/a.txt").exists() && c.admin("wt").exists());
}

#[test]
fn another_spelling_of_the_same_place_does_not_keep_a_worktree() {
    let c = Case::new();
    // Only where the file system ignores case.
    let same = c.root.join("LATER").exists();
    assert_eq!(c.remove("LATER").is_ok(), same);
    assert_eq!(c.root.join("later").exists(), !same);
    assert_eq!(c.admin("later").exists(), !same);
}

#[test]
fn a_worktree_listed_with_a_relative_path_is_removed() {
    let c = Case::new();
    let back = c.admin("later").join("gitdir");
    std::fs::write(back, "../../../../later/.git\n").unwrap();
    std::fs::write(
        c.root.join("later/.git"),
        "gitdir: ../main/.git/worktrees/later\n",
    )
    .unwrap();
    c.remove("later").unwrap();
    assert!(!c.root.join("later").exists() && !c.admin("later").exists());
    assert!(c.admin("wt").exists());
}

#[test]
fn a_worktree_git_lists_at_another_place_is_kept() {
    let c = Case::new();
    let later = with_ignored(&c);
    // Only the entry says so; `.git` of the worktree and its git directory fit.
    let back = c.admin("later").join("gitdir");
    std::os::unix::fs::symlink(&later, c.root.join("link")).unwrap();
    let listed = c.root.join("link/.git").display().to_string();
    std::fs::write(&back, format!("{listed}\n")).unwrap();
    let error = c.remove("later").unwrap_err();
    assert!(error.contains("belongs to another worktree"), "{error}");
    assert!(later.join(".env").exists() && c.admin("later").exists());
}

#[test]
fn a_worktree_of_another_repository_is_kept() {
    let c = Case::new();
    let later = with_ignored(&c);
    let other = c.root.join("other");
    std::fs::create_dir(&other).unwrap();
    run(&other, &["init", "-q", "-b", "main"]);
    let records = load_from(&c.root.join("settings"));
    let error = remove_worktree(&records, &other, later.to_str().unwrap()).unwrap_err();
    assert!(error.contains("another repository"), "{error}");
    assert!(later.join(".env").exists() && c.admin("later").exists());
}

#[test]
fn the_repository_of_a_submodule_that_was_taken_out_is_kept() {
    let c = Case::new();
    let head = c.admin("later").join("modules/sub/HEAD");
    std::fs::create_dir_all(head.parent().unwrap()).unwrap();
    std::fs::write(&head, "ref: refs/heads/main\n").unwrap();
    let error = c.remove("later").unwrap_err();
    assert!(error.contains("submodule"), "{error}");
    assert!(head.exists() && c.root.join("later/a.txt").exists());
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
