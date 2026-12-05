//! `repo.list` and `repo.clone` (#1717) end to end: a real server on a temp socket, a temp home
//! whose `config.json` holds the source roots, and fake `gh`, `az` and `git` that clone a bare
//! local `origin` and point the clone's `origin` at the provider's URL (with an `insteadOf` back
//! to the bare one), so no test needs the network. Never the user's server, home or config.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use poimen_client::protocol::{ErrorCode, RepoCloneResult, RepoListResult};
use poimen_client::{Client, ClientError};
use poimen_core::azure_devops::Runner;
use poimen_core::github::Output;
use poimen_core::repo_list::GitRunner;
use poimen_core::repos::Gh;
use poimen_core::settings;
use poimen_server::{Config, PtyHost, Server};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = poimen_core::gui_path::command("git")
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
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn ok(stdout: &str) -> io::Result<Output> {
    Ok(Output {
        code: Some(0),
        stdout: stdout.to_owned(),
        stderr: String::new(),
    })
}

fn failed(stderr: &str) -> io::Result<Output> {
    Ok(Output {
        code: Some(128),
        stdout: String::new(),
        stderr: stderr.to_owned(),
    })
}

/// Clones the bare `origin` into `path` and makes its `origin` look like `url`.
fn clone_as(origin: &Path, url: &str, path: &str) {
    let parent = Path::new(path).parent().unwrap();
    git(parent, &["clone", origin.to_str().unwrap(), path]);
    let path = Path::new(path);
    git(path, &["remote", "set-url", "origin", url]);
    git(
        path,
        &[
            "config",
            &format!("url.{}.insteadOf", origin.display()),
            url,
        ],
    );
}

struct FakeGh {
    origin: PathBuf,
    calls: Mutex<Vec<Vec<String>>>,
    /// What `gh repo list` answers.
    listing: String,
}

impl Gh for FakeGh {
    fn run(&self, args: &[String]) -> io::Result<Output> {
        self.calls.lock().unwrap().push(args.to_vec());
        match args
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice()
        {
            [
                "repo",
                "list",
                "acme",
                "--limit",
                "1000",
                "--json",
                "name,isArchived,description",
            ] => ok(&self.listing),
            ["repo", "clone", name, path] => {
                clone_as(
                    &self.origin,
                    &format!("https://github.com/{name}.git"),
                    path,
                );
                ok("")
            }
            other => Err(io::Error::other(format!("unexpected gh {other:?}"))),
        }
    }
}

struct FakeAz {
    listing: String,
}

impl Runner for FakeAz {
    fn az(&self, args: &[String]) -> io::Result<Output> {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(&a[..2], ["repos", "list"], "{a:?}");
        assert!(a.contains(&"https://dev.azure.com/org"), "{a:?}");
        assert!(a.contains(&"My%20Proj") || a.contains(&"My Proj"), "{a:?}");
        ok(&self.listing)
    }

    fn now(&self) -> Duration {
        Duration::ZERO
    }
}

struct FakeGit {
    origin: PathBuf,
    calls: Mutex<Vec<Vec<String>>>,
    /// A failure message: every clone fails with it.
    fail: Option<String>,
}

impl GitRunner for FakeGit {
    fn run(&self, args: &[String]) -> io::Result<Output> {
        self.calls.lock().unwrap().push(args.to_vec());
        if let Some(message) = &self.fail {
            return failed(message);
        }
        let [verb, dashes, url, path] = args else {
            return Err(io::Error::other(format!("unexpected git {args:?}")));
        };
        assert_eq!((verb.as_str(), dashes.as_str()), ("clone", "--"));
        clone_as(&self.origin, url, path);
        ok("")
    }
}

const GH_LISTING: &str = r#"[
  {"name": "web", "isArchived": false, "description": "The site"},
  {"name": "app", "isArchived": false, "description": ""},
  {"name": "old", "isArchived": true, "description": null}
]"#;

fn az_listing() -> String {
    let url = |n: &str| {
        format!(
            "https://dev.azure.com/org/My%20Proj/_git/{}",
            n.replace(' ', "%20")
        )
    };
    serde_json::json!([
        {"id": "1", "name": "svc", "remoteUrl": url("svc"), "isDisabled": false},
        {"id": "2", "name": "My App!", "remoteUrl": url("My App!"), "isDisabled": false},
        {"id": "3", "name": "gone", "remoteUrl": url("gone"), "isDisabled": true}
    ])
    .to_string()
}

struct Env {
    guard: ServerDir,
    dir: PathBuf,
    gh_root: PathBuf,
    az_root: PathBuf,
    gh: Arc<FakeGh>,
    git: Arc<FakeGit>,
}

impl Env {
    fn new(git_failure: Option<&str>) -> Self {
        let guard = ServerDir::new("poimen-repo-roots-");
        let dir = PathBuf::from(
            guard
                .canonicalize()
                .unwrap()
                .to_string_lossy()
                .trim_start_matches(r"\\?\"),
        );
        let origin = dir.join("origin.git");
        let seed = dir.join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        git(&dir, &["init", "--bare", "-b", "main", "origin.git"]);
        git(&seed, &["init", "-b", "main"]);
        std::fs::write(seed.join("a.txt"), "a").unwrap();
        git(&seed, &["add", "."]);
        git(&seed, &["commit", "-m", "init"]);
        git(
            &seed,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        git(&seed, &["push", "origin", "main"]);
        let home = dir.join("home");
        let gh_root = dir.join("src").join("acme");
        let az_root = dir.join("src").join("azure");
        std::fs::create_dir_all(settings::config_dir(&home)).unwrap();
        let config = serde_json::json!({ "sourceRoots": [
            {"path": gh_root, "provider": "github", "url": "https://github.com/acme"},
            {"path": az_root, "provider": "azure-devops",
             "url": "https://dev.azure.com/org/My%20Proj"}
        ]});
        std::fs::write(settings::config_path(&home), config.to_string()).unwrap();
        Self {
            guard,
            gh_root,
            az_root,
            gh: Arc::new(FakeGh {
                origin: origin.clone(),
                calls: Mutex::new(Vec::new()),
                listing: GH_LISTING.to_owned(),
            }),
            git: Arc::new(FakeGit {
                origin,
                calls: Mutex::new(Vec::new()),
                fail: git_failure.map(str::to_owned),
            }),
            dir,
        }
    }

    fn start(&self) -> Client {
        let config = Config {
            socket: self.guard.join("run").join("server.sock"),
            state_file: self.dir.join("state").join("server.json"),
            history_dir: self.dir.join("state").join("history"),
            scrollback: 1000,
            home: Some(self.dir.join("home")),
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        };
        let server = Server::bind(config.clone()).unwrap();
        server.set_gh(self.gh.clone());
        server.set_az(Arc::new(FakeAz {
            listing: az_listing(),
        }));
        server.set_git(self.git.clone());
        self.guard.serve(server);
        Client::new(&config.socket)
    }
}

fn code(e: ClientError) -> (ErrorCode, String) {
    match e {
        ClientError::Server { code, message } => (code, message),
        other => panic!("not a server error: {other:?}"),
    }
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn names(list: &RepoListResult) -> Vec<(&str, bool, bool)> {
    list.repos
        .iter()
        .map(|r| (r.name.as_str(), r.cloned, r.archived))
        .collect()
}

#[test]
fn github_list_marks_cloned_missing_and_archived() {
    let env = Env::new(None);
    let client = env.start();
    let list = client.list_repos(path(&env.gh_root)).unwrap();
    assert_eq!(list.provider, "github");
    assert_eq!(
        names(&list),
        [
            ("app", false, false),
            ("old", false, true),
            ("web", false, false)
        ]
    );
    assert_eq!(list.repos[2].description.as_deref(), Some("The site"));
    assert!(list.repos[0].description.is_none());

    let done = client.clone_repo(path(&env.gh_root), "web").unwrap();
    assert!(done.cloned);
    assert_eq!(Path::new(&done.path), env.gh_root.join("web"));
    let list = client.list_repos(path(&env.gh_root)).unwrap();
    assert_eq!(
        names(&list),
        [
            ("app", false, false),
            ("old", false, true),
            ("web", true, false)
        ]
    );
    assert_eq!(
        list.repos[2].cloned_path.as_deref(),
        Some(done.path.as_str())
    );
    assert_eq!(
        env.gh.calls.lock().unwrap().last().unwrap()[..3],
        ["repo", "list", "acme"].map(String::from)
    );
}

#[test]
fn a_clone_in_a_renamed_directory_counts_as_cloned() {
    let env = Env::new(None);
    let client = env.start();
    client.clone_repo(path(&env.gh_root), "app").unwrap();
    std::fs::rename(env.gh_root.join("app"), env.gh_root.join("my-app")).unwrap();
    let list = client.list_repos(path(&env.gh_root)).unwrap();
    assert_eq!(
        list.repos[0].cloned_path.as_deref(),
        Some(path(&env.gh_root.join("my-app")))
    );
}

#[test]
fn cloning_twice_reports_the_existing_clone() {
    let env = Env::new(None);
    let client = env.start();
    assert!(client.clone_repo(path(&env.gh_root), "app").unwrap().cloned);
    let again: RepoCloneResult = client.clone_repo(path(&env.gh_root), "app").unwrap();
    assert!(!again.cloned);
    let clones = env
        .gh
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c[1] == "clone")
        .count();
    assert_eq!(clones, 1);
}

#[test]
fn a_foreign_target_stops_the_clone_with_its_path() {
    let env = Env::new(None);
    let client = env.start();
    let target = env.gh_root.join("app");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("mine.txt"), "mine").unwrap();
    let (c, m) = code(client.clone_repo(path(&env.gh_root), "app").unwrap_err());
    assert_eq!(c, ErrorCode::Conflict);
    assert!(m.contains(path(&target)), "{m}");
    assert_eq!(
        std::fs::read_to_string(target.join("mine.txt")).unwrap(),
        "mine"
    );
    assert!(env.gh.calls.lock().unwrap().iter().all(|c| c[1] != "clone"));

    // A clone of another repository is as foreign.
    std::fs::remove_dir_all(&target).unwrap();
    client.clone_repo(path(&env.gh_root), "web").unwrap();
    std::fs::rename(env.gh_root.join("web"), &target).unwrap();
    let (c, m) = code(client.clone_repo(path(&env.gh_root), "app").unwrap_err());
    assert_eq!(c, ErrorCode::Conflict);
    assert!(m.contains(path(&target)) && m.contains("not of"), "{m}");
}

#[test]
fn an_archived_or_unknown_repository_is_not_cloned() {
    let env = Env::new(None);
    let client = env.start();
    for name in ["old", "nope", "../x", ""] {
        let (c, _) = code(client.clone_repo(path(&env.gh_root), name).unwrap_err());
        assert_eq!(c, ErrorCode::InvalidParams, "{name:?}");
    }
    assert!(!env.gh_root.exists());
}

#[test]
fn an_unknown_root_is_not_found() {
    let env = Env::new(None);
    let client = env.start();
    let (c, m) = code(client.list_repos("/nowhere").unwrap_err());
    assert_eq!(c, ErrorCode::NotFound);
    assert!(m.contains("/nowhere"), "{m}");
    let (c, _) = code(client.clone_repo("/nowhere", "app").unwrap_err());
    assert_eq!(c, ErrorCode::NotFound);
}

#[test]
fn azure_list_and_clone_with_an_unsafe_name_made_safe() {
    let env = Env::new(None);
    let client = env.start();
    let list = client.list_repos(path(&env.az_root)).unwrap();
    assert_eq!(list.provider, "azure-devops");
    assert_eq!(
        names(&list),
        [
            ("gone", false, true),
            ("My App!", false, false),
            ("svc", false, false)
        ]
    );
    assert_eq!(list.repos[1].folder, "My-App");
    assert_eq!(list.repos[2].folder, "svc");

    let done = client.clone_repo(path(&env.az_root), "My App!").unwrap();
    assert_eq!(Path::new(&done.path), env.az_root.join("My-App"));
    let call = env.git.calls.lock().unwrap()[0].clone();
    assert_eq!(call[..2], ["clone", "--"].map(String::from));
    assert_eq!(
        call[2],
        "https://dev.azure.com/org/My%20Proj/_git/My%20App!"
    );
    assert!(!call[2].contains('@'), "no credential in the URL");
    let list = client.list_repos(path(&env.az_root)).unwrap();
    assert_eq!(
        names(&list),
        [
            ("gone", false, true),
            ("My App!", true, false),
            ("svc", false, false)
        ]
    );

    let (c, _) = code(client.clone_repo(path(&env.az_root), "gone").unwrap_err());
    assert_eq!(c, ErrorCode::InvalidParams);
}

#[test]
fn an_authentication_failure_shows_gits_message_and_the_hint_without_a_retry() {
    let env = Env::new(Some(
        "fatal: Authentication failed for 'https://dev.azure.com/org/My%20Proj/_git/svc'",
    ));
    let client = env.start();
    let (c, m) = code(client.clone_repo(path(&env.az_root), "svc").unwrap_err());
    assert_eq!(c, ErrorCode::Internal);
    assert!(m.contains("Authentication failed"), "{m}");
    assert!(
        m.contains("az login") && m.contains("credential helper"),
        "{m}"
    );
    assert_eq!(env.git.calls.lock().unwrap().len(), 1, "no retry");
    assert!(!env.az_root.join("svc").exists());
}
