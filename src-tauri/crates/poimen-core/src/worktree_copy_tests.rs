use super::*;
use crate::sandbox_roots::NONE;
use crate::worktree::git;
use tempfile::TempDir;

fn run(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com"];
    all.extend(args);
    git(dir, &all).unwrap()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// `path` without the verbatim prefix `\\?\` that `canonicalize` adds on Windows: git cannot
/// create a worktree below such a path.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}

const IGNORE: &str = ".env\n*.local.json\nsecrets/\nlink-*\n.worktrees/\n";

/// A repository `app` (main worktree) with `.gitignore` and a linked worktree `wt` on `feat/x`.
struct Fixture {
    tmp: TempDir,
    repo: PathBuf,
    wt: PathBuf,
}

impl Fixture {
    fn new(project: Option<&str>, include: Option<&str>) -> Self {
        let tmp = TempDir::new().unwrap();
        let base = plain(&fs::canonicalize(tmp.path()).unwrap());
        run(&base, &["init", "-q", "-b", "main", "app"]);
        let repo = base.join("app");
        write(&repo.join(".gitignore"), IGNORE);
        if let Some(text) = project {
            write(&repo.join(crate::project::PROJECT_FILE), text);
        }
        if let Some(text) = include {
            write(&repo.join(INCLUDE_FILE), text);
        }
        run(&repo, &["add", "."]);
        run(&repo, &["commit", "-q", "-m", "init"]);
        let wt = base.join("wt");
        run(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feat/x",
                wt.to_str().unwrap(),
            ],
        );
        Self { tmp, repo, wt }
    }

    fn worktree(&self, created: bool) -> Worktree {
        Worktree {
            path: self.wt.to_string_lossy().into_owned(),
            branch: "feat/x".into(),
            created,
        }
    }

    /// `trustedProjects` with the current project files of the main worktree trusted.
    fn trusted(&self) -> BTreeMap<String, String> {
        let root = crate::git::toplevel(self.repo.to_str().unwrap()).unwrap();
        let hash = Sources::read(&root).hash().unwrap();
        BTreeMap::from([(root, hash)])
    }

    fn copy(&self, patterns: &[&str]) -> CopyReport {
        let patterns: Vec<String> = patterns.iter().map(|p| (*p).to_owned()).collect();
        copy_ignored(&NONE, &self.repo, &self.wt, &patterns)
    }
}

fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list
}

#[test]
fn copies_the_ignored_files_that_match_paths_and_globs() {
    let f = Fixture::new(None, None);
    write(&f.repo.join(".env"), "KEY=1");
    write(&f.repo.join("config/app.local.json"), "{}");
    write(&f.repo.join("config/deep/db.local.json"), "{}");
    write(&f.repo.join("secrets/a/key.pem"), "pem");
    write(&f.repo.join("sub/.env"), "nested, not listed");
    let report = f.copy(&[".env", "config/**/*.local.json", "secrets"]);
    assert_eq!(
        sorted(report.copied),
        [
            ".env",
            "config/app.local.json",
            "config/deep/db.local.json",
            "secrets/a/key.pem"
        ]
    );
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(fs::read_to_string(f.wt.join(".env")).unwrap(), "KEY=1");
    assert!(f.wt.join("secrets/a/key.pem").is_file());
    assert!(
        !f.wt.join("sub/.env").exists(),
        "patterns are relative to the root"
    );
}

#[test]
fn never_overwrites_a_file_of_the_worktree() {
    let f = Fixture::new(None, None);
    write(&f.repo.join(".env"), "main");
    write(&f.wt.join(".env"), "mine");
    let report = f.copy(&[".env"]);
    assert!(report.copied.is_empty());
    assert_eq!(
        report.skipped,
        [(".env".to_owned(), "exists in the worktree".to_owned())]
    );
    assert_eq!(fs::read_to_string(f.wt.join(".env")).unwrap(), "mine");
}

#[test]
fn copies_neither_tracked_nor_untracked_files_that_are_not_ignored() {
    let f = Fixture::new(None, None);
    write(&f.repo.join("notes.txt"), "untracked, not ignored");
    write(&f.wt.join(".gitignore"), "changed");
    let report = f.copy(&["notes.txt", ".gitignore", "*"]);
    assert!(report.copied.is_empty(), "{:?}", report.copied);
    assert!(!f.wt.join("notes.txt").exists());
    assert_eq!(
        fs::read_to_string(f.wt.join(".gitignore")).unwrap(),
        "changed"
    );
}

#[test]
fn refuses_patterns_outside_the_root() {
    let f = Fixture::new(None, None);
    write(&f.tmp.path().join("outside.local.json"), "{}");
    let report = f.copy(&["../outside.local.json", "/etc/hosts", "!x", ":(top)x"]);
    assert!(report.copied.is_empty());
    let reasons: Vec<&str> = report.skipped.iter().map(|(_, r)| r.as_str()).collect();
    assert_eq!(
        reasons,
        [
            "leaves the repository",
            "not relative to the repository root",
            "negation is not supported",
            "pathspec magic is not supported"
        ]
    );
}

#[cfg(unix)]
#[test]
fn never_follows_a_symlink_out_of_the_repository() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new(None, None);
    let outside = f.tmp.path().join("secret.txt");
    write(&outside, "outside");
    symlink(&outside, f.repo.join("link-out")).unwrap();
    write(&f.repo.join(".env"), "inside");
    symlink(f.repo.join(".env"), f.repo.join("link-in")).unwrap();
    let report = f.copy(&["link-*"]);
    assert_eq!(report.copied, ["link-in"]);
    assert_eq!(
        report.skipped,
        [(
            "link-out".to_owned(),
            "a symlink out of the repository".to_owned()
        )]
    );
    assert!(fs::symlink_metadata(f.wt.join("link-out")).is_err());
    assert_eq!(fs::read_to_string(f.wt.join("link-in")).unwrap(), "inside");
}

#[cfg(unix)]
#[test]
fn creates_no_directory_through_a_symlink_of_the_worktree() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new(None, None);
    let outside = f.tmp.path().join("elsewhere");
    fs::create_dir(&outside).unwrap();
    write(&f.repo.join("secrets/key.pem"), "pem");
    symlink(&outside, f.wt.join("secrets")).unwrap();
    let report = f.copy(&["secrets"]);
    assert!(report.copied.is_empty());
    assert_eq!(report.skipped.len(), 1);
    assert!(!outside.join("key.pem").exists());
}

#[test]
fn reads_the_project_file_and_the_include_file() {
    let project = r#"{"worktree": {"copy": [".env", 3, ""]}}"#;
    let f = Fixture::new(
        Some(project),
        Some("# local settings\n\n  *.local.json  \n"),
    );
    let root = f.repo.to_string_lossy().into_owned();
    let sources = Sources::read(&root);
    assert_eq!(patterns(&sources), [".env", "*.local.json"]);
    let loaded = crate::project::parse("p", project, "linux");
    assert_eq!(
        loaded.warnings,
        [
            "p: worktree.copy[1]: expected a path or glob",
            "p: worktree.copy[2]: expected a path or glob"
        ]
    );
    let listed: Vec<_> = sources
        .commands()
        .into_iter()
        .map(|c| (c.what, c.command))
        .collect();
    assert_eq!(
        listed,
        [
            ("worktree copy".to_owned(), ".env".to_owned()),
            ("worktree copy".to_owned(), "*.local.json".to_owned())
        ]
    );
}

#[test]
fn the_include_file_is_part_of_the_trusted_content() {
    let f = Fixture::new(Some(r#"{"setup": "true"}"#), None);
    let root = f.repo.to_string_lossy().into_owned();
    let before = Sources::read(&root).hash();
    write(&f.repo.join(INCLUDE_FILE), ".env\n");
    let after = Sources::read(&root);
    assert_ne!(
        after.hash(),
        before,
        "a changed include file revokes the trust"
    );
    let only = Fixture::new(None, Some(".env\n"));
    let sources = Sources::read(only.repo.to_str().unwrap());
    assert!(matches!(
        crate::trust::gate(&sources, &BTreeMap::new(), None),
        Gate::Ask(r) if r.files.iter().any(|p| p.ends_with(INCLUDE_FILE))
    ));
}

#[test]
fn an_untrusted_project_copies_nothing() {
    let f = Fixture::new(Some(r#"{"worktree": {"copy": [".env"]}}"#), None);
    write(&f.repo.join(".env"), "KEY=1");
    let report = after_create(
        &NONE,
        f.repo.to_str().unwrap(),
        &f.worktree(true),
        &BTreeMap::new(),
    );
    assert!(report.untrusted);
    assert!(report.copied.is_empty());
    assert!(!f.wt.join(".env").exists());
}

#[test]
fn a_trusted_project_copies_into_a_new_worktree_only() {
    let f = Fixture::new(None, Some(".env\n"));
    write(&f.repo.join(".env"), "KEY=1");
    let trusted = f.trusted();
    // A reused worktree is never changed.
    let reused = after_create(
        &NONE,
        f.repo.to_str().unwrap(),
        &f.worktree(false),
        &trusted,
    );
    assert_eq!(reused, CopyReport::default());
    assert!(!f.wt.join(".env").exists());
    // From the linked worktree too: the files come from the main worktree.
    let report = after_create(&NONE, f.wt.to_str().unwrap(), &f.worktree(true), &trusted);
    assert_eq!(report.copied, [".env"]);
    assert_eq!(fs::read_to_string(f.wt.join(".env")).unwrap(), "KEY=1");
}

#[test]
fn task_worktree_copies_the_listed_files_of_a_trusted_project() {
    let f = Fixture::new(Some(r#"{"worktree": {"copy": [".env"]}}"#), None);
    write(&f.repo.join(".env"), "KEY=1");
    let home = f.tmp.path().join("home");
    let config = crate::settings::config_path(&home);
    let (root, hash) = f.trusted().into_iter().next().unwrap();
    let text = serde_json::json!({
        "trustedProjects": { root: hash },
        "tasks": { "worktreeDir": "../task-{nr}" },
    });
    write(&config, &text.to_string());
    let issue = crate::worktree::Issue {
        nr: 7,
        title: "feat(x): Add thing".into(),
        url: String::new(),
    };
    let base = f.tmp.path();
    run(base, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    let origin = base.join("origin.git");
    run(
        &f.repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    run(&f.repo, &["push", "-q", "origin", "main"]);
    let repo = f.repo.to_str().unwrap();
    let wt = crate::worktree::task_worktree(&NONE, Some(&home), repo, &issue, "agent").unwrap();
    assert!(wt.created);
    assert_eq!(
        fs::read_to_string(Path::new(&wt.path).join(".env")).unwrap(),
        "KEY=1"
    );
    // Without a home nothing is trusted.
    let issue = crate::worktree::Issue { nr: 8, ..issue };
    let wt = crate::worktree::task_worktree(&NONE, None, repo, &issue, "agent").unwrap();
    assert!(wt.created);
    assert!(!Path::new(&wt.path).join(".env").exists());
}
