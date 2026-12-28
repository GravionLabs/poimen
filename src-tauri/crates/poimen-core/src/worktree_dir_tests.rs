use super::*;
use crate::branch_worktree::for_branch;
use crate::sandbox_roots::NONE;
use crate::tasks::DEFAULT_WORKTREE_DIR;
use crate::worktree::git;
use crate::worktree::{Issue, Worktree, ensure, main_worktree, pr_worktree};
use tempfile::TempDir;

fn run(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com"];
    all.extend(args);
    git(dir, &all).unwrap()
}

/// A repository `app` with one commit; its path is the one git reports, so that created paths
/// compare equal (a canonical Windows path would be a `\\?\` one).
fn repo() -> (TempDir, PathBuf) {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("app");
    std::fs::create_dir(&repo).unwrap();
    run(&repo, &["init", "-b", "main"]);
    run(&repo, &["commit", "--allow-empty", "-m", "init"]);
    let repo = normalize(&main_worktree(&repo).unwrap());
    (tmp, repo)
}

fn make(repo: &Path, branch: &str, setting: &str) -> Worktree {
    for_branch(&NONE, repo.to_str().unwrap(), branch, Some("main"), setting).unwrap()
}

/// The lines of `.git/info/exclude` that are not comments.
fn excludes(repo: &Path) -> Vec<String> {
    std::fs::read_to_string(repo.join(".git/info/exclude"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

fn status(repo: &Path) -> String {
    run(repo, &["status", "--porcelain", "--untracked-files=all"])
}

#[test]
fn the_slug_of_a_branch_is_one_directory_name() {
    assert_eq!(branch_slug("feat/845-add_x.y"), "feat-845-add_x.y");
    assert_eq!(branch_slug(r#"a/b<c>d"e|f"#), "a-b-c-d-e-f");
}

#[test]
fn a_task_worktree_lands_below_the_default_folder_and_status_stays_clean() {
    let (_tmp, repo) = repo();
    run(&repo, &["branch", "feat/7-add-thing"]);
    let issue = Issue {
        nr: 7,
        title: "feat(x): Add thing".into(),
        url: String::new(),
    };
    let wt = ensure(
        &NONE,
        repo.to_str().unwrap(),
        &issue,
        "{type}/{nr}-{slug}",
        DEFAULT_WORKTREE_DIR,
    )
    .unwrap();
    assert!(wt.created);
    assert_eq!(
        PathBuf::from(&wt.path),
        repo.join(".worktrees").join("feat-7-add-thing")
    );
    assert_eq!(status(&repo), "");
    assert_eq!(excludes(&repo), ["/.worktrees/"]);
}

#[test]
fn paths_are_written_with_the_separators_of_the_platform() {
    let (_tmp, repo) = repo();
    // Git lists its worktrees with `/`, and the setting has one, also on Windows.
    let made = make(&repo, "feat/one", "wt/{repo}-{title}");
    let expected = repo.join("wt").join("app-feat-one");
    assert_eq!(made.path, expected.to_str().unwrap());
    let listed = crate::worktree::list_worktrees(&made.path).unwrap();
    let paths: Vec<&str> = listed.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, [repo.to_str().unwrap(), made.path.as_str()]);
    if cfg!(windows) {
        assert!(!made.path.contains('/'), "{}", made.path);
    }
}

#[test]
#[cfg(windows)]
fn a_task_titled_like_a_device_gets_a_worktree() {
    let (_tmp, repo) = repo();
    // Not a branch `nul`: Git itself cannot store that ref on Windows.
    run(&repo, &["branch", "task/7"]);
    let issue = Issue {
        nr: 7,
        title: "nul".into(),
        url: String::new(),
    };
    let made = ensure(
        &NONE,
        repo.to_str().unwrap(),
        &issue,
        "task/{nr}",
        ".worktrees/{title}",
    )
    .unwrap();
    assert_eq!(made.branch, "task/7");
    assert_eq!(
        PathBuf::from(&made.path),
        repo.join(".worktrees").join("nul-")
    );
    assert!(repo.join(".worktrees").join("nul-").is_dir());
}

#[test]
fn the_exclude_entry_is_written_once() {
    let (_tmp, repo) = repo();
    // A last line without a newline stays a line of its own.
    std::fs::write(repo.join(".git/info/exclude"), "*.log").unwrap();
    make(&repo, "one", ".worktrees");
    make(&repo, "two", ".worktrees");
    assert_eq!(excludes(&repo), ["*.log", "/.worktrees/"]);
    assert_eq!(status(&repo), "");
}

#[test]
fn a_missing_info_directory_is_created() {
    let (_tmp, repo) = repo();
    std::fs::remove_dir_all(repo.join(".git/info")).unwrap();
    make(&repo, "one", ".worktrees");
    assert_eq!(excludes(&repo), ["/.worktrees/"]);
}

#[test]
fn a_folder_an_ignore_rule_covers_gets_no_entry() {
    for rule in [".worktrees/\n", "/.worktrees\n", ".worktrees/*\n"] {
        let (_tmp, repo) = repo();
        std::fs::write(repo.join(".gitignore"), rule).unwrap();
        make(&repo, "one", ".worktrees");
        assert!(excludes(&repo).is_empty(), "{rule:?}");
        assert_eq!(status(&repo), "?? .gitignore", "{rule:?}");
    }
}

#[test]
fn an_entry_a_negated_rule_overrides_is_not_repeated() {
    let (_tmp, repo) = repo();
    std::fs::write(repo.join(".gitignore"), "!/.worktrees/\n").unwrap();
    make(&repo, "one", ".worktrees");
    make(&repo, "two", ".worktrees");
    assert_eq!(excludes(&repo), ["/.worktrees/"]);
}

#[test]
fn a_worktree_made_from_a_worktree_lands_below_the_main_checkout() {
    let (_tmp, repo) = repo();
    let first = make(&repo, "one", ".worktrees");
    let second = make(Path::new(&first.path), "two", ".worktrees");
    assert_eq!(
        PathBuf::from(second.path),
        repo.join(".worktrees").join("two")
    );
}

#[test]
fn an_existing_sibling_worktree_of_the_branch_is_reused_and_nothing_is_written() {
    let (_tmp, repo) = repo();
    let sibling = repo.with_file_name("app-one");
    let at = sibling.to_str().unwrap();
    run(&repo, &["worktree", "add", "-b", "one", at]);
    let wt = make(&repo, "one", ".worktrees");
    assert!(!wt.created);
    assert_eq!(PathBuf::from(wt.path), sibling);
    assert!(!repo.join(".worktrees").exists());
    assert!(excludes(&repo).is_empty());
}

#[test]
fn the_setting_names_another_folder_inside_the_repository() {
    let (_tmp, repo) = repo();
    let wt = make(&repo, "feat/x", "tmp/wt[1]");
    assert_eq!(
        PathBuf::from(wt.path),
        repo.join("tmp").join("wt[1]").join("feat-x")
    );
    assert_eq!(excludes(&repo), [r"/tmp/wt\[1]/"]);
    assert_eq!(status(&repo), "");
}

#[test]
fn the_repository_itself_as_the_folder_excludes_only_the_worktree() {
    let (_tmp, repo) = repo();
    let wt = make(&repo, "one", ".");
    assert_eq!(PathBuf::from(wt.path), repo.join("one"));
    assert_eq!(excludes(&repo), ["/one/"]);
}

#[test]
fn a_dot_dot_or_absolute_folder_is_outside_and_writes_no_entry() {
    let (_tmp, repo) = repo();
    let base = repo.parent().unwrap().to_path_buf();
    let wt = make(&repo, "one", "../trees");
    assert_eq!(PathBuf::from(wt.path), base.join("trees").join("one"));
    let far = base.join("far");
    let wt = make(&repo, "two", far.to_str().unwrap());
    assert_eq!(PathBuf::from(wt.path), far.join("two"));
    assert!(excludes(&repo).is_empty());
}

#[test]
fn a_template_gives_the_whole_path_as_before() {
    let (_tmp, repo) = repo();
    let wt = make(&repo, "feat/x", "../{repo}-{nr}");
    assert_eq!(PathBuf::from(wt.path), repo.with_file_name("app-feat-x"));
    assert!(excludes(&repo).is_empty());
    // Inside the repository, only that worktree is excluded.
    make(&repo, "two", "docs/{slug}");
    assert_eq!(excludes(&repo), ["/docs/two/"]);
}

#[test]
fn a_refused_start_writes_no_entry() {
    let (_tmp, repo) = repo();
    for_branch(
        &NONE,
        repo.to_str().unwrap(),
        "one",
        Some("nope"),
        DEFAULT_WORKTREE_DIR,
    )
    .unwrap_err();
    assert!(excludes(&repo).is_empty());
}

/// A clone of `repo` whose `origin` has pull request `1` at the head of `main`.
fn clone_with_pull_request(origin: &Path) -> PathBuf {
    run(origin, &["update-ref", "refs/pull/1/head", "main"]);
    let base = origin.parent().unwrap();
    run(base, &["clone", origin.to_str().unwrap(), "clone"]);
    base.join("clone")
}

#[test]
fn a_pull_request_worktree_lands_below_the_folder_or_next_to_the_repository_for_a_template() {
    let (_tmp, origin) = repo();
    let clone = clone_with_pull_request(&origin);
    let dir = clone.to_str().unwrap();
    let wt = pr_worktree(dir, 1, None, DEFAULT_WORKTREE_DIR).unwrap();
    assert_eq!(
        PathBuf::from(&wt.path),
        clone.join(".worktrees").join("pr-1")
    );
    assert_eq!(status(&clone), "");
    run(&clone, &["worktree", "remove", &wt.path]);
    let wt = pr_worktree(dir, 1, None, "../{repo}-{nr}").unwrap();
    assert_eq!(
        PathBuf::from(wt.path),
        clone.parent().unwrap().join("clone-pr1")
    );
}

#[test]
fn a_sibling_pull_request_worktree_on_another_branch_is_still_returned() {
    let (_tmp, origin) = repo();
    let clone = clone_with_pull_request(&origin);
    let sibling = clone.parent().unwrap().join("clone-pr1");
    let at = sibling.to_str().unwrap();
    run(&clone, &["worktree", "add", "-b", "mine", at]);
    let wt = pr_worktree(clone.to_str().unwrap(), 1, None, DEFAULT_WORKTREE_DIR).unwrap();
    assert_eq!(
        (PathBuf::from(wt.path), wt.branch.as_str(), wt.created),
        (sibling, "mine", false)
    );
}

/// A sandboxed agent that may write `<tmp>/app`, the main checkout.
#[cfg(unix)]
mod shared {
    use super::super::*;
    use crate::branch_worktree::{for_branch, for_ref};
    use crate::sandbox_roots::{Roots, load_from, record};
    use crate::test_dir::TestDir;
    use crate::worktree::tests::run;
    use std::os::unix::fs::symlink;

    fn case() -> (TestDir, PathBuf, PathBuf) {
        let dir = TestDir::new("poimen-worktree-place-");
        let root = dir.canonicalize().unwrap();
        let app = root.join("app");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(root.join("elsewhere")).unwrap();
        run(&app, &["init", "-q", "-b", "main"]);
        run(&app, &["commit", "-q", "--allow-empty", "-m", "init"]);
        let roots = Roots {
            common: vec![app.join(".git")],
            write: vec![app.clone()],
        };
        record(&root.join("settings"), &app, roots, Vec::new()).unwrap();
        (dir, root, app)
    }

    #[test]
    fn a_worktree_is_not_made_through_a_link_an_agent_could_have_put_there() {
        let (_dir, root, app) = case();
        let repo = app.to_str().unwrap();
        symlink(root.join("elsewhere"), app.join(".worktrees")).unwrap();
        let records = load_from(&root.join("settings"));
        {
            let branch = for_branch(&records, repo, "x", Some("main"), ".worktrees").map(drop);
            let detached = for_ref(&records, repo, "main", ".worktrees").map(drop);
            // The user's own link leads into the checkout, where the agent's link leads out.
            symlink(app.join(".worktrees"), root.join("trees")).unwrap();
            let through = for_branch(&records, repo, "x", Some("main"), "../trees").map(drop);
            for made in [branch, detached, through] {
                assert!(made.unwrap_err().contains("is a link a sandboxed agent"));
            }
        }
        assert_eq!(
            std::fs::read_dir(root.join("elsewhere")).unwrap().count(),
            0
        );
        assert_eq!(run(&app, &["branch", "--format=%(refname:short)"]), "main");
    }

    #[test]
    fn a_link_only_the_user_could_make_and_a_plain_directory_are_used() {
        let (_dir, root, app) = case();
        let repo = app.to_str().unwrap();
        symlink(root.join("elsewhere"), root.join("trees")).unwrap();
        let records = load_from(&root.join("settings"));
        {
            for_branch(&records, repo, "x", Some("main"), "../trees").unwrap();
            for_branch(&records, repo, "y", Some("main"), ".worktrees").unwrap();
        }
        assert!(root.join("elsewhere/x/.git").exists());
        assert!(app.join(".worktrees/y/.git").exists());
    }

    #[test]
    fn the_exclude_file_is_not_written_through_a_link() {
        let (_dir, root, app) = case();
        let theirs = root.join("elsewhere/profile");
        std::fs::write(&theirs, "mine\n").unwrap();
        let exclude = app.join(".git/info/exclude");
        let _ = std::fs::remove_file(&exclude);
        std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
        symlink(&theirs, &exclude).unwrap();
        let records = load_from(&root.join("settings"));
        {
            let made = for_branch(
                &records,
                app.to_str().unwrap(),
                "x",
                Some("main"),
                "made-here",
            );
            assert!(made.unwrap_err().contains("is a link a sandboxed agent"));
        }
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "mine\n");
    }
}
