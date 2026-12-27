use super::*;
use crate::project::PROJECT_FILE;
use crate::trust::sha256_hex;
use serde_json::json;
use std::cell::RefCell;
use tempfile::TempDir;

fn run(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com"];
    all.extend(args);
    git(dir, &all).unwrap()
}

/// A repository `name` without origin on `main`, with `topic` one commit ahead; `project` is
/// committed as its project file.
fn repo(tmp: &Path, name: &str, project: Option<&str>) -> PathBuf {
    let repo = tmp.join("src").join(name);
    std::fs::create_dir_all(&repo).unwrap();
    run(&repo, &["init", "-b", "main"]);
    if let Some(text) = project {
        std::fs::create_dir_all(repo.join(".poimen")).unwrap();
        std::fs::write(repo.join(PROJECT_FILE), text).unwrap();
        run(&repo, &["add", "."]);
    }
    run(&repo, &["commit", "--allow-empty", "-m", "init"]);
    run(&repo, &["branch", "topic"]);
    run(&repo, &["checkout", "-q", "topic"]);
    run(&repo, &["commit", "--allow-empty", "-m", "topic"]);
    run(&repo, &["checkout", "-q", "main"]);
    repo
}

fn spec(repo: &str, base: Option<&str>) -> RepoSpec {
    RepoSpec {
        owner: "o".into(),
        repo: repo.into(),
        base: base.map(str::to_owned),
    }
}

/// Records each run; fails when the command is `fail`.
#[derive(Default)]
struct Fake(RefCell<Vec<(PathBuf, BTreeMap<String, String>)>>);

impl ProcessRunner for Fake {
    fn run(
        &self,
        argv: &[String],
        cwd: &Path,
        env: &BTreeMap<String, String>,
        timeout: Duration,
        cap: usize,
    ) -> Result<RunResult, String> {
        assert_eq!((timeout, cap), (SETUP_TIMEOUT, OUTPUT_CAP));
        self.0.borrow_mut().push((cwd.to_path_buf(), env.clone()));
        let fail = argv.last().is_some_and(|c| c == "fail");
        Ok(RunResult {
            exit_code: Some(if fail { 1 } else { 0 }),
            timed_out: false,
            output: if fail { "boom".into() } else { String::new() },
            truncated: false,
        })
    }
}

fn branches(repo: &Path) -> String {
    run(repo, &["branch", "--format=%(refname:short)"])
}

fn worktrees(repo: &Path) -> usize {
    parse_worktrees(&run(repo, &["worktree", "list", "--porcelain"])).len()
}

#[test]
fn creates_one_worktree_per_repository_on_one_branch_and_the_record() {
    let tmp = TempDir::new().unwrap();
    let api = repo(tmp.path(), "api", None);
    let web = repo(tmp.path(), "web", None);
    let tasks = tmp.path().join("tasks");
    let repos = [
        (spec("api", None), api.clone()),
        (spec("web", Some("topic")), web.clone()),
    ];
    let fake = Fake::default();
    let created = create(
        &tasks,
        "Add login!",
        "feat/login",
        &repos,
        &BTreeMap::new(),
        &fake,
    )
    .unwrap();

    let folder = tasks.join("Add-login");
    let record = &created.record;
    assert_eq!(record.folder, folder.to_string_lossy());
    assert_eq!(record.branch, "feat/login");
    assert_eq!(record.repos.len(), 2);
    assert_eq!(record.repos[0].path, folder.join("api").to_string_lossy());
    assert_eq!(record.repos[0].base, "main");
    assert_eq!(record.repos[1].base, "topic");
    for r in &record.repos {
        let path = Path::new(&r.path);
        assert_eq!(run(path, &["branch", "--show-current"]), "feat/login");
    }
    let web_wt = Path::new(&record.repos[1].path);
    assert_eq!(
        run(web_wt, &["rev-parse", "HEAD"]),
        run(&web, &["rev-parse", "topic"])
    );
    let stored: TaskRecord =
        serde_json::from_str(&std::fs::read_to_string(folder.join(TASK_FILE)).unwrap()).unwrap();
    assert_eq!(&stored, record);
    assert!(created.setups.iter().all(|s| s.plan == "none"));
    assert!(fake.0.borrow().is_empty());

    // A second task of the same name gets a folder of its own.
    let again = create(
        &tasks,
        "Add login!",
        "feat/other",
        &repos,
        &BTreeMap::new(),
        &fake,
    )
    .unwrap();
    assert_eq!(
        again.record.folder,
        tasks.join("Add-login-2").to_string_lossy()
    );
}

#[test]
fn a_failing_second_repository_rolls_back_the_first_and_is_named() {
    let tmp = TempDir::new().unwrap();
    let api = repo(tmp.path(), "api", None);
    let web = repo(tmp.path(), "web", None);
    let tasks = tmp.path().join("tasks");
    let repos = [
        (spec("api", None), api.clone()),
        (spec("web", Some("nope")), web.clone()),
    ];
    let err = create(
        &tasks,
        "t",
        "feat/x",
        &repos,
        &BTreeMap::new(),
        &Fake::default(),
    )
    .unwrap_err();

    assert_eq!(err.repo.as_deref(), Some("o/web"));
    assert!(err.message.contains("nope"), "{}", err.message);
    assert!(err.to_string().starts_with("o/web: "), "{err}");
    assert!(!tasks.join("t").exists());
    assert_eq!(worktrees(&api), 1);
    assert!(!branches(&api).contains("feat/x"), "{}", branches(&api));
}

#[test]
fn an_existing_branch_is_checked_out_and_kept_on_rollback() {
    let tmp = TempDir::new().unwrap();
    let api = repo(tmp.path(), "api", None);
    let web = repo(tmp.path(), "web", Some(r#"{"setup":"fail"}"#));
    let tasks = tmp.path().join("tasks");
    let tip = run(&api, &["rev-parse", "topic"]);

    // `topic` exists in `api`: its worktree has that commit, whatever the base says.
    let repos = [(spec("api", Some("main")), api.clone())];
    let created = create(
        &tasks,
        "t",
        "topic",
        &repos,
        &BTreeMap::new(),
        &Fake::default(),
    )
    .unwrap();
    let wt = Path::new(&created.record.repos[0].path);
    assert_eq!(run(wt, &["rev-parse", "HEAD"]), tip);
    run(&api, &["worktree", "remove", &created.record.repos[0].path]);

    // A failed setup in `web` (trusted) rolls back; the existing `topic` of `api` stays.
    let text = std::fs::read_to_string(web.join(PROJECT_FILE)).unwrap();
    let trusted = BTreeMap::from([(web.to_string_lossy().into_owned(), sha256_hex(&text))]);
    let repos = [
        (spec("api", None), api.clone()),
        (spec("web", None), web.clone()),
    ];
    let err = create(&tasks, "u", "topic", &repos, &trusted, &Fake::default()).unwrap_err();
    assert_eq!(err.repo.as_deref(), Some("o/web"));
    assert!(
        err.message.contains("setup command failed (exit 1)"),
        "{}",
        err.message
    );
    assert_eq!(run(&api, &["rev-parse", "topic"]), tip);
    assert_eq!(worktrees(&api), 1);
    assert_eq!(worktrees(&web), 1);
    assert!(!tasks.join("u").exists());
}

#[test]
fn a_branch_checked_out_elsewhere_is_an_error() {
    let tmp = TempDir::new().unwrap();
    let api = repo(tmp.path(), "api", None);
    let tasks = tmp.path().join("tasks");
    let err = create(
        &tasks,
        "t",
        "main",
        &[(spec("api", None), api)],
        &BTreeMap::new(),
        &Fake::default(),
    )
    .unwrap_err();
    assert!(
        err.message.contains("already checked out"),
        "{}",
        err.message
    );
    assert!(!tasks.join("t").exists());
}

#[test]
fn only_a_trusted_repository_runs_its_setup() {
    let tmp = TempDir::new().unwrap();
    let text = r#"{"setup":"make"}"#;
    let api = repo(tmp.path(), "api", Some(text));
    let web = repo(tmp.path(), "web", Some(text));
    let tasks = tmp.path().join("tasks");
    // Trusted at the clone of `api` only.
    let trusted = BTreeMap::from([(api.to_string_lossy().into_owned(), sha256_hex(text))]);
    let repos = [
        (spec("api", None), api.clone()),
        (spec("web", None), web.clone()),
    ];
    let fake = Fake::default();
    let created = create(&tasks, "t", "feat/x", &repos, &trusted, &fake).unwrap();

    let plans: Vec<_> = created
        .setups
        .iter()
        .map(|s| (s.repo.as_str(), s.plan))
        .collect();
    assert_eq!(plans, [("o/api", "ran"), ("o/web", "untrusted")]);
    let runs = fake.0.borrow();
    assert_eq!(runs.len(), 1);
    let (cwd, env) = &runs[0];
    assert_eq!(cwd, &tasks.join("t").join("api"));
    assert_eq!(env["POIMEN_BRANCH"], "feat/x");
    assert_eq!(env["POIMEN_WORKTREE_PATH"], cwd.to_string_lossy());
}

/// The clone path the app trusts differs from the path git prints for it (on Windows forward
/// slashes; here a symlink git resolves): the trust at the clone path still runs the setup.
#[cfg(unix)]
#[test]
fn trust_at_the_clone_path_matches_when_git_prints_another_path() {
    let tmp = TempDir::new().unwrap();
    let text = r#"{"setup":"make"}"#;
    let real = repo(tmp.path(), "api", Some(text));
    let link = tmp.path().join("link-api");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_ne!(main_worktree(&link).unwrap(), link);
    let trusted = BTreeMap::from([(link.to_string_lossy().into_owned(), sha256_hex(text))]);
    let tasks = tmp.path().join("tasks");
    let fake = Fake::default();
    let created = create(
        &tasks,
        "t",
        "feat/x",
        &[(spec("api", None), link.clone())],
        &trusted,
        &fake,
    )
    .unwrap();

    assert_eq!(created.setups[0].plan, "ran");
    assert_eq!(fake.0.borrow().len(), 1);
}

#[test]
fn repositories_with_one_name_get_the_owner_in_their_directory() {
    let a = RepoSpec {
        owner: "a".into(),
        repo: "app".into(),
        base: None,
    };
    let b = RepoSpec {
        owner: "b".into(),
        repo: "app".into(),
        base: None,
    };
    let c = RepoSpec {
        owner: "b".into(),
        repo: "lib".into(),
        base: None,
    };
    let dirs = repo_dirs(&[
        (a, PathBuf::new()),
        (b, PathBuf::new()),
        (c, PathBuf::new()),
    ]);
    assert_eq!(dirs, ["a-app", "b-app", "lib"]);
}

#[test]
fn invalid_input_creates_nothing() {
    let tmp = TempDir::new().unwrap();
    let tasks = tmp.path().join("tasks");
    let fake = Fake::default();
    let none = BTreeMap::new();
    assert!(
        create(
            &tasks,
            " ",
            "b",
            &[(spec("a", None), PathBuf::new())],
            &none,
            &fake
        )
        .is_err()
    );
    assert!(create(&tasks, "t", "b", &[], &none, &fake).is_err());
    let twice = [
        (spec("a", None), PathBuf::new()),
        (spec("A", None), PathBuf::new()),
    ];
    let err = create(&tasks, "t", "b", &twice, &none, &fake).unwrap_err();
    assert_eq!(err.repo.as_deref(), Some("o/A"));
    let api = repo(tmp.path(), "api", None);
    let err = create(
        &tasks,
        "t",
        "bad..name",
        &[(spec("api", None), api)],
        &none,
        &fake,
    )
    .unwrap_err();
    assert!(
        err.message.contains("not a valid branch name"),
        "{}",
        err.message
    );
    assert!(!tasks.join("t").exists());
}

#[test]
fn tasks_dir_defaults_beside_the_repositories_and_follows_the_setting() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path();
    let abs = home.to_string_lossy().into_owned();
    let dir = |config: Value| tasks_dir(&config, Some(home)).unwrap();
    assert_eq!(dir(Value::Null), home.join("Source").join(".poimen-tasks"));
    assert_eq!(
        dir(json!({"reposDir": format!("{abs}/git/{{owner}}/{{repo}}")})),
        home.join("git").join(".poimen-tasks")
    );
    assert_eq!(
        dir(json!({"reposDir": format!("{abs}/git/repo-{{repo}}")})),
        home.join("git").join(".poimen-tasks")
    );
    assert_eq!(dir(json!({"tasksDir": "~/tasks"})), home.join("tasks"));
    assert_eq!(dir(json!({"tasksDir": format!("{abs}/t")})), home.join("t"));
    assert!(tasks_dir(&json!({"tasksDir": "rel"}), Some(home)).is_err());
    assert!(tasks_dir(&Value::Null, None).is_err());
}

#[test]
fn folder_names_are_safe() {
    assert_eq!(folder_name("Add login / OAuth"), "Add-login-OAuth");
    assert_eq!(folder_name("../.."), "task");
    assert_eq!(folder_name("#12 fix: crash"), "12-fix-crash");
}

#[cfg(unix)]
#[test]
fn the_base_of_a_task_gives_up_on_a_fetch_that_hangs() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    crate::worktree::git(repo, &["init", "-q"]).unwrap();
    crate::worktree::git(repo, &["remote", "add", "origin", "."]).unwrap();
    crate::remote_git::tests::hang_origin(repo);
    let err = crate::remote_git::with_limit(std::time::Duration::from_secs(1), || {
        resolve_base(repo, None)
    });
    assert_eq!(
        err.unwrap_err(),
        "git fetch origin did not answer within 1 s"
    );
}
