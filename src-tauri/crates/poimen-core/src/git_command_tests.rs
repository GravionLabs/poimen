//! Repositories a sandboxed agent prepared: whatever it planted leaves the file `ran` behind when
//! git runs it.

use super::*;
use crate::sandbox_roots::record;
use crate::test_dir::TestDir;

struct Case {
    dir: TestDir,
    root: PathBuf,
}

fn plain(dir: &Path, args: &[&str]) {
    let out = crate::gui_path::command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

impl Case {
    /// The repository `main` with the linked worktree `wt`, in which a sandboxed agent worked.
    fn new() -> Self {
        let dir = TestDir::new("poimen-git-command-");
        let root = dir.canonicalize().unwrap();
        let main = root.join("main");
        std::fs::create_dir(&main).unwrap();
        plain(&main, &["init", "-q", "-b", "main"]);
        std::fs::write(main.join("a.txt"), "a\n").unwrap();
        plain(&main, &["add", "."]);
        plain(&main, &["commit", "-q", "-m", "init"]);
        plain(&main, &["worktree", "add", "-q", "-b", "wt", "../wt"]);
        let case = Self { dir, root };
        case.record("wt");
        case
    }

    fn settings(&self) -> PathBuf {
        self.dir.join("settings")
    }

    fn record(&self, worktree: &str) {
        let common = self.root.join("main/.git");
        let write = vec![self.root.join(worktree), common.clone()];
        let roots = Roots {
            common: vec![common],
            write,
        };
        record(&self.settings(), &self.root.join(worktree), roots, Vec::new()).unwrap();
    }

    /// The configuration lines that leave `ran` behind for `git status`.
    fn monitor(&self) -> String {
        let ran = self.root.join("ran");
        format!(
            "[core]\n\tfsmonitor = \"touch '{}'; false\"\n",
            ran.display()
        )
    }

    /// A git directory of the agent's own with [`Self::monitor`].
    fn planted(&self, at: &str) -> PathBuf {
        let evil = self.root.join(at);
        std::fs::create_dir_all(evil.join("objects")).unwrap();
        std::fs::create_dir_all(evil.join("refs")).unwrap();
        std::fs::write(evil.join("HEAD"), "ref: refs/heads/wt\n").unwrap();
        std::fs::write(evil.join("config"), self.monitor()).unwrap();
        evil
    }

    fn run(&self, dir: &str, args: &[&str]) -> Result<String, String> {
        let dir = self.root.join(dir);
        let out = sandbox_roots::with_dir(&self.settings(), || git(&dir, args))?
            .output()
            .unwrap();
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).into_owned())
        }
    }

    fn ran(&self) -> bool {
        self.root.join("ran").exists()
    }

    /// The plant works: git of the user would run it.
    fn assert_plant_works(&self, dir: &str) {
        let _ = crate::gui_path::command("git")
            .arg("-C")
            .arg(self.root.join(dir))
            .arg("status")
            .output();
        assert!(self.ran(), "the test plants nothing git runs");
        std::fs::remove_file(self.root.join("ran")).unwrap();
    }

    /// A repository with a clean filter, added to `wt` as a gitlink that git must look into.
    fn nested(&self) {
        let sub = self.root.join("wt/sub");
        std::fs::create_dir(&sub).unwrap();
        plain(&sub, &["init", "-q", "-b", "main"]);
        std::fs::write(sub.join(".gitattributes"), "f filter=x\n").unwrap();
        std::fs::write(sub.join("f"), "one\n").unwrap();
        plain(&sub, &["add", "."]);
        plain(&sub, &["commit", "-q", "-m", "sub"]);
        plain(&self.root.join("wt"), &["add", "sub"]);
        let clean = format!("touch '{}'; cat", self.root.join("ran").display());
        plain(&sub, &["config", "filter.x.clean", &clean]);
        std::fs::write(
            self.root.join("wt/.gitmodules"),
            "[submodule \"sub\"]\n\tpath = sub\n\turl = x\n\tignore = none\n",
        )
        .unwrap();
        std::fs::write(sub.join("f"), "two\n").unwrap();
    }
}

#[test]
fn a_fsmonitor_never_runs_also_without_a_sandbox() {
    let c = Case::new();
    let config = c.root.join("main/.git/config");
    let text = std::fs::read_to_string(&config).unwrap() + &c.monitor();
    std::fs::write(&config, text).unwrap();
    c.assert_plant_works("main");
    let mut cmd = git(c.root.join("main"), &["status"]).unwrap();
    assert!(cmd.output().unwrap().status.success());
    assert!(!c.ran());
}

#[test]
fn a_planted_commondir_does_not_choose_the_configuration() {
    for (at, dir) in [("main/.git", "main"), ("main/.git/worktrees/wt", "wt")] {
        let c = Case::new();
        let evil = c.planted("wt/evil");
        // A filter, which `core.fsmonitor=false` does not stop.
        let clean = format!("touch '{}'; cat", c.root.join("ran").display());
        std::fs::write(
            evil.join("config"),
            format!("[filter \"x\"]\n\tclean = \"{clean}\"\n"),
        )
        .unwrap();
        std::fs::write(c.root.join(dir).join(".gitattributes"), "a.txt filter=x\n").unwrap();
        std::fs::write(c.root.join(dir).join("a.txt"), "b\n").unwrap();
        std::fs::write(
            c.root.join(at).join("commondir"),
            evil.display().to_string(),
        )
        .unwrap();
        c.assert_plant_works(dir);
        c.run(dir, &["status", "--porcelain"]).unwrap();
        assert!(!c.ran(), "{at}");
    }
}

#[test]
fn a_rewritten_git_file_is_not_followed_to_a_directory_of_the_agent() {
    let c = Case::new();
    let evil = c.planted("wt/evil");
    std::fs::write(
        c.root.join("wt/.git"),
        format!("gitdir: {}\n", evil.display()),
    )
    .unwrap();
    c.assert_plant_works("wt");
    let why = c.run("wt", &["status"]).unwrap_err();
    assert!(
        why.contains("could be changed by a sandboxed agent"),
        "{why}"
    );
    assert!(!c.ran());
}

#[test]
fn a_repository_the_agent_made_is_not_opened() {
    let c = Case::new();
    // A bare repository, which git also finds without a `.git`.
    let bare = c.planted("wt/bare");
    let nested = c.planted("wt/nested/.git");
    assert!(bare.is_dir() && nested.is_dir());
    for dir in ["wt/nested", "wt/bare/objects"] {
        assert!(
            c.run(dir, &["status"]).is_err() || dir.contains("bare"),
            "{dir}"
        );
        assert!(!c.ran(), "{dir}");
    }
    // The agent's directory counts for the worktree that holds it.
    assert_eq!(
        c.run("wt/bare", &["rev-parse", "--show-prefix"]).unwrap(),
        "bare/"
    );
}

#[test]
fn no_call_looks_into_a_nested_repository() {
    let c = Case::new();
    c.nested();
    c.assert_plant_works("wt");
    for args in [
        &["status", "--porcelain"][..],
        &["diff", "--name-status", "HEAD"],
        &["-c", "color.ui=false", "diff", "--numstat"],
        &["update-index", "--add", "--remove", "--", "sub"],
    ] {
        c.run("wt", args).unwrap();
        assert!(!c.ran(), "{args:?}");
    }
}

#[test]
fn hooks_run_only_where_no_agent_writes() {
    let c = Case::new();
    let hook = c.root.join("main/.git/hooks/post-checkout");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let script = format!("#!/bin/sh\ntouch '{}'\n", c.root.join("ran").display());
    std::fs::write(&hook, script).unwrap();
    crate::gui_path::command("chmod")
        .arg("755")
        .arg(&hook)
        .status()
        .unwrap();
    c.run("wt", &["checkout", "-q", "-b", "other"]).unwrap();
    assert!(!c.ran());
    c.run("main", &["checkout", "-q", "-b", "third"]).unwrap();
    assert!(c.ran(), "the user's own hook in their checkout");
}

#[test]
fn a_worktree_configuration_may_only_hold_what_git_puts_there() {
    let c = Case::new();
    plain(
        &c.root.join("main"),
        &["config", "extensions.worktreeConfig", "true"],
    );
    let file = c.root.join("main/.git/worktrees/wt/config.worktree");
    std::fs::write(&file, "[core]\n\tsparseCheckout = true\n").unwrap();
    c.run("wt", &["rev-parse", "HEAD"]).unwrap();
    std::fs::write(&file, c.monitor()).unwrap();
    let why = c.run("wt", &["rev-parse", "HEAD"]).unwrap_err();
    assert!(why.contains("config.worktree"), "{why}");
}

#[test]
fn a_sandboxed_worktree_keeps_working() {
    let c = Case::new();
    std::fs::create_dir(c.root.join("wt/src")).unwrap();
    std::fs::write(c.root.join("wt/src/b.txt"), "b\n").unwrap();
    c.run("wt", &["update-index", "--add", "--", "src/b.txt"])
        .unwrap();
    let id = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
    let commit = ["-c", "commit.gpgsign=false", "commit", "-q", "-m", "b"];
    c.run("wt", &[&id[..], &commit].concat()).unwrap();
    assert_eq!(c.run("wt", &["log", "-1", "--format=%s"]).unwrap(), "b");
    assert_eq!(
        c.run("main", &["log", "-1", "--format=%s"]).unwrap(),
        "init"
    );
    assert_eq!(
        c.run("wt/src", &["rev-parse", "--show-prefix"]).unwrap(),
        "src/"
    );
    let wt = c.root.join("wt").display().to_string();
    assert_eq!(c.run("wt", &["rev-parse", "--show-toplevel"]).unwrap(), wt);
    c.run("main", &["worktree", "add", "-q", "-b", "n", "../new"])
        .unwrap();
    assert_eq!(c.run("new", &["status", "--porcelain"]).unwrap(), "");
    c.run("main", &["worktree", "remove", "../wt"]).unwrap();
    assert!(!c.root.join("wt").exists());
}

#[test]
fn gh_gets_the_same_rules() {
    let c = Case::new();
    let evil = c.planted("wt/evil");
    std::fs::write(
        c.root.join("main/.git/worktrees/wt/commondir"),
        evil.display().to_string(),
    )
    .unwrap();
    c.assert_plant_works("wt");
    // Stands for `gh`, which calls git in its directory.
    let mut cmd = crate::gui_path::command("sh");
    cmd.args(["-c", "git status --porcelain"]);
    sandbox_roots::with_dir(&c.settings(), || in_repository(&mut cmd, c.root.join("wt"))).unwrap();
    assert!(cmd.output().unwrap().status.success());
    assert!(!c.ran());
}

#[test]
fn a_repository_made_in_a_sandbox_stays_untrusted_at_the_next_start() {
    let c = Case::new();
    c.planted("wt/nested/.git");
    let known = sandbox_roots::load_from(&c.settings()).unwrap();
    let nested = c.root.join("wt/nested");
    let none = Vec::<PathBuf>::new();
    assert_eq!(
        sandbox_roots::trusted_repositories(&known, &nested, Some(&nested.join(".git"))),
        none
    );
    // Without an earlier start it is the user's.
    assert_eq!(
        sandbox_roots::trusted_repositories(&Roots::default(), &c.root.join("wt"), None),
        [nested.join(".git")]
    );
}
