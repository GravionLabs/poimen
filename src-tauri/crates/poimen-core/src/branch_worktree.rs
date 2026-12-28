//! A worktree for a branch name (no issue): "New worktree space…" and the MCP `worktree` spec
//! with a bare branch. [`add`] is the part `worktree::ensure` shares with it.

use crate::fetched_ref::FetchedRef;
use crate::remote_git;
use crate::sandbox_roots::Records;
use crate::tasks::TaskVars;
use crate::worktree::parse_worktrees;
use crate::worktree::{Worktree, git_ok_with, git_with, listed_path, main_worktree_with};
use crate::worktree_dir::{Target, add_worktree, place_of, target};
use std::path::Path;

/// Creates or reuses the worktree of `branch` in the repository of `repo_dir`. A new branch starts
/// at `base` (any commit of the repository, not fetched); without one, at the freshly fetched
/// `origin/release/next` or default branch. A worktree or a local branch of that name is used as
/// it is, whatever `base` says. `worktree_dir` is the setting of the task modes
/// (`worktree_dir::target`), relative to the main worktree. Git runs under what `records` say.
pub fn for_branch(
    records: &Records,
    repo_dir: &str,
    branch: &str,
    base: Option<&str>,
    worktree_dir: &str,
) -> Result<Worktree, String> {
    let root = main_worktree_with(records, Path::new(repo_dir))?;
    let repo = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let branch = branch.trim();
    // `@{-1}` and the like pass `--branch` but name another branch.
    if branch.is_empty()
        || git_with(records, &root, &["check-ref-format", "--branch", branch])
            .ok()
            .as_deref()
            != Some(branch)
    {
        return Err(format!("{branch:?} is not a valid branch name"));
    }
    // `{nr}` has no meaning without an issue: the directory is named after the branch.
    let dir = worktree_dir.replace("{nr}", "{title}");
    let title = branch.replace('/', "-");
    let target = target(&root, &dir, &TaskVars::new(0, &title, "", &repo), branch);
    let base = base.map(str::trim).filter(|b| !b.is_empty());
    add(records, &root, branch.to_owned(), &target, base)
}

/// A new worktree detached at a commit (#1586): no local branch.
#[derive(Debug)]
pub struct DetachedWorktree {
    pub path: String,
    /// The commit `HEAD` is at.
    pub commit: String,
}

/// Creates a worktree of the repository of `repo_dir` detached at `git_ref` (a commit or a ref).
/// A ref that is not known locally (`refs/pull/N/head`) is fetched from `origin` first; one still
/// unknown is an error that names it and nothing is created. The directory is named after the ref
/// and the short commit, so two reviews of one pull request do not meet. An existing path is an
/// error.
pub fn for_ref(
    records: &Records,
    repo_dir: &str,
    git_ref: &str,
    worktree_dir: &str,
) -> Result<DetachedWorktree, String> {
    let root = main_worktree_with(records, Path::new(repo_dir))?;
    let repo = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let git_ref = git_ref.trim();
    let unknown = || format!("the ref {git_ref:?} is not a commit of this repository");
    if git_ref.is_empty() || git_ref.starts_with('-') || git_ref.contains(char::is_whitespace) {
        return Err(unknown());
    }
    let commit_of = |name: &str| {
        git_with(
            records,
            &root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{name}^{{commit}}"),
            ],
        )
        .ok()
    };
    // Held until the worktree is made: dropping it removes the temporary ref.
    let fetched;
    let commit = match commit_of(git_ref) {
        Some(commit) => commit,
        None => {
            fetched = FetchedRef::fetch(records, &root, git_ref).map_err(|e| {
                if remote_git::timed_out(&e) {
                    e
                } else {
                    format!("{} (not fetched from origin either)", unknown())
                }
            })?;
            let commit = fetched.commit().ok_or_else(unknown)?;
            // Keep the fetched commit under a remote-tracking ref: the cleanup of a finished
            // worktree counts the commits on no `--remotes` ref as unpushed (a fork PR head).
            let name: String = git_ref
                .trim_start_matches("refs/")
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '/' {
                        c
                    } else {
                        '-'
                    }
                })
                .collect();
            git_with(
                records,
                &root,
                &[
                    "update-ref",
                    &format!("refs/remotes/origin/poimen-fetched/{name}"),
                    &commit,
                ],
            )?;
            commit
        }
    };
    let dir = worktree_dir.replace("{nr}", "{title}");
    let slug: String = git_ref
        .trim_start_matches("refs/")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let short = &commit[..commit.len().min(7)];
    let title = format!("{slug}-{short}");
    let target = target(&root, &dir, &TaskVars::new(0, &title, "", &repo), &title);
    if target.path.exists() {
        return Err(format!("{} already exists", target.path.display()));
    }
    let path = target.path.to_string_lossy().into_owned();
    place_of(records, &target.path)?;
    target.exclude(records, &root)?;
    add_worktree(records, &root, &target.path, &["--detach", &path, &commit])?;
    Ok(DetachedWorktree { path, commit })
}

/// The worktree of `branch` at `target`: the one that has the branch, one added for the existing
/// branch, else one with a new branch from `base` (see [`for_branch`]). A path that exists
/// otherwise is an error, and an existing worktree is never modified. A new worktree inside the
/// repository is excluded from `git status` first.
pub(crate) fn add(
    records: &Records,
    root: &Path,
    branch: String,
    target: &Target,
    base: Option<&str>,
) -> Result<Worktree, String> {
    let path = &target.path;
    let path_str = path.to_string_lossy().into_owned();
    let listed = parse_worktrees(&git_with(
        records,
        root,
        &["worktree", "list", "--porcelain"],
    )?);
    if let Some((existing, _)) = listed
        .iter()
        .find(|(_, b)| b.as_deref() == Some(branch.as_str()))
    {
        return Ok(Worktree {
            path: listed_path(existing),
            branch,
            created: false,
        });
    }
    if path.exists() {
        return Err(format!(
            "{path_str} already exists and is not a worktree of branch {branch}"
        ));
    }
    place_of(records, path)?;

    let local = format!("refs/heads/{branch}");
    let fetched;
    let args: Vec<&str> =
        if git_ok_with(records, root, &["show-ref", "--verify", "--quiet", &local]) {
            vec![&path_str, &branch]
        } else if let Some(base) = base {
            let commit = format!("{base}^{{commit}}");
            if base.starts_with('-')
                || !git_ok_with(
                    records,
                    root,
                    &["rev-parse", "--verify", "--quiet", &commit],
                )
            {
                return Err(format!(
                    "the base {base:?} is not a commit of this repository"
                ));
            }
            // The new branch does not track its base.
            vec!["--no-track", "-b", &branch, &path_str, base]
        } else {
            remote_git::git_with(records, root, &["fetch", "origin"])?;
            fetched = crate::git::base_ref_with(records, root).ok_or_else(|| {
                "origin has no release/next and no default branch (refs/remotes/origin/HEAD)"
                    .to_owned()
            })?;
            vec!["-b", &branch, &path_str, &fetched]
        };
    target.exclude(records, root)?;
    add_worktree(records, root, path, &args)?;
    Ok(Worktree {
        path: path_str,
        branch,
        created: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox_roots::NONE;
    use crate::worktree::tests::fetch_in_between;
    use crate::worktree::{git, git_ok, main_worktree};
    use std::path::PathBuf;
    use tempfile::TempDir;

    const DIR: &str = "../{repo}-{nr}";

    fn run(dir: &Path, args: &[&str]) -> String {
        let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com"];
        all.extend(args);
        git(dir, &all).unwrap()
    }

    /// A repository `app` without origin: `main`, and `topic` one commit ahead of it.
    fn repo() -> (TempDir, PathBuf) {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("app");
        std::fs::create_dir(&repo).unwrap();
        run(&repo, &["init", "-b", "main"]);
        run(&repo, &["commit", "--allow-empty", "-m", "init"]);
        run(&repo, &["checkout", "-b", "topic"]);
        run(&repo, &["commit", "--allow-empty", "-m", "topic"]);
        run(&repo, &["checkout", "main"]);
        (tmp, repo)
    }

    fn make(repo: &Path, branch: &str, base: Option<&str>) -> Result<Worktree, String> {
        for_branch(&NONE, repo.to_str().unwrap(), branch, base, DIR)
    }

    #[test]
    fn a_new_branch_starts_at_the_base_next_to_the_repository() {
        let (_tmp, repo) = repo();
        let wt = make(&repo, "feat/thing", Some("topic")).unwrap();
        assert!(wt.created);
        assert_eq!(wt.branch, "feat/thing");
        assert!(wt.path.ends_with("app-feat-thing"), "{}", wt.path);
        let path = Path::new(&wt.path);
        assert_eq!(run(path, &["branch", "--show-current"]), "feat/thing");
        assert_eq!(
            run(path, &["rev-parse", "HEAD"]),
            run(&repo, &["rev-parse", "topic"])
        );
        // It is a linked worktree of the repository, so its space is grouped under it.
        let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        assert_eq!(run(path, &common), run(&repo, &common));
        assert_eq!(main_worktree(path).unwrap(), main_worktree(&repo).unwrap());
    }

    #[test]
    fn a_branch_that_exists_is_used_and_its_worktree_returned_again() {
        let (_tmp, repo) = repo();
        let first = make(&repo, "topic", Some("main")).unwrap();
        assert_eq!(
            run(Path::new(&first.path), &["rev-parse", "HEAD"]),
            run(&repo, &["rev-parse", "topic"])
        );
        let again = make(&repo, " topic ", None).unwrap();
        assert!(!again.created);
        assert_eq!(again.path, first.path);
    }

    #[test]
    fn invalid_names_and_bases_create_nothing() {
        let (tmp, repo) = repo();
        for name in ["", "  ", "a b", "-x", "@{-1}", "x..y"] {
            let err = make(&repo, name, Some("main")).unwrap_err();
            assert!(err.contains("not a valid branch name"), "{name}: {err}");
        }
        for base in ["nope", "--detach"] {
            let err = make(&repo, "fresh", Some(base)).unwrap_err();
            assert!(err.contains("is not a commit"), "{base}: {err}");
        }
        assert!(!tmp.path().join("app-fresh").exists());
        assert!(!git_ok(
            &repo,
            &["show-ref", "--verify", "--quiet", "refs/heads/fresh"]
        ));
    }

    #[test]
    fn without_a_base_a_repository_without_origin_is_an_error() {
        let (_tmp, repo) = repo();
        let err = make(&repo, "fresh", Some("  ")).unwrap_err();
        assert!(err.contains("fetch origin"), "{err}");
    }

    #[test]
    fn a_taken_path_is_an_error() {
        let (tmp, repo) = repo();
        std::fs::create_dir(tmp.path().join("app-fresh")).unwrap();
        let err = make(&repo, "fresh", Some("main")).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
    }

    #[test]
    fn a_ref_gets_a_detached_worktree_without_a_branch() {
        let (_tmp, repo) = repo();
        let wt = for_ref(&NONE, repo.to_str().unwrap(), "topic", DIR).unwrap();
        let path = Path::new(&wt.path);
        assert_eq!(run(path, &["rev-parse", "HEAD"]), wt.commit);
        assert_eq!(wt.commit, run(&repo, &["rev-parse", "topic"]));
        assert_eq!(run(path, &["branch", "--show-current"]), "");
        let branches = run(&repo, &["branch", "--format=%(refname:short)"]);
        assert_eq!(branches.lines().count(), 2, "{branches}");
    }

    #[test]
    fn a_ref_missing_locally_is_fetched_from_origin() {
        let (tmp, repo) = repo();
        let clone = tmp.path().join("clone");
        run(
            tmp.path(),
            &["clone", repo.to_str().unwrap(), clone.to_str().unwrap()],
        );
        run(&repo, &["update-ref", "refs/pull/7/head", "topic"]);
        let wt = for_ref(&NONE, clone.to_str().unwrap(), "refs/pull/7/head", DIR).unwrap();
        assert_eq!(wt.commit, run(&repo, &["rev-parse", "topic"]));
        assert_eq!(run(Path::new(&wt.path), &["rev-parse", "HEAD"]), wt.commit);
    }

    #[test]
    fn a_fetched_ref_counts_as_pushed_for_the_cleanup() {
        let (tmp, repo) = repo();
        let clone = tmp.path().join("clone");
        run(
            tmp.path(),
            &["clone", repo.to_str().unwrap(), clone.to_str().unwrap()],
        );
        run(&repo, &["update-ref", "refs/pull/7/head", "topic"]);
        let wt = for_ref(&NONE, clone.to_str().unwrap(), "refs/pull/7/head", DIR).unwrap();
        let path = Path::new(&wt.path);
        let check = crate::finished_worktree::Check {
            path,
            branch: None,
            start: &wt.commit,
            pushed: None,
        };
        crate::finished_worktree::check_local(&NONE, &check).unwrap();
    }

    /// `origin` (`app`) with pull request 7 at `topic` and 8 at `main`, and a clone of it.
    fn pulls() -> (TempDir, PathBuf, PathBuf) {
        let (tmp, repo) = repo();
        let clone = tmp.path().join("clone");
        run(
            tmp.path(),
            &["clone", repo.to_str().unwrap(), clone.to_str().unwrap()],
        );
        run(&repo, &["update-ref", "refs/pull/7/head", "topic"]);
        run(&repo, &["update-ref", "refs/pull/8/head", "main"]);
        (tmp, repo, clone)
    }

    fn temporary_refs(repo: &Path) -> String {
        run(repo, &["for-each-ref", "refs/poimen"])
    }

    #[test]
    fn a_fetch_of_another_ref_in_between_does_not_change_the_commit() {
        let (_tmp, repo, clone) = pulls();
        let ran = fetch_in_between(&clone, "refs/pull/8/head");
        let wt = for_ref(&NONE, clone.to_str().unwrap(), "refs/pull/7/head", DIR).unwrap();
        assert!(ran.exists(), "the second fetch ran");
        assert_eq!(wt.commit, run(&repo, &["rev-parse", "topic"]));
        assert_eq!(run(Path::new(&wt.path), &["rev-parse", "HEAD"]), wt.commit);
        assert_eq!(temporary_refs(&clone), "");
    }

    #[test]
    fn a_failure_after_the_fetch_leaves_no_temporary_ref() {
        let (tmp, repo, clone) = pulls();
        let short = run(&repo, &["rev-parse", "topic"])[..7].to_owned();
        std::fs::create_dir(tmp.path().join(format!("clone-pull-7-head-{short}"))).unwrap();
        let err = for_ref(&NONE, clone.to_str().unwrap(), "refs/pull/7/head", DIR).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(temporary_refs(&clone), "");

        // A ref that is fetched but is no commit.
        let blob = run(&repo, &["hash-object", "-w", "--stdin"]);
        run(&repo, &["update-ref", "refs/pull/9/head", &blob]);
        let err = for_ref(&NONE, clone.to_str().unwrap(), "refs/pull/9/head", DIR).unwrap_err();
        assert!(err.contains("is not a commit"), "{err}");
        assert_eq!(temporary_refs(&clone), "");
    }

    #[test]
    fn an_unknown_ref_is_refused_and_creates_nothing() {
        let (tmp, repo) = repo();
        for name in ["refs/pull/9/head", "", "--detach", "a b"] {
            let err = for_ref(&NONE, repo.to_str().unwrap(), name, DIR).unwrap_err();
            assert!(err.contains(name.trim()), "{name}: {err}");
        }
        let listed = run(&repo, &["worktree", "list"]);
        assert_eq!(listed.lines().count(), 1, "{listed}");
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    }
}
