//! The worktree of a pull request (`pr_worktree`), also for one from a fork.

use crate::fetched_ref::FetchedRef;
use crate::remote::Remote;
use crate::remote_git;
use crate::sandbox_roots::{self, Records};
use crate::tasks::TaskVars;
use crate::worktree::{
    Worktree, canonical, git_ok_with, git_with, listed_path, main_worktree_with, parse_worktrees,
};
use crate::worktree_dir::add_worktree;
use std::path::Path;

/// Creates or reuses a worktree with the head of pull request `nr` checked out, also for forks of
/// a GitHub repository.
///
/// For an Azure DevOps `origin`, which has no ref of a pull request's head, the source branch
/// `head_ref` is fetched and is the branch; a pull request from a fork cannot be checked out there.
/// Otherwise the head is fetched from `origin` (`refs/pull/<nr>/head`). The branch is `head_ref` itself when
/// that branch exists on `origin` at the same commit (an own pull request), else `pr/<nr>`. A
/// branch already checked out in a worktree returns that worktree, as does a worktree at
/// `../<repo>-pr<nr>`. A new one is placed by `worktree_dir` as a task worktree is (a template with
/// placeholders gives `../<repo>-pr<nr>`). Never touches an existing worktree, and a local branch
/// is only moved forward (fast-forward to the fetched head), never reset.
pub fn pr_worktree(
    repo_dir: &str,
    nr: u64,
    head_ref: Option<&str>,
    worktree_dir: &str,
) -> Result<Worktree, String> {
    let records = &sandbox_roots::load();
    let root = main_worktree_with(records, Path::new(repo_dir))?;
    let repo = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let azure = root
        .to_str()
        .and_then(crate::git::origin_url)
        .and_then(|url| crate::remote::parse(&url))
        .is_some_and(|r| matches!(r, Remote::AzureDevOps { .. }));
    // `_fetched` is held until the worktree is made: dropping it removes the temporary ref.
    let Head {
        head,
        own,
        branch,
        _fetched,
    } = if azure {
        source_branch_head(records, &root, nr, head_ref)?
    } else {
        pull_ref_head(records, &root, nr, head_ref)?
    };

    let listed = parse_worktrees(&git_with(
        records,
        &root,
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

    crate::worktree_dir::place_of(records, path)?;
    target.exclude(records, &root)?;
    let local = format!("refs/heads/{branch}");
    if git_ok_with(records, &root, &["show-ref", "--verify", "--quiet", &local]) {
        // Only forward: a local branch with commits of its own stays as it is.
        if git_ok_with(
            records,
            &root,
            &["merge-base", "--is-ancestor", &local, &head],
        ) {
            git_with(records, &root, &["update-ref", &local, &head])?;
            let upstream = format!("{branch}@{{upstream}}");
            if azure
                && !git_ok_with(
                    records,
                    &root,
                    &["rev-parse", "--verify", "--quiet", &upstream],
                )
            {
                let to = format!("--set-upstream-to=origin/{branch}");
                git_with(records, &root, &["branch", &to, &branch])?;
            }
        }
        add_worktree(records, &root, path, &[&path_str, &branch])?;
    } else if own.is_some() {
        let remote = format!("origin/{branch}");
        let args = ["--track", "-b", &branch, &path_str, &remote];
        add_worktree(records, &root, path, &args)?;
    } else {
        add_worktree(records, &root, path, &["-b", &branch, &path_str, &head])?;
    }
    Ok(Worktree {
        path: path_str,
        branch,
        created: true,
    })
}

/// The commit of a pull request and the branch it is checked out on.
struct Head<'a> {
    head: String,
    /// The branch of `origin` to track, when `branch` is it.
    own: Option<String>,
    branch: String,
    /// The temporary ref that holds `head`, when the fetch made one.
    _fetched: Option<FetchedRef<'a>>,
}

/// Fetches the source branch of an Azure DevOps pull request.
fn source_branch_head<'a>(
    records: &'a Records,
    root: &Path,
    nr: u64,
    head_ref: Option<&str>,
) -> Result<Head<'a>, String> {
    let name = head_ref
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .ok_or_else(|| format!("pull request #{nr} has no source branch name"))?;
    // `--branch` also expands `@{-1}`, which the comparison rejects.
    if git_with(records, root, &["check-ref-format", "--branch", name])
        .ok()
        .as_deref()
        != Some(name)
    {
        return Err(format!(
            "the source branch {name:?} of pull request #{nr} is not a valid branch name"
        ));
    }
    let remote = format!("refs/remotes/origin/{name}");
    let source = format!("refs/heads/{name}");
    if let Err(e) = remote_git::git_with(
        records,
        root,
        &["fetch", "origin", &format!("+{source}:{remote}")],
    ) {
        let failed = |e: &str| {
            format!(
                "the source branch {name} of pull request #{nr} could not be fetched from origin: {e}"
            )
        };
        if remote_git::timed_out(&e) {
            return Err(failed(&e));
        }
        // Asked separately: the text of a failed fetch is translated.
        return Err(
            match remote_git::git_with(records, root, &["ls-remote", "origin", &source]) {
                Ok(found) if found.is_empty() => {
                    format!("the source branch {name} of pull request #{nr} is not on origin")
                }
                Err(asked) if remote_git::timed_out(&asked) => failed(&asked),
                _ => failed(&e),
            },
        );
    }
    let head = git_with(
        records,
        root,
        &["rev-parse", &format!("{remote}^{{commit}}")],
    )?;
    Ok(Head {
        head,
        own: Some(name.to_owned()),
        branch: name.to_owned(),
        _fetched: None,
    })
}

/// Fetches `refs/pull/<nr>/head` of a GitHub pull request.
fn pull_ref_head<'a>(
    records: &'a Records,
    root: &Path,
    nr: u64,
    head_ref: Option<&str>,
) -> Result<Head<'a>, String> {
    let fetched = FetchedRef::fetch(records, root, &format!("refs/pull/{nr}/head"))
        .map_err(|e| format!("pull request #{nr} could not be fetched from origin: {e}"))?;
    let head = fetched
        .commit()
        .ok_or_else(|| format!("the head of pull request #{nr} is not a commit"))?;

    // An own pull request: its head branch exists on origin at the same commit.
    let own = match head_ref.map(str::trim).filter(|h| !h.is_empty()) {
        Some(h) if git_with(records, root, &["check-ref-format", "--branch", h]).is_ok() => {
            let spec = format!("+refs/heads/{h}:refs/remotes/origin/{h}");
            let tracking = format!("refs/remotes/origin/{h}^{{commit}}");
            match remote_git::git_with(records, root, &["fetch", "origin", &spec]) {
                // Not an answer: the branch may well be the one of this pull request.
                Err(e) if remote_git::timed_out(&e) => {
                    return Err(format!(
                        "pull request #{nr} could not be fetched from origin: {e}"
                    ));
                }
                Ok(_)
                    if git_with(records, root, &["rev-parse", &tracking])
                        .is_ok_and(|sha| sha == head) =>
                {
                    Some(h.to_owned())
                }
                _ => None,
            }
        }
        _ => None,
    };
    let branch = own.clone().unwrap_or_else(|| format!("pr/{nr}"));
    Ok(Head {
        head,
        own,
        branch,
        _fetched: Some(fetched),
    })
}
