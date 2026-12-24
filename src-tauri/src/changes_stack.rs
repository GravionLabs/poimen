//! The base the Changes diff compares against: the base of the open pull request of the branch,
//! else the candidate the branch is closest to. "Create pull request..." proposes the same one.

use crate::azure_pulls;
use crate::changes::Scope;
use crate::git::{base_ref, run_bytes};
use std::path::Path;

/// The base of a branch without a known pull request: of `origin/release/next` and `origin/HEAD`
/// the one with the fewest commits in `<candidate>..HEAD`, ties to `release/next`. Azure DevOps,
/// whose pull request base is not read, keeps `git::base_ref`.
pub(crate) fn own_base(dir: &str) -> Option<String> {
    let first = base_ref(dir)?;
    if first != "origin/release/next" || azure_pulls::repo_of(Path::new(dir)).is_some() {
        return Some(first);
    }
    let text = |args: &[&str]| {
        let out = run_bytes(dir, args).ok()?;
        Some(String::from_utf8_lossy(&out).trim().to_owned())
    };
    let own_commits = |base: &str| {
        text(&["rev-list", "--count", &format!("{base}..HEAD")])?
            .parse::<u64>()
            .ok()
    };
    let closer = text(&["symbolic-ref", "refs/remotes/origin/HEAD"])
        .and_then(|head| head.strip_prefix("refs/remotes/").map(str::to_owned))
        .filter(
            |head| matches!((own_commits(head), own_commits(&first)), (Some(h), Some(f)) if h < f),
        );
    Some(closer.unwrap_or(first))
}

/// The ref the scope compares against and the revision the old content is read from.
/// `pr_base` is the branch the open pull request of this branch targets: when `origin/<pr_base>`
/// exists it replaces `own_base`.
pub(crate) fn resolve(dir: &str, scope: Scope, pr_base: Option<&str>) -> (String, String) {
    if scope == Scope::Uncommitted {
        return ("HEAD".into(), "HEAD".into());
    }
    let targeted = pr_base
        .filter(|b| crate::pull_request::valid_ref(b))
        .map(|b| format!("origin/{b}"))
        .filter(|r| run_bytes(dir, &["rev-parse", "--verify", "--quiet", r]).is_ok());
    let Some(base) = targeted.or_else(|| own_base(dir)) else {
        return ("HEAD".into(), "HEAD".into());
    };
    // Without a merge base the comparison is against `HEAD`, and `base` says so.
    match run_bytes(dir, &["merge-base", "HEAD", &base])
        .ok()
        .map(|b| String::from_utf8_lossy(&b).trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        Some(from) => (base, from),
        None => ("HEAD".into(), "HEAD".into()),
    }
}

#[cfg(test)]
mod tests {
    use crate::changes::{Scope, file, list};

    fn git(dir: &std::path::Path, args: &[&str]) {
        let out = crate::test_env::command("git", dir)
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn commit(dir: &std::path::Path, name: &str) {
        std::fs::write(dir.join(name), format!("{name}\n")).unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-m", name]);
    }

    #[test]
    fn a_stacked_base_limits_the_diff_to_the_top_branch() {
        let root = crate::test_dir::TestDir::new("poimen-stack-");
        let origin = root.join("origin.git");
        let app = root.join("app");
        git(&root, &["init", "--bare", "-b", "main", "origin.git"]);
        git(&root, &["clone", origin.to_str().unwrap(), "app"]);
        commit(&app, "keep.txt");
        git(&app, &["push", "origin", "main"]);
        git(&app, &["remote", "set-head", "origin", "main"]);
        git(&app, &["checkout", "-b", "feat/x"]);
        commit(&app, "lower.txt");
        git(&app, &["push", "origin", "feat/x:feat/lower"]);
        git(&app, &["fetch", "origin"]);
        commit(&app, "upper.txt");
        let dir = app.to_str().unwrap();
        let paths = |stack: Option<&str>| -> Vec<String> {
            let l = list(dir, Scope::Base, stack, None).unwrap();
            l.files.into_iter().map(|c| c.path).collect()
        };
        assert_eq!(paths(None), ["lower.txt", "upper.txt"]);
        assert_eq!(paths(Some("feat/lower")), ["upper.txt"]);
        let l = list(dir, Scope::Base, Some("feat/lower"), None).unwrap();
        assert_eq!(l.base, "origin/feat/lower");
        // An unknown or option-like stack base falls back to the repository base.
        assert_eq!(paths(Some("feat/gone")), ["lower.txt", "upper.txt"]);
        assert_eq!(paths(Some("--oops")), ["lower.txt", "upper.txt"]);
        // A file only the lower branch changed is not part of the stacked diff.
        let stack = Some("feat/lower");
        assert!(file(dir, Scope::Base, stack, "upper.txt", false, None).is_ok());
        assert!(file(dir, Scope::Base, stack, "lower.txt", false, None).is_err());
    }

    /// `origin/main` and `origin/release/next`, each with a commit the other lacks; `origin/HEAD`
    /// is `main`.
    fn diverged() -> (crate::test_dir::TestDir, std::path::PathBuf) {
        let root = crate::test_dir::TestDir::new("poimen-stack-");
        let origin = root.join("origin.git");
        let app = root.join("app");
        git(&root, &["init", "--bare", "-b", "main", "origin.git"]);
        git(&root, &["clone", origin.to_str().unwrap(), "app"]);
        commit(&app, "keep.txt");
        git(&app, &["push", "origin", "main"]);
        git(&app, &["remote", "set-head", "origin", "main"]);
        git(&app, &["checkout", "-b", "release/next"]);
        commit(&app, "next.txt");
        git(&app, &["push", "origin", "release/next"]);
        git(&app, &["checkout", "main"]);
        commit(&app, "hotfix.txt");
        git(&app, &["push", "origin", "main"]);
        (root, app)
    }

    fn branch_with(app: &std::path::Path, from: &str, name: &str, file_name: &str) {
        git(app, &["checkout", "--no-track", "-b", name, from]);
        commit(app, file_name);
    }

    fn base_list(app: &std::path::Path, pr_base: Option<&str>) -> (String, Vec<String>) {
        let l = list(app.to_str().unwrap(), Scope::Base, pr_base, None).unwrap();
        (l.base, l.files.into_iter().map(|c| c.path).collect())
    }

    #[test]
    fn a_pull_request_into_main_lists_only_the_files_of_the_branch() {
        let (_root, app) = diverged();
        branch_with(&app, "origin/main", "fix/x", "x.txt");
        assert_eq!(
            base_list(&app, Some("main")),
            ("origin/main".into(), vec!["x.txt".to_owned()])
        );
    }

    #[test]
    fn without_a_pull_request_the_base_is_the_candidate_with_the_fewest_own_commits() {
        let (_root, app) = diverged();
        branch_with(&app, "origin/main", "fix/x", "x.txt");
        assert_eq!(
            base_list(&app, None),
            ("origin/main".into(), vec!["x.txt".to_owned()])
        );
        branch_with(&app, "origin/release/next", "feat/y", "y.txt");
        assert_eq!(
            base_list(&app, None),
            ("origin/release/next".into(), vec!["y.txt".to_owned()])
        );
    }

    #[test]
    fn a_tie_between_the_candidates_goes_to_release_next() {
        let (_root, app) = diverged();
        git(&app, &["push", "-f", "origin", "main:release/next"]);
        branch_with(&app, "origin/main", "fix/x", "x.txt");
        assert_eq!(base_list(&app, None).0, "origin/release/next");
    }
}
