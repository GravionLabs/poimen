//! What the server builds per profile; no sandbox runs here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use poimen_core::gui_path;
use poimen_core::sandbox_runtime::Missing;
use serde_json::{Value, json};

use super::srt::host_of;
use super::*;

#[cfg(unix)]
mod credentials;
#[cfg(unix)]
mod wsl;

struct Dirs {
    root: PathBuf,
    env: BTreeMap<String, String>,
    hosts: Vec<String>,
    secrets: Vec<Secret>,
    _dir: tempfile::TempDir,
}

impl Dirs {
    /// A home with `.cargo` and a repository `repo` with a GitHub origin.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("home/.cargo")).unwrap();
        std::fs::create_dir_all(root.join("repo")).unwrap();
        let repo = root.join("repo");
        git(&repo, &["init", "-q"]);
        git(
            &repo,
            &["remote", "add", "origin", "git@github.com:o/r.git"],
        );
        Self {
            root,
            env: BTreeMap::new(),
            hosts: vec!["artifactory.example.com".to_owned()],
            secrets: Vec::new(),
            _dir: dir,
        }
    }

    #[cfg(unix)]
    fn path(&self, path: &str) -> String {
        self.root.join(path).display().to_string()
    }

    fn engine(&self, os: &'static str) -> SrtEngine {
        // An empty search path of its own: no `op` of this machine in the settings.
        let path = self.root.join("bin").display().to_string();
        let tmux = self.root.display().to_string();
        SrtEngine {
            os,
            home: Some(self.root.join("home")),
            settings_dir: self.root.join("state/sandbox"),
            srt: Box::new(|| Ok(PathBuf::from("/opt/srt"))),
            has_program: Box::new(|_, _| true),
            var: Box::new(move |name| match name {
                "SSH_AUTH_SOCK" => Some("/run/agent.sock".to_owned()),
                "TMUX_TMPDIR" => Some(tmux.clone()),
                "PATH" => Some(path.clone()),
                _ => None,
            }),
            windows: Default::default(),
        }
    }

    fn wrap(&self, engine: &SrtEngine, profile: Profile, cwd: &str) -> Result<Wrapped, String> {
        let argv = ["claude".to_owned(), "fix it".to_owned()];
        let cwd = self.root.join(cwd);
        let events = self.root.join("events");
        let start = SandboxStart {
            profile,
            events_dir: Some(&events),
            ..self.start(&argv, &cwd)
        };
        wrap(engine, &start)
    }

    fn start<'a>(&'a self, argv: &'a [String], cwd: &'a Path) -> SandboxStart<'a> {
        SandboxStart {
            profile: Profile::Worktree,
            id: "s1",
            argv,
            cwd,
            env: &self.env,
            harness: "claude",
            socket: Some(Path::new("/run/poimen/box/b1/s")),
            server_dir: Some(Path::new("/run/poimen")),
            root: None,
            events_dir: None,
            write: &[],
            denials: None,
            hosts: &self.hosts,
            secrets: &self.secrets,
        }
    }

    fn settings(&self, engine: &SrtEngine, profile: Profile, cwd: &str) -> Value {
        let wrapped = self.wrap(engine, profile, cwd).unwrap();
        serde_json::from_slice(&std::fs::read(&wrapped.files[0]).unwrap()).unwrap()
    }
}

fn git(dir: &Path, args: &[&str]) {
    let status = gui_path::command("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[cfg(unix)]
fn uid(path: &Path) -> u32 {
    std::os::unix::fs::MetadataExt::uid(&path.metadata().unwrap())
}

fn strings(value: &Value) -> Vec<&str> {
    let list = value.as_array().unwrap();
    list.iter().map(|v| v.as_str().unwrap()).collect()
}

#[test]
fn none_leaves_the_argv_unchanged_and_asks_no_engine() {
    let d = Dirs::new();
    let mut engine = d.engine("linux");
    engine.srt = Box::new(|| panic!("`none` looks for no srt"));
    let wrapped = d.wrap(&engine, Profile::None, "repo").unwrap();
    assert_eq!(wrapped.argv, ["claude", "fix it"]);
    assert!(wrapped.env.is_empty() && wrapped.files.is_empty());
}

#[cfg(unix)]
#[test]
fn worktree_starts_srt_with_the_settings_of_this_start() {
    let d = Dirs::new();
    let wrapped = d
        .wrap(&d.engine("linux"), Profile::Worktree, "repo")
        .unwrap();
    let settings = d.path("state/sandbox/s1.json");
    assert_eq!(
        wrapped.argv,
        [
            "/opt/srt",
            "--settings",
            &settings,
            "--",
            "claude",
            "fix it"
        ]
    );
    let added = d.root.join("repo/.git/commondir");
    assert_eq!(wrapped.files, [PathBuf::from(&settings)]);
    assert_eq!(wrapped.added, [added]);
    assert!(wrapped.removed.is_empty());
    assert_eq!(wrapped.env["RUSTC_WRAPPER"], "");
}

#[cfg(unix)]
#[test]
fn worktree_writes_and_reaches_what_the_profile_says() {
    let d = Dirs::new();
    let settings = d.settings(&d.engine("linux"), Profile::Worktree, "repo");
    assert_eq!(
        strings(&settings["filesystem"]["allowWrite"]),
        [
            d.path("repo"),
            "/tmp".to_owned(),
            d.path("home/.claude"),
            d.path("home/.claude.json"),
            d.path("events"),
            d.path("home/.cargo/registry"),
            d.path("home/.cargo/git"),
            d.path("home/.npm"),
            d.path("home/.nuget/packages"),
            d.path("home/.local/share/NuGet"),
        ]
    );
    let tmux = format!("tmux-{}", uid(&d.root));
    let tmux = d.path(&tmux);
    let ssh = poimen_client::ssh::mux::socket_dir().unwrap();
    assert_eq!(
        strings(&settings["filesystem"]["denyRead"]),
        [
            &d.path("home/.ssh"),
            &d.path("home/.aws"),
            &d.path("home/.gnupg"),
            &d.path("home/.config/op"),
            &d.path("home/.op"),
            &d.path("home/.1password"),
            "/var/run/docker.sock",
            "/run/docker.sock",
            "/tmp/.X11-unix",
            &tmux,
            ssh.to_str().unwrap(),
            "/run/agent.sock",
            "/run/poimen",
        ]
    );
    assert_eq!(
        settings["network"],
        json!({
            "allowedDomains": [
                "api.anthropic.com", "claude.ai", "console.anthropic.com",
                "platform.claude.com", "statsig.anthropic.com",
                "github.com", "api.github.com", "*.githubusercontent.com",
                "registry.npmjs.org", "crates.io", "index.crates.io",
                "static.crates.io", "api.nuget.org",
                "artifactory.example.com",
            ],
            "deniedDomains": [],
            "allowAllUnixSockets": true,
        })
    );
}

#[test]
fn the_users_hosts_are_reached_in_worktree_only() {
    let dirs = Dirs::new();
    let engine = dirs.engine("linux");
    for (profile, listed) in [(Profile::Worktree, true), (Profile::Offline, false)] {
        let settings = dirs.settings(&engine, profile, "repo");
        let hosts = strings(&settings["network"]["allowedDomains"]);
        assert_eq!(
            hosts.contains(&"artifactory.example.com"),
            listed,
            "{profile:?}"
        );
    }
}

#[test]
fn offline_reaches_the_harness_api_only() {
    let d = Dirs::new();
    let settings = d.settings(&d.engine("linux"), Profile::Offline, "repo");
    assert_eq!(
        strings(&settings["network"]["allowedDomains"]),
        [
            "api.anthropic.com",
            "claude.ai",
            "console.anthropic.com",
            "platform.claude.com",
            "statsig.anthropic.com",
        ]
    );
}

#[test]
fn macos_allows_the_one_socket_instead_of_all() {
    let d = Dirs::new();
    let settings = d.settings(&d.engine("macos"), Profile::Worktree, "repo");
    let network = &settings["network"];
    assert_eq!(network["allowUnixSockets"], json!(["/run/poimen/box/b1/s"]));
    assert_eq!(network.get("allowAllUnixSockets"), None);
}

#[cfg(unix)]
#[test]
fn macos_allows_the_real_path_of_a_socket_behind_a_link() {
    let d = Dirs::new();
    let (repo, real, link) = (
        d.root.join("repo"),
        d.root.join("real"),
        d.root.join("link"),
    );
    std::fs::create_dir_all(&real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let socket = link.join("s");
    let argv = ["claude".to_owned()];
    let wrapped = wrap(
        &d.engine("macos"),
        &SandboxStart {
            socket: Some(&socket),
            ..d.start(&argv, &repo)
        },
    )
    .unwrap();
    let settings = std::fs::read_to_string(&wrapped.files[0]).unwrap();
    let settings: Value = serde_json::from_str(&settings).unwrap();
    let real = real.canonicalize().unwrap().join("s");
    assert_eq!(settings["network"]["allowUnixSockets"], json!([real]));
}

#[test]
fn only_its_own_socket_of_the_server_is_in_reach() {
    let d = Dirs::new();
    let linux = d.settings(&d.engine("linux"), Profile::Worktree, "repo");
    let filesystem = &linux["filesystem"];
    assert!(strings(&filesystem["denyRead"]).contains(&"/run/poimen"));
    assert_eq!(filesystem["allowRead"], json!(["/run/poimen/box/b1"]));
    // Bound read-only over the hidden directory, it would be there again.
    assert!(!strings(&filesystem["denyWrite"]).contains(&"/run/poimen"));
    let macos = d.settings(&d.engine("macos"), Profile::Worktree, "repo");
    assert!(strings(&macos["filesystem"]["denyWrite"]).contains(&"/run/poimen"));
}

#[test]
fn sockets_that_start_or_type_into_programs_outside_are_hidden() {
    let d = Dirs::new();
    let mut engine = d.engine("linux");
    let path = std::env::var("PATH").unwrap();
    let tmux = d.root.join("tmux").display().to_string();
    std::fs::create_dir_all(&tmux).unwrap();
    engine.var = Box::new(move |name| match name {
        "PATH" => Some(path.clone()),
        "XDG_RUNTIME_DIR" => Some("/run/user/7".into()),
        "DBUS_SESSION_BUS_ADDRESS" => Some("unix:path=/run/bus7,guid=1;tcp:host=h".into()),
        "TMUX_TMPDIR" => Some(tmux.clone()),
        _ => None,
    });
    let settings = d.settings(&engine, Profile::Worktree, "repo");
    let hidden = strings(&settings["filesystem"]["denyRead"]);
    for path in [
        "/run/user/7/bus",
        "/run/user/7/systemd",
        "/run/bus7",
        "/tmp/.X11-unix",
    ] {
        assert!(hidden.contains(&path), "{path}: {hidden:?}");
    }
    #[cfg(unix)]
    {
        let dir = hidden.iter().find(|p| p.starts_with(&d.path("tmux/tmux-")));
        assert!(Path::new(dir.expect("tmux")).is_dir());
    }
}

#[cfg(unix)]
#[test]
fn the_shared_ssh_connections_of_poimen_are_hidden() {
    let d = Dirs::new();
    let dir = poimen_client::ssh::mux::socket_dir().unwrap();
    for profile in [Profile::Worktree, Profile::Offline] {
        let settings = d.settings(&d.engine("linux"), profile, "repo");
        let hidden = strings(&settings["filesystem"]["denyRead"]);
        assert!(hidden.contains(&dir.to_str().unwrap()), "{hidden:?}");
    }
}

#[test]
fn a_root_decided_before_is_not_looked_up_again() {
    let d = Dirs::new();
    let engine = d.engine("linux");
    let (repo, other) = (d.root.join("repo"), d.root.join("other"));
    std::fs::create_dir_all(&other).unwrap();
    let start = |root: &Path, cwd: &Path| {
        wrap(
            &engine,
            &SandboxStart {
                profile: Profile::Worktree,
                id: "s1",
                argv: &["claude".to_owned()],
                cwd,
                env: &d.env,
                harness: "claude",
                root: Some(root),
                socket: None,
                server_dir: None,
                events_dir: None,
                write: &[],
                denials: None,
                hosts: &[],
                secrets: &[],
            },
        )
    };
    assert!(start(&repo, &repo).is_ok());
    assert!(start(&repo, &other).unwrap_err().contains("replaced"));
    #[cfg(unix)]
    {
        let link = d.root.join("link");
        std::os::unix::fs::symlink(&other, &link).unwrap();
        assert!(start(&link, &link).unwrap_err().contains("replaced"));
    }
}

#[cfg(unix)]
#[test]
fn the_account_of_the_start_replaces_the_default_login() {
    let mut d = Dirs::new();
    d.env
        .insert("CLAUDE_CONFIG_DIR".into(), d.path("accounts/work"));
    let settings = d.settings(&d.engine("linux"), Profile::Worktree, "repo");
    let write = strings(&settings["filesystem"]["allowWrite"]);
    assert!(write.contains(&d.path("accounts/work").as_str()));
    assert!(!write.contains(&d.path("home/.claude").as_str()));
}

#[cfg(unix)]
#[test]
fn a_linked_worktree_commits_to_its_repository_but_cannot_add_hooks() {
    let d = Dirs::new();
    let repo = d.root.join("repo");
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "a"]);
    git(&repo, &["worktree", "add", "-q", "../wt"]);
    let settings = d.settings(&d.engine("linux"), Profile::Worktree, "wt");
    let filesystem = &settings["filesystem"];
    assert!(strings(&filesystem["allowWrite"]).contains(&d.path("repo/.git").as_str()));
    assert_eq!(
        strings(&filesystem["denyWrite"]),
        [
            d.path("repo/.git/hooks"),
            d.path("repo/.git/config"),
            d.path("repo/.git/config.worktree"),
            d.path("repo/.git/worktrees/wt/commondir"),
            d.path("repo/.git/worktrees/wt/gitdir"),
            d.path("repo/.git/worktrees/wt/config.worktree"),
            d.path("wt/.git"),
        ]
    );
    let settings = d.settings(&d.engine("macos"), Profile::Worktree, "wt");
    let deny = &settings["filesystem"]["denyWrite"];
    assert!(strings(deny).contains(&d.path("repo/.git/commondir").as_str()));

    // On Linux it is removed instead, also before the next start.
    let added = repo.join(".git/commondir");
    std::fs::write(&added, "x").unwrap();
    let wrapped = d.wrap(&d.engine("linux"), Profile::Worktree, "wt").unwrap();
    assert!(!added.exists());
    assert_eq!(wrapped.removed, vec![added.clone()]);
    assert_eq!(wrapped.added, [added]);

    // A `.git` file that names a directory which does not point back is not followed.
    std::fs::write(
        d.root.join("wt/.git"),
        format!("gitdir: {}\n", d.path("home")),
    )
    .unwrap();
    let settings = d.settings(&d.engine("linux"), Profile::Worktree, "wt");
    assert_eq!(
        strings(&settings["filesystem"]["denyWrite"]),
        [d.path("wt/.git")]
    );
}

#[cfg(unix)]
#[test]
fn a_start_is_recorded_for_the_git_calls_outside() {
    let d = Dirs::new();
    let repo = d.root.join("repo");
    git(&repo, &["init", "-q", "vendor/lib"]);
    d.settings(&d.engine("macos"), Profile::Worktree, "repo");
    // The agent makes a repository; the next start does not take it for the user's.
    git(&repo, &["init", "-q", "made"]);
    let settings = d.settings(&d.engine("macos"), Profile::Worktree, "repo");
    let deny = strings(&settings["filesystem"]["denyWrite"]);
    assert!(deny.contains(&d.path("repo/vendor/lib/.git/config").as_str()));
    let roots = poimen_core::sandbox_roots::load_from(&d.root.join("state/sandbox")).unwrap();
    assert_eq!(
        roots.common,
        [repo.join(".git"), repo.join("vendor/lib/.git")]
    );
    assert!(roots.writable(&repo.join("made/.git")));
    assert!(roots.writable(&d.root.join("home/.npm/x")));
    assert!(!roots.trusted(&repo.join("made/.git")));
}

#[test]
fn the_home_directory_is_never_the_worktree() {
    let d = Dirs::new();
    let why = d
        .wrap(&d.engine("linux"), Profile::Worktree, "home")
        .unwrap_err();
    assert!(why.contains("must stay read-only"), "{why}");
}

#[test]
fn a_missing_srt_or_program_is_named_and_windows_is_not_available() {
    let d = Dirs::new();
    let mut engine = d.engine("linux");
    engine.srt = Box::new(|| Err(Missing::NotFound));
    let why = d.wrap(&engine, Profile::Worktree, "repo").unwrap_err();
    assert_eq!(why, "srt: not found; run `poimen sandbox setup`");

    let mut engine = d.engine("linux");
    engine.has_program = Box::new(|program, _| program == "socat");
    let why = d.wrap(&engine, Profile::Offline, "repo").unwrap_err();
    assert_eq!(why, "missing bubblewrap, ripgrep (see `poimen doctor`)");

    let why = d
        .wrap(&d.engine("windows"), Profile::Worktree, "repo")
        .unwrap_err();
    assert_eq!(why, "the sandbox is not available on this system");
}

#[cfg(unix)]
#[test]
fn a_refused_start_prints_one_line_and_fails() {
    let argv = refusal("linux", Profile::Worktree, "srt: $(x) 'y' not found");
    let out = gui_path::command(&argv[0])
        .args(&argv[1..])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(126));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "poimen: not started: sandbox profile worktree: srt: $(x) 'y' not found\n"
    );
}

#[test]
fn the_windows_line_holds_no_shell_syntax() {
    let argv = refusal("windows", Profile::Worktree, "a & del (x) | b > c %d%");
    assert_eq!(argv[..3], ["cmd.exe", "/d", "/c"]);
    assert_eq!(
        argv[3],
        "echo poimen: not started: sandbox profile worktree: a  del x  b  c d & exit 126"
    );
}

#[test]
fn the_git_host_comes_from_every_form_of_a_remote() {
    for (url, host) in [
        ("https://github.com/o/r.git", Some("github.com")),
        (
            "ssh://git@ghes.example.com:22/o/r",
            Some("ghes.example.com"),
        ),
        ("git@ssh.dev.azure.com:v3/o/p/r", Some("ssh.dev.azure.com")),
        ("/srv/git/r", None),
        ("file:///srv/git/r", None),
        ("../r", None),
    ] {
        assert_eq!(host_of(url).as_deref(), host, "{url}");
    }
}

#[cfg(unix)]
#[test]
fn a_cache_that_holds_the_home_directory_is_refused() {
    let mut d = Dirs::new();
    let home = d.path("home");
    d.env.insert("NUGET_PACKAGES".to_owned(), home);
    let refused = d.wrap(&d.engine("linux"), Profile::Worktree, "repo");
    assert!(refused.unwrap_err().contains("holds the home directory"));
}

#[cfg(unix)]
#[test]
fn a_main_checkout_keeps_its_git_hooks_and_config_read_only() {
    let d = Dirs::new();
    let settings = d.settings(&d.engine("linux"), Profile::Worktree, "repo");
    assert_eq!(
        strings(&settings["filesystem"]["denyWrite"]),
        [
            d.path("repo/.git/hooks"),
            d.path("repo/.git/config"),
            d.path("repo/.git/config.worktree"),
        ]
    );
}

#[test]
fn the_engine_tells_srt_where_the_refused_hosts_go_and_offline_gets_no_user_hosts() {
    let fixture = Dirs::new();
    let engine = fixture.engine("linux");
    let argv = ["claude".to_owned()];
    for (profile, user_hosts) in [(Profile::Worktree, true), (Profile::Offline, false)] {
        let wrapped = wrap(
            &engine,
            &SandboxStart {
                profile,
                id: "s2",
                argv: &argv,
                cwd: &fixture.root.join("repo"),
                env: &fixture.env,
                harness: "claude",
                socket: Some(Path::new("/run/poimen/box/b1/s")),
                server_dir: Some(Path::new("/run/poimen")),
                root: None,
                events_dir: None,
                write: &[],
                hosts: &[],
                secrets: &[],
                denials: Some(Path::new("/state/sandbox/s2.denials")),
            },
        )
        .unwrap();
        assert_eq!(
            wrapped.env["POIMEN_SRT_DENIALS"],
            "/state/sandbox/s2.denials"
        );
        assert_eq!(
            wrapped.env.contains_key("POIMEN_SRT_USER_HOSTS"),
            user_hosts
        );
    }
}

#[test]
fn only_valid_hosts_of_the_user_reach_srt() {
    let fixture = Dirs::new();
    let argv = ["claude".to_owned()];
    let hosts = ["*.com", "localhost", "nodot", "Git.Example.com:8443"].map(str::to_owned);
    let wrapped = wrap(
        &fixture.engine("linux"),
        &SandboxStart {
            profile: Profile::Worktree,
            id: "s3",
            argv: &argv,
            cwd: &fixture.root.join("repo"),
            env: &fixture.env,
            harness: "none",
            socket: Some(Path::new("/run/poimen/box/b1/s")),
            server_dir: Some(Path::new("/run/poimen")),
            root: None,
            events_dir: None,
            write: &[],
            hosts: &hosts,
            secrets: &[],
            denials: None,
        },
    )
    .unwrap();
    let settings: Value =
        serde_json::from_slice(&std::fs::read(&wrapped.files[0]).unwrap()).unwrap();
    let domains = strings(&settings["network"]["allowedDomains"]);
    assert!(domains.contains(&"git.example.com:8443"), "{domains:?}");
    for bad in &hosts {
        assert!(!domains.contains(&bad.as_str()), "{domains:?}");
    }
}

fn secret(env: &str, hosts: &[&str]) -> Secret {
    Secret {
        reference: format!("op://v/{env}/f"),
        hosts: hosts.iter().map(|h| (*h).to_owned()).collect(),
        env: env.to_owned(),
    }
}

#[test]
fn secrets_turn_on_tls_termination_for_their_hosts_and_exclude_every_other() {
    let mut d = Dirs::new();
    d.secrets = vec![
        secret("GH_TOKEN", &["api.github.com"]),
        // Covers the user's host; a host no profile allows changes nothing.
        secret("ART_TOKEN", &["*.example.com", "unlisted.example.org"]),
    ];
    let settings = d.settings(&d.engine("linux"), Profile::Worktree, "repo");
    let network = &settings["network"];
    assert!(strings(&network["allowedDomains"]).contains(&"api.github.com"));
    // Not excluded: api.github.com and artifactory.example.com, the secrets' hosts.
    assert_eq!(
        network["tlsTerminate"],
        json!({"excludeDomains": [
            "api.anthropic.com", "claude.ai", "console.anthropic.com",
            "platform.claude.com", "statsig.anthropic.com", "github.com",
            "*.githubusercontent.com", "registry.npmjs.org", "crates.io",
            "index.crates.io", "static.crates.io", "api.nuget.org",
        ]})
    );
    // The rest of the settings stays as without secrets.
    assert_eq!(network["allowAllUnixSockets"], json!(true));
}

#[test]
fn secrets_for_no_allowed_host_leave_the_settings_without_termination() {
    let mut d = Dirs::new();
    let engine = d.engine("linux");
    let before = d.settings(&engine, Profile::Offline, "repo");
    d.secrets = vec![secret("GH_TOKEN", &["api.github.com"])];
    let after = d.settings(&engine, Profile::Offline, "repo");
    assert_eq!(after, before);
    assert_eq!(after["network"].get("tlsTerminate"), None);
}

#[test]
fn an_excluded_host_holds_for_every_port_and_a_wider_wildcard_stays_tunnelled() {
    let fixture = Dirs::new();
    let argv = ["claude".to_owned()];
    let hosts = [
        "git.example.com:8443",
        "*.jfrog.io",
        "secret.example.net:8443",
    ]
    .map(str::to_owned);
    let secrets = [secret("A", &["a.jfrog.io", "secret.example.net"])];
    let wrapped = wrap(
        &fixture.engine("linux"),
        &SandboxStart {
            profile: Profile::Worktree,
            id: "s5",
            argv: &argv,
            cwd: &fixture.root.join("repo"),
            env: &fixture.env,
            harness: "none",
            socket: Some(Path::new("/run/poimen/box/b1/s")),
            server_dir: Some(Path::new("/run/poimen")),
            root: None,
            events_dir: None,
            write: &[],
            hosts: &hosts,
            secrets: &secrets,
            denials: None,
        },
    )
    .unwrap();
    let settings: Value =
        serde_json::from_slice(&std::fs::read(&wrapped.files[0]).unwrap()).unwrap();
    // `*.jfrog.io` covers more than a.jfrog.io, so it is excluded with it; the secret's own
    // port-bound host is terminated.
    assert_eq!(
        strings(&settings["network"]["tlsTerminate"]["excludeDomains"]),
        [
            "github.com",
            "api.github.com",
            "*.githubusercontent.com",
            "registry.npmjs.org",
            "crates.io",
            "index.crates.io",
            "static.crates.io",
            "api.nuget.org",
            "git.example.com",
            "*.jfrog.io",
        ]
    );
}
