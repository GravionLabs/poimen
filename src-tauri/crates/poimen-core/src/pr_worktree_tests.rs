//! `pr_worktree` for an Azure DevOps `origin`: the source branch, never `refs/pull/<nr>/head`.

use super::tests::{Fixture, run};
use super::{Worktree, pr_worktree};
use std::path::PathBuf;

const URL: &str = "https://dev.azure.com/acme/Web/_git/site";

/// `origin` of `app` is an Azure DevOps URL that git rewrites to the bare repository.
fn azure() -> Fixture {
    let f = Fixture::new(false);
    let bare = f.base.join("origin.git");
    run(&f.repo, &["remote", "set-url", "origin", URL]);
    let key = format!("url.{}.insteadOf", bare.display());
    run(&f.repo, &["config", &key, URL]);
    f
}

/// Pushes a commit adding `file` to branch `name` of `origin`, on top of `from`.
fn push(f: &Fixture, name: &str, from: &str, file: &str) -> String {
    let seed = f.base.join("seed");
    run(&seed, &["checkout", "-q", "-B", name, from]);
    std::fs::write(seed.join(file), "x").unwrap();
    run(&seed, &["add", "."]);
    run(&seed, &["commit", "-m", file]);
    run(&seed, &["push", "origin", name]);
    run(&seed, &["rev-parse", "HEAD"])
}

fn pr(f: &Fixture, head: Option<&str>, dir: &str) -> Result<Worktree, String> {
    pr_worktree(f.repo.to_str().unwrap(), 5, head, dir)
}

const TEMPLATE: &str = "../{repo}-{nr}";

fn upstream(f: &Fixture, branch: &str) -> String {
    let rev = format!("{branch}@{{upstream}}");
    run(&f.repo, &["rev-parse", "--abbrev-ref", &rev])
}

fn untouched(f: &Fixture) {
    assert!(!f.base.join("app-pr5").exists());
    let branches = run(&f.repo, &["branch", "--format=%(refname:short)"]);
    assert_eq!(branches, "main");
}

#[test]
fn checks_out_the_source_branch_and_tracks_it() {
    let f = azure();
    let sha = push(&f, "feat/a", "main", "a-change.txt");
    // A pull ref that points elsewhere: it must not be asked for.
    let seed = f.base.join("seed");
    run(&seed, &["push", "origin", "main:refs/pull/5/head"]);
    let wt = pr(&f, Some("feat/a"), TEMPLATE).unwrap();
    assert!(wt.created);
    assert_eq!(wt.branch, "feat/a");
    assert_eq!(PathBuf::from(&wt.path), f.base.join("app-pr5"));
    assert_eq!(run(&f.base.join("app-pr5"), &["rev-parse", "HEAD"]), sha);
    assert_eq!(upstream(&f, "feat/a"), "origin/feat/a");

    // Repeated: the same worktree, unchanged.
    push(&f, "feat/a", "feat/a", "later.txt");
    let again = pr(&f, Some("feat/a"), TEMPLATE).unwrap();
    assert!(!again.created);
    assert_eq!(again.path.replace('\\', "/"), wt.path.replace('\\', "/"));
    assert_eq!(run(&f.base.join("app-pr5"), &["rev-parse", "HEAD"]), sha);
}

#[cfg(unix)]
#[test]
fn an_origin_that_hangs_is_an_error_that_names_the_command_and_the_limit() {
    let f = azure();
    crate::remote_git::tests::hang_origin(&f.repo);
    let err = within_a_second(|| pr(&f, Some("feat/a"), TEMPLATE)).unwrap_err();
    assert!(
        err.ends_with("git fetch origin +refs/heads/feat/a:refs/remotes/origin/feat/a did not answer within 1 s"),
        "{err}"
    );
    untouched(&f);
}

/// The request paths of the other kinds of worktree, each with the command that hangs.
#[cfg(unix)]
#[test]
fn every_worktree_request_gives_up_on_an_origin_that_hangs() {
    let f = Fixture::new(false);
    crate::remote_git::tests::hang_origin(&f.repo);
    let repo = f.repo.to_str().unwrap();
    let errors = within_a_second(|| {
        [
            (
                "git fetch origin refs/pull/1/head",
                pr_worktree(repo, 1, None, TEMPLATE).unwrap_err(),
            ),
            (
                "git fetch origin",
                crate::branch_worktree::for_branch(repo, "fresh", None, TEMPLATE).unwrap_err(),
            ),
            (
                "git fetch --quiet origin -- refs/pull/1/head",
                crate::branch_worktree::for_ref(repo, "refs/pull/1/head", TEMPLATE).unwrap_err(),
            ),
        ]
    });
    for (command, err) in errors {
        let expected = format!("{command} did not answer within 1 s");
        assert!(err.ends_with(&expected), "{err}");
    }
    assert!(!f.base.join("app-fresh").exists());
}

/// The head of the pull request arrives, then `origin` hangs: without an answer about the head
/// branch the worktree is not put on `pr/<nr>`.
#[cfg(unix)]
#[test]
fn a_hanging_fetch_of_the_head_branch_is_an_error_and_not_a_fork() {
    let f = Fixture::new(false);
    f.fork_pull(1, "fork.txt");
    let asked = f.base.join("asked");
    let once = format!(
        "test -e '{0}' && exec sleep 30; touch '{0}'; git-upload-pack",
        asked.display()
    );
    run(&f.repo, &["config", "remote.origin.uploadpack", &once]);
    let repo = f.repo.to_str().unwrap();
    let err = within_a_second(|| pr_worktree(repo, 1, Some("main"), TEMPLATE)).unwrap_err();
    assert!(
        err.ends_with(
            "git fetch origin +refs/heads/main:refs/remotes/origin/main did not answer within 1 s"
        ),
        "{err}"
    );
    assert!(!f.base.join("app-pr1").exists());
}

#[cfg(unix)]
fn within_a_second<T>(f: impl FnOnce() -> T) -> T {
    crate::remote_git::with_limit(std::time::Duration::from_secs(1), f)
}

#[test]
fn places_it_where_the_worktree_folder_says() {
    let f = azure();
    push(&f, "feat/a", "main", "a-change.txt");
    let wt = pr(&f, Some("feat/a"), ".worktrees").unwrap();
    let path = wt.path.replace('\\', "/");
    assert!(path.contains("/app/.worktrees/"), "{path}");
    assert!(!f.base.join("app-pr5").exists());
}

#[test]
fn names_a_path_that_is_taken() {
    let f = azure();
    push(&f, "feat/a", "main", "a-change.txt");
    let taken = f.base.join("app-pr5");
    std::fs::create_dir_all(&taken).unwrap();
    let err = pr(&f, Some("feat/a"), TEMPLATE).unwrap_err();
    assert!(err.contains(taken.to_str().unwrap()), "{err}");
}

#[test]
fn moves_an_old_local_branch_forward_and_tracks_origin() {
    let f = azure();
    let sha = push(&f, "feat/a", "main", "a-change.txt");
    run(&f.repo, &["branch", "--no-track", "feat/a", "main"]);
    pr(&f, Some("feat/a"), TEMPLATE).unwrap();
    assert_eq!(run(&f.repo, &["rev-parse", "feat/a"]), sha);
    assert_eq!(upstream(&f, "feat/a"), "origin/feat/a");
}

#[test]
fn keeps_a_local_branch_with_its_own_commits() {
    let f = azure();
    push(&f, "feat/a", "main", "a-change.txt");
    run(&f.repo, &["checkout", "-q", "-b", "feat/a", "main"]);
    std::fs::write(f.repo.join("mine.txt"), "m").unwrap();
    run(&f.repo, &["add", "."]);
    run(&f.repo, &["commit", "-m", "local"]);
    let mine = run(&f.repo, &["rev-parse", "HEAD"]);
    run(&f.repo, &["checkout", "-q", "main"]);
    pr(&f, Some("feat/a"), TEMPLATE).unwrap();
    assert_eq!(run(&f.base.join("app-pr5"), &["rev-parse", "HEAD"]), mine);
}

#[test]
fn a_branch_that_is_not_on_origin_fails_and_creates_nothing() {
    let f = azure();
    let err = pr(&f, Some("feat/gone"), TEMPLATE).unwrap_err();
    assert_eq!(
        err,
        "the source branch feat/gone of pull request #5 is not on origin"
    );
    untouched(&f);
}

#[test]
fn an_unreachable_origin_is_not_called_a_missing_branch() {
    let f = azure();
    std::fs::rename(f.base.join("origin.git"), f.base.join("away.git")).unwrap();
    let err = pr(&f, Some("feat/a"), TEMPLATE).unwrap_err();
    assert!(
        err.starts_with(
            "the source branch feat/a of pull request #5 could not be fetched from origin: "
        ),
        "{err}"
    );
    untouched(&f);
}

#[test]
fn without_a_valid_branch_name_it_fails_and_creates_nothing() {
    let f = azure();
    // Also with a pull ref, which the GitHub path would take.
    let seed = f.base.join("seed");
    run(&seed, &["push", "origin", "main:refs/pull/5/head"]);
    for head in [None, Some("  ")] {
        let err = pr(&f, head, TEMPLATE).unwrap_err();
        assert_eq!(err, "pull request #5 has no source branch name");
    }
    for head in ["a..b", "-x", "@{-1}", "a:b", "a*"] {
        let err = pr(&f, Some(head), TEMPLATE).unwrap_err();
        assert!(
            err.contains("#5") && err.contains(head) && err.contains("not a valid"),
            "{err}"
        );
    }
    untouched(&f);
}
