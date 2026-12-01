//! A worktree for a branch name (no issue): "New worktree space…" and the MCP `worktree` spec
//! with a bare branch. [`add`] is the part `worktree::ensure` shares with it.

use crate::tasks::TaskVars;
use crate::worktree::parse_worktrees;
use crate::worktree::{Worktree, git, git_ok, listed_path, main_worktree};
use crate::worktree_dir::{Target, target};
use std::path::Path;

/// Creates or reuses the worktree of `branch` in the repository of `repo_dir`. A new branch starts
/// at `base` (any commit of the repository, not fetched); without one, at the freshly fetched
/// `origin/release/next` or default branch. A worktree or a local branch of that name is used as
/// it is, whatever `base` says. `worktree_dir` is the setting of the task modes
/// (`worktree_dir::target`), relative to the main worktree.
pub fn for_branch(
    repo_dir: &str,
    branch: &str,
    base: Option<&str>,
    worktree_dir: &str,
) -> Result<Worktree, String> {
    let root = main_worktree(Path::new(repo_dir))?;
    let repo = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let branch = branch.trim();
    // `@{-1}` and the like pass `--branch` but name another branch.
    if branch.is_empty()
        || git(&root, &["check-ref-format", "--branch", branch])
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
    add(&root, branch.to_owned(), &target, base)
}

/// The worktree of `branch` at `target`: the one that has the branch, one added for the existing
/// branch, else one with a new branch from `base` (see [`for_branch`]). A path that exists
/// otherwise is an error, and an existing worktree is never modified. A new worktree inside the
/// repository is excluded from `git status` first.
pub(crate) fn add(
    root: &Path,
    branch: String,
    target: &Target,
    base: Option<&str>,
) -> Result<Worktree, String> {
    let path = &target.path;
    let path_str = path.to_string_lossy().into_owned();
    let listed = parse_worktrees(&git(root, &["worktree", "list", "--porcelain"])?);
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

    let local = format!("refs/heads/{branch}");
    let fetched;
    let args: Vec<&str> = if git_ok(root, &["show-ref", "--verify", "--quiet", &local]) {
        vec!["worktree", "add", &path_str, &branch]
    } else if let Some(base) = base {
        let commit = format!("{base}^{{commit}}");
        if base.starts_with('-') || !git_ok(root, &["rev-parse", "--verify", "--quiet", &commit]) {
            return Err(format!(
                "the base {base:?} is not a commit of this repository"
            ));
        }
        // The new branch does not track its base.
        vec![
            "worktree",
            "add",
            "--no-track",
            "-b",
            &branch,
            &path_str,
            base,
        ]
    } else {
        git(root, &["fetch", "origin"])?;
        fetched = crate::git::base_ref(&root.to_string_lossy()).ok_or_else(|| {
            "origin has no release/next and no default branch (refs/remotes/origin/HEAD)".to_owned()
        })?;
        vec!["worktree", "add", "-b", &branch, &path_str, &fetched]
    };
    target.exclude(root)?;
    git(root, &args)?;
    Ok(Worktree {
        path: path_str,
        branch,
        created: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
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
        for_branch(repo.to_str().unwrap(), branch, base, DIR)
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
}
