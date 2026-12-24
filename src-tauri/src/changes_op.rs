//! A merge, rebase, cherry-pick or revert in progress in a worktree (#1329): detected from the
//! git directory, aborted or continued through `changes_git::run_git_env` (argv only).

use std::path::Path;
use std::time::Duration;

use serde::Serialize;

use crate::changes::validate;
use crate::changes_git::run_git_env;
use crate::git::run_bytes;

const TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

impl Kind {
    /// The name in sentences.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Merge => "merge",
            Kind::Rebase => "rebase",
            Kind::CherryPick => "cherry-pick",
            Kind::Revert => "revert",
        }
    }

    /// The git subcommand.
    fn command(self) -> &'static str {
        self.label()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Operation {
    pub kind: Kind,
    /// Rebase only: the step being applied and the number of steps.
    pub step: Option<u32>,
    pub total: Option<u32>,
    /// Unmerged files are left, so Continue would fail.
    pub conflicts: bool,
}

/// A path of the git directory (`rev-parse --git-path`, right for linked worktrees too).
fn git_path(top: &str, name: &str) -> Option<std::path::PathBuf> {
    let out = run_bytes(top, &["rev-parse", "--git-path", name]).ok()?;
    let p = std::path::PathBuf::from(String::from_utf8_lossy(&out).trim());
    Some(if p.is_absolute() {
        p
    } else {
        Path::new(top).join(p)
    })
}

fn number(top: &str, name: &str) -> Option<u32> {
    std::fs::read_to_string(git_path(top, name)?)
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub(crate) fn detect(top: &str) -> Option<Operation> {
    let exists = |n: &str| git_path(top, n).is_some_and(|p| p.exists());
    let (kind, step, total) = if exists("rebase-merge") {
        (
            Kind::Rebase,
            number(top, "rebase-merge/msgnum"),
            number(top, "rebase-merge/end"),
        )
    } else if exists("rebase-apply") {
        (
            Kind::Rebase,
            number(top, "rebase-apply/next"),
            number(top, "rebase-apply/last"),
        )
    } else if exists("MERGE_HEAD") {
        (Kind::Merge, None, None)
    } else if exists("CHERRY_PICK_HEAD") {
        (Kind::CherryPick, None, None)
    } else if exists("REVERT_HEAD") {
        (Kind::Revert, None, None)
    } else {
        return None;
    };
    let conflicts = run_bytes(top, &["diff", "--name-only", "--diff-filter=U", "-z"])
        .map(|b| !b.is_empty())
        .unwrap_or(false);
    Some(Operation {
        kind,
        step,
        total,
        conflicts,
    })
}

fn in_progress(top: &str) -> Result<Operation, String> {
    detect(top).ok_or_else(|| "No merge, rebase, cherry-pick or revert is in progress".to_owned())
}

fn abort_in(top: &str) -> Result<String, String> {
    let op = in_progress(top)?;
    let flag = ["--abort"];
    let args = [op.kind.command(), flag[0]];
    run_git_env(top, &args, TIMEOUT, "abort", &[])
}

fn continue_in(top: &str) -> Result<String, String> {
    let op = in_progress(top)?;
    if op.conflicts {
        return Err("Resolve and stage the conflicting files first".into());
    }
    let args = [op.kind.command(), "--continue"];
    // `true` as the editor keeps the prepared message and never opens one.
    run_git_env(top, &args, TIMEOUT, "continue", &[("GIT_EDITOR", "true")])
}

pub fn abort(dir: &str, home: Option<&Path>) -> Result<String, String> {
    abort_in(&validate(dir, home)?)
}

pub fn continue_op(dir: &str, home: Option<&Path>) -> Result<String, String> {
    continue_in(&validate(dir, home)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::path::PathBuf;

    fn git_raw(dir: &Path, args: &[&str]) -> std::process::Output {
        crate::test_env::command("git", dir)
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap()
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = git_raw(dir, args);
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// `main` and `topic` both change `a.txt` (a conflict) and `topic` has a second commit.
    struct Repo {
        _dir: TestDir,
        app: PathBuf,
    }

    impl Repo {
        fn new() -> Self {
            let dir = TestDir::new("poimen-changes-op-");
            let app = dir.join("app");
            std::fs::create_dir_all(&app).unwrap();
            git(&app, &["init", "-b", "main"]);
            for (k, v) in [
                ("user.name", "t"),
                ("user.email", "t@example.com"),
                ("commit.gpgsign", "false"),
            ] {
                git(&app, &["config", k, v]);
            }
            let commit = |file: &str, text: &str, msg: &str| {
                std::fs::write(app.join(file), text).unwrap();
                git(&app, &["add", "."]);
                git(&app, &["commit", "-m", msg]);
            };
            commit("a.txt", "base\n", "init");
            git(&app, &["checkout", "-b", "topic"]);
            commit("a.txt", "topic\n", "topic a");
            commit("b.txt", "b\n", "topic b");
            git(&app, &["checkout", "main"]);
            commit("a.txt", "main\n", "main a");
            Self { _dir: dir, app }
        }

        fn top(&self) -> &str {
            self.app.to_str().unwrap()
        }

        /// Runs the command that is expected to stop on the conflict.
        fn conflict(&self, args: &[&str]) {
            let out = git_raw(&self.app, args);
            assert!(!out.status.success(), "{args:?} should conflict");
        }

        fn resolve(&self) {
            std::fs::write(self.app.join("a.txt"), "resolved\n").unwrap();
            git(&self.app, &["add", "a.txt"]);
        }
    }

    #[test]
    fn nothing_in_progress_is_none_and_abort_refuses() {
        let r = Repo::new();
        assert_eq!(detect(r.top()), None);
        assert!(abort_in(r.top()).unwrap_err().contains("No merge"));
        assert!(continue_in(r.top()).is_err());
    }

    #[test]
    fn merge_is_detected_continued_and_aborted() {
        let r = Repo::new();
        r.conflict(&["merge", "topic"]);
        let op = detect(r.top()).unwrap();
        assert_eq!(op.kind, Kind::Merge);
        assert!(op.conflicts);
        assert!(continue_in(r.top()).unwrap_err().contains("Resolve"));
        abort_in(r.top()).unwrap();
        assert_eq!(detect(r.top()), None);
        assert_eq!(git(&r.app, &["rev-list", "--count", "HEAD"]), "2");

        r.conflict(&["merge", "topic"]);
        r.resolve();
        assert!(!detect(r.top()).unwrap().conflicts);
        continue_in(r.top()).unwrap();
        assert_eq!(detect(r.top()), None);
        assert_eq!(
            git(&r.app, &["rev-list", "--parents", "-1", "HEAD"])
                .split(' ')
                .count(),
            3
        );
    }

    #[test]
    fn rebase_reports_the_step_and_continues_to_the_end() {
        let r = Repo::new();
        git(&r.app, &["checkout", "topic"]);
        r.conflict(&["rebase", "main"]);
        let op = detect(r.top()).unwrap();
        assert_eq!(op.kind, Kind::Rebase);
        assert_eq!((op.step, op.total), (Some(1), Some(2)));
        assert!(op.conflicts);
        r.resolve();
        continue_in(r.top()).unwrap();
        assert_eq!(detect(r.top()), None);
        assert_eq!(
            git(&r.app, &["log", "--format=%s", "-3"]),
            "topic b\ntopic a\nmain a"
        );
    }

    #[test]
    fn rebase_is_aborted_back_to_the_branch() {
        let r = Repo::new();
        git(&r.app, &["checkout", "topic"]);
        let before = git(&r.app, &["rev-parse", "HEAD"]);
        r.conflict(&["rebase", "main"]);
        abort_in(r.top()).unwrap();
        assert_eq!(detect(r.top()), None);
        assert_eq!(git(&r.app, &["rev-parse", "HEAD"]), before);
        assert_eq!(git(&r.app, &["branch", "--show-current"]), "topic");
    }

    #[test]
    fn cherry_pick_is_detected_continued_and_aborted() {
        let r = Repo::new();
        let pick = git(&r.app, &["rev-parse", "topic~1"]);
        r.conflict(&["cherry-pick", &pick]);
        assert_eq!(detect(r.top()).unwrap().kind, Kind::CherryPick);
        abort_in(r.top()).unwrap();
        assert_eq!(detect(r.top()), None);

        r.conflict(&["cherry-pick", &pick]);
        r.resolve();
        continue_in(r.top()).unwrap();
        assert_eq!(detect(r.top()), None);
        assert_eq!(git(&r.app, &["log", "-1", "--format=%s"]), "topic a");
    }

    #[test]
    fn revert_is_detected_continued_and_aborted() {
        let r = Repo::new();
        git(&r.app, &["checkout", "topic"]);
        std::fs::write(r.app.join("a.txt"), "later\n").unwrap();
        git(&r.app, &["commit", "-am", "later"]);
        let target = git(&r.app, &["rev-parse", "HEAD~2"]);
        r.conflict(&["revert", &target]);
        assert_eq!(detect(r.top()).unwrap().kind, Kind::Revert);
        abort_in(r.top()).unwrap();
        assert_eq!(detect(r.top()), None);

        r.conflict(&["revert", &target]);
        r.resolve();
        continue_in(r.top()).unwrap();
        assert_eq!(detect(r.top()), None);
        assert!(git(&r.app, &["log", "-1", "--format=%s"]).starts_with("Revert"));
    }

    fn discard(r: &Repo, path: &str) -> Result<(), String> {
        crate::changes_git::discard(r.top(), &[path.to_owned()], None)
    }

    #[test]
    fn discard_is_refused_during_a_rebase() {
        let r = Repo::new();
        git(&r.app, &["checkout", "topic"]);
        r.conflict(&["rebase", "main"]);
        let err = discard(&r, "a.txt").unwrap_err();
        assert_eq!(
            err,
            "Refused: a rebase is in progress, resolve the file or abort the rebase first"
        );
        assert_eq!(
            git(&r.app, &["diff", "--name-only", "--diff-filter=U"]),
            "a.txt"
        );
        r.resolve();
        continue_in(r.top()).unwrap();
        assert_eq!(
            git(&r.app, &["log", "--format=%s", "-3"]),
            "topic b\ntopic a\nmain a"
        );
        assert_eq!(git(&r.app, &["show", "HEAD~1:a.txt"]), "resolved");
    }

    #[test]
    fn discard_of_a_cleanly_staged_file_of_the_step_is_refused() {
        let r = Repo::new();
        git(&r.app, &["checkout", "-b", "two", "main~1"]);
        std::fs::write(r.app.join("a.txt"), "two\n").unwrap();
        std::fs::write(r.app.join("c.txt"), "c\n").unwrap();
        git(&r.app, &["add", "."]);
        git(&r.app, &["commit", "-m", "two files"]);
        r.conflict(&["rebase", "main"]);
        let err = discard(&r, "c.txt").unwrap_err();
        assert!(err.contains("rebase is in progress"), "{err}");
        assert_eq!(
            git(
                &r.app,
                &["diff", "--cached", "--name-only", "--diff-filter=A"]
            ),
            "c.txt"
        );
    }

    #[test]
    fn discard_of_a_conflicted_file_is_refused_during_every_operation() {
        let r = Repo::new();
        let pick = git(&r.app, &["rev-parse", "topic~1"]);
        let refused = |args: &[&str], name: &str| {
            r.conflict(args);
            let err = discard(&r, "a.txt").unwrap_err();
            assert!(err.contains(&format!("a {name} is in progress")), "{err}");
            assert_eq!(
                git(&r.app, &["diff", "--name-only", "--diff-filter=U"]),
                "a.txt"
            );
            abort_in(r.top()).unwrap();
        };
        refused(&["merge", "topic"], "merge");
        refused(&["cherry-pick", &pick], "cherry-pick");
        git(&r.app, &["checkout", "topic"]);
        std::fs::write(r.app.join("a.txt"), "later\n").unwrap();
        git(&r.app, &["commit", "-am", "later"]);
        refused(&["revert", "HEAD~2"], "revert");
    }

    #[test]
    fn untracked_files_can_be_discarded_during_an_operation() {
        let r = Repo::new();
        r.conflict(&["merge", "topic"]);
        std::fs::write(r.app.join("loose.txt"), "l\n").unwrap();
        discard(&r, "loose.txt").unwrap();
        assert!(!r.app.join("loose.txt").exists());

        // A tracked file in the same call: nothing is discarded.
        std::fs::write(r.app.join("loose.txt"), "l\n").unwrap();
        let paths = ["loose.txt".to_owned(), "a.txt".to_owned()];
        assert!(crate::changes_git::discard(r.top(), &paths, None).is_err());
        assert!(r.app.join("loose.txt").exists());
    }

    #[test]
    fn the_list_reports_the_operation_and_push_is_refused() {
        let r = Repo::new();
        r.conflict(&["merge", "topic"]);
        let list =
            crate::changes::list(r.top(), crate::changes::Scope::Uncommitted, None, None).unwrap();
        assert_eq!(list.operation.unwrap().kind, Kind::Merge);
        let err = crate::changes_git::push(r.top(), None).unwrap_err();
        assert!(err.contains("merge is in progress"), "{err}");
    }
}
