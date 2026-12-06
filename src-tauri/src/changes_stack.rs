//! The base the Changes diff compares against (#1341): the base of the repository, or the head
//! branch of another open pull request when the branch is stacked on it.

use crate::changes::Scope;
use crate::git::{base_ref, run_bytes};

/// The ref the scope compares against and the revision the old content is read from.
/// `stack` is the branch a stacked pull request targets: when `origin/<stack>` exists it replaces
/// the base of the repository.
pub(crate) fn resolve(dir: &str, scope: Scope, stack: Option<&str>) -> (String, String) {
    if scope == Scope::Uncommitted {
        return ("HEAD".into(), "HEAD".into());
    }
    let stacked = stack
        .filter(|b| crate::pull_request::valid_ref(b))
        .map(|b| format!("origin/{b}"))
        .filter(|r| run_bytes(dir, &["rev-parse", "--verify", "--quiet", r]).is_ok());
    let Some(base) = stacked.or_else(|| base_ref(dir)) else {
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
        let out = crate::gui_path::command("git")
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
}
