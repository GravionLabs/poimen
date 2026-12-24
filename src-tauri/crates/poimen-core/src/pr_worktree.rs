//! The worktree of a pull request (`pr_worktree`), also for one from a fork.

use crate::tasks::TaskVars;
use crate::worktree::{
    Worktree, canonical, git, git_ok, listed_path, main_worktree, parse_worktrees,
};
use crate::worktree_dir::add_worktree;
use std::path::Path;

/// Creates or reuses a worktree with the head of pull request `nr` checked out, also for forks.
///
/// The head is fetched from `origin` (`refs/pull/<nr>/head`). The branch is `head_ref` itself when
/// that branch exists on `origin` at the same commit (an own pull request), else `pr/<nr>`. A
/// branch already checked out in a worktree returns that worktree, as does a worktree at
/// `../<repo>-pr<nr>`. A new one is placed by `worktree_dir` as a task worktree is (a template with
/// placeholders gives `../<repo>-pr<nr>`). Never touches an existing worktree, and a local
/// `pr/<nr>` is only moved forward (fast-forward to the fetched head), never reset.
pub fn pr_worktree(
    repo_dir: &str,
    nr: u64,
    head_ref: Option<&str>,
    worktree_dir: &str,
) -> Result<Worktree, String> {
    let root = main_worktree(Path::new(repo_dir))?;
    let repo = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    git(&root, &["fetch", "origin", &format!("refs/pull/{nr}/head")])
        .map_err(|e| format!("pull request #{nr} could not be fetched from origin: {e}"))?;
    let head = git(&root, &["rev-parse", "FETCH_HEAD^{commit}"])?;

    // An own pull request: its head branch exists on origin at the same commit.
    let own = match head_ref.map(str::trim).filter(|h| !h.is_empty()) {
        Some(h)
            if git(&root, &["check-ref-format", "--branch", h]).is_ok()
                && git(
                    &root,
                    &[
                        "fetch",
                        "origin",
                        &format!("+refs/heads/{h}:refs/remotes/origin/{h}"),
                    ],
                )
                .is_ok()
                && git(
                    &root,
                    &["rev-parse", &format!("refs/remotes/origin/{h}^{{commit}}")],
                )
                .is_ok_and(|sha| sha == head) =>
        {
            Some(h.to_owned())
        }
        _ => None,
    };
    let branch = own.clone().unwrap_or_else(|| format!("pr/{nr}"));

    let listed = parse_worktrees(&git(&root, &["worktree", "list", "--porcelain"])?);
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
    // A template names a place per task, which a pull request has none of: its worktree goes next
    // to the repository, where one from an earlier version is found as well.
    let vars = TaskVars::new(nr, "", "", &repo);
    let place = |dir: &str| crate::worktree_dir::target(&root, dir, &vars, &branch);
    let sibling = place("../{repo}-pr{nr}");
    let at_sibling = |p: &str| canonical(Path::new(p)) == canonical(&sibling.path);
    let target = if worktree_dir.contains('{')
        || (sibling.path.exists() && listed.iter().any(|(p, _)| at_sibling(p)))
    {
        sibling
    } else {
        place(worktree_dir)
    };
    let path = &target.path;
    let path_str = path.to_string_lossy().into_owned();
    if path.exists() {
        let same = |p: &str| canonical(Path::new(p)) == canonical(path);
        return match listed.iter().find(|(p, _)| same(p)) {
            Some((existing, other)) => Ok(Worktree {
                path: listed_path(existing),
                branch: other.clone().unwrap_or(branch),
                created: false,
            }),
            None => Err(format!(
                "{path_str} already exists and is not a worktree of this repository"
            )),
        };
    }

    crate::worktree_dir::place_of(path)?;
    target.exclude(&root)?;
    let local = format!("refs/heads/{branch}");
    if git_ok(&root, &["show-ref", "--verify", "--quiet", &local]) {
        // Only forward: a local branch with commits of its own stays as it is.
        if git_ok(&root, &["merge-base", "--is-ancestor", &local, &head]) {
            git(&root, &["update-ref", &local, &head])?;
        }
        add_worktree(&root, path, &[&path_str, &branch])?;
    } else if own.is_some() {
        let remote = format!("origin/{branch}");
        let args = ["--track", "-b", &branch, &path_str, &remote];
        add_worktree(&root, path, &args)?;
    } else {
        add_worktree(&root, path, &["-b", &branch, &path_str, &head])?;
    }
    Ok(Worktree {
        path: path_str,
        branch,
        created: true,
    })
}
