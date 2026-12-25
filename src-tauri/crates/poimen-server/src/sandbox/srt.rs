//! `srt` (`@anthropic-ai/sandbox-runtime`) as the sandbox engine: the settings file of a start
//! and the command that reads it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use poimen_core::sandbox_hosts::valid_host;
use poimen_core::sandbox_roots::{self, Roots};
use poimen_core::sandbox_runtime::{self, Missing};
use poimen_core::settings::config_path;
use poimen_core::wsl::{self, Hidden};
use poimen_core::{git, gui_path};
use serde_json::{Value, json};

use super::{Profile, SandboxEngine, SandboxStart, Secret, Wrapped};
use crate::store;

/// The programs `srt` needs on Linux, with the package that has each.
const LINUX_PROGRAMS: [(&str, &str); 3] = [
    ("bwrap", "bubblewrap"),
    ("socat", "socat"),
    ("rg", "ripgrep"),
];
/// Home directories no sandboxed process reads (ADR 0044): also the 1Password CLI's own
/// (`.config/op`, `.op`) and its SSH agent's socket (`.1password`).
const SECRET_DIRS: [&str; 6] = [".ssh", ".aws", ".gnupg", ".config/op", ".op", ".1password"];
const REGISTRIES: [&str; 5] = [
    "registry.npmjs.org",
    "crates.io",
    "index.crates.io",
    "static.crates.io",
    "api.nuget.org",
];

type FindSrt = dyn Fn() -> Result<PathBuf, Missing> + Send + Sync;
type HasProgram = dyn Fn(&str, &str) -> bool + Send + Sync;
type Var = dyn Fn(&str) -> Option<String> + Send + Sync;

/// `srt` with what it reads of the machine; tests replace each.
pub struct SrtEngine {
    /// [`std::env::consts::OS`].
    pub os: &'static str,
    pub home: Option<PathBuf>,
    /// Where the settings files go; no sandboxed process may write there.
    pub settings_dir: PathBuf,
    /// The `srt` to run ([`sandbox_runtime::find`]).
    pub srt: Box<FindSrt>,
    /// Whether the program (first argument) is on the search path (second).
    pub has_program: Box<HasProgram>,
    /// A variable of the server's environment.
    pub var: Box<Var>,
    /// What a sandbox hides of Windows in WSL ([`wsl::hidden`]).
    pub windows: Hidden,
}

impl SrtEngine {
    /// The engine of this machine.
    pub fn system(home: Option<PathBuf>, settings_dir: PathBuf) -> Self {
        let read = |path: &Path| std::fs::read_to_string(path).ok();
        let var = |name: &str| std::env::var(name).ok();
        Self::on(std::env::consts::OS, home, settings_dir, &read, &var)
    }

    /// The engine of a machine whose system files and variables `read` and `var` give.
    pub(super) fn on(
        os: &'static str,
        home: Option<PathBuf>,
        settings_dir: PathBuf,
        read: &wsl::ReadFile<'_>,
        var: &wsl::Var<'_>,
    ) -> Self {
        Self {
            os,
            home,
            settings_dir,
            srt: Box::new(|| sandbox_runtime::find().map(|srt| srt.path)),
            has_program: Box::new(|program, path| {
                gui_path::resolve_program(program, path).is_some()
            }),
            var: Box::new(|name| std::env::var(name).ok()),
            windows: if os == "linux" {
                wsl::hidden(read, var)
            } else {
                Hidden::default()
            },
        }
    }

    /// The variable the process will see: the start's, else the server's.
    fn var(&self, start: &SandboxStart<'_>, name: &str) -> Option<String> {
        let own = start.env.get(name).cloned();
        own.or_else(|| (self.var)(name))
            .filter(|value| !value.is_empty())
    }

    fn require_dependencies(&self, start: &SandboxStart<'_>) -> Result<(), String> {
        if self.os != "linux" {
            return Ok(());
        }
        let path = self.var(start, "PATH").unwrap_or_else(gui_path::child_path);
        let missing: Vec<&str> = LINUX_PROGRAMS
            .iter()
            .filter(|(program, _)| !(self.has_program)(program, &path))
            .map(|(_, package)| *package)
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        Err(format!(
            "missing {} (see `poimen doctor`)",
            missing.join(", ")
        ))
    }

    /// The directory the agent works in: its worktree, else `cwd`. Refused when writing it
    /// would open the whole home directory.
    fn worktree(&self, start: &SandboxStart<'_>, home: &Path) -> Result<PathBuf, String> {
        let dir = match start.root {
            // Decided before: a link put in its place, or a `cwd` that left it, opens nothing.
            Some(root) if canonical(root) == root && canonical(start.cwd).starts_with(root) => {
                root.to_owned()
            }
            Some(root) => return Err(format!("{} was replaced", root.display())),
            None => super::root_of(start.cwd),
        };
        if canonical(home).starts_with(&dir) {
            return Err(holds_home(&dir));
        }
        Ok(dir)
    }

    /// The directories of the harness's login: the account's (ADR 0031), else the default ones.
    fn account_dirs(&self, start: &SandboxStart<'_>, home: &Path) -> Vec<PathBuf> {
        let (variable, defaults): (&str, &[&str]) = match start.harness {
            "claude" => ("CLAUDE_CONFIG_DIR", &[".claude", ".claude.json"]),
            "codex" => ("CODEX_HOME", &[".codex"]),
            "copilot" => ("COPILOT_HOME", &[".copilot"]),
            "gemini" => ("", &[".gemini"]),
            "opencode" => ("", &[".config/opencode", ".local/share/opencode"]),
            _ => ("", &[]),
        };
        match self.var(start, variable) {
            Some(dir) => vec![PathBuf::from(dir)],
            None => defaults.iter().map(|d| home.join(d)).collect(),
        }
    }

    /// The package caches of cargo, npm and NuGet.
    fn caches(&self, start: &SandboxStart<'_>, home: &Path) -> Vec<PathBuf> {
        let dir = |name: &str, fallback: &str| {
            self.var(start, name)
                .map_or_else(|| home.join(fallback), PathBuf::from)
        };
        let cargo = dir("CARGO_HOME", ".cargo");
        vec![
            cargo.join("registry"),
            cargo.join("git"),
            dir("npm_config_cache", ".npm"),
            dir("NUGET_PACKAGES", ".nuget/packages"),
            home.join(".local/share/NuGet"),
        ]
    }

    /// The sockets and directories of sockets that reach outside the sandbox: Docker and Podman,
    /// the SSH agent, the session bus and systemd (which start programs), tmux and X11 (which
    /// type into others), and the connections to remote machines.
    fn hidden_sockets(&self, start: &SandboxStart<'_>) -> Vec<PathBuf> {
        let mut sockets = vec![
            PathBuf::from("/var/run/docker.sock"),
            PathBuf::from("/run/docker.sock"),
        ];
        if let Some(dir) = self.var(start, "XDG_RUNTIME_DIR") {
            let names = ["docker.sock", "podman", "bus", "systemd"];
            sockets.extend(names.map(|name| Path::new(&dir).join(name)));
        }
        let bus = self.var(start, "DBUS_SESSION_BUS_ADDRESS");
        sockets.extend(bus.iter().flat_map(|all| {
            let addresses = all.split(';').filter_map(|a| a.strip_prefix("unix:path="));
            addresses.map(|a| PathBuf::from(a.split(',').next().unwrap_or(a)))
        }));
        sockets.push(PathBuf::from("/tmp/.X11-unix"));
        sockets.extend(tmux_dir(
            self.var(start, "TMUX_TMPDIR").as_deref(),
            self.home.as_deref(),
        ));
        // poimen's open ssh connections: a command through one runs on the remote machine.
        sockets.extend(poimen_client::ssh::mux::socket_dir());
        let docker = self.var(start, "DOCKER_HOST");
        sockets.extend(
            docker
                .as_deref()
                .and_then(|host| host.strip_prefix("unix://"))
                .map(PathBuf::from),
        );
        sockets.extend(self.var(start, "SSH_AUTH_SOCK").map(PathBuf::from));
        sockets
    }

    /// The 1Password CLI on the process's search path, also where its link leads: the secrets
    /// are read outside the sandbox only.
    fn op_program(&self, start: &SandboxStart<'_>) -> Vec<PathBuf> {
        let path = self.var(start, "PATH").unwrap_or_else(gui_path::child_path);
        let Some(op) = gui_path::resolve_program("op", &path) else {
            return Vec::new();
        };
        let real = canonical(&op);
        if real == op { vec![op] } else { vec![op, real] }
    }

    /// The files of the git directory `common` that name programs or another configuration, for
    /// git outside the sandbox: also the user's own.
    fn git_programs(&self, common: &Path) -> Vec<PathBuf> {
        let mut files = vec![
            common.join("hooks"),
            common.join("config"),
            common.join("config.worktree"),
        ];
        if self.absent(common).is_none() {
            files.push(common.join("commondir"));
        }
        let worktrees = std::fs::read_dir(common.join("worktrees"));
        let mut worktrees: Vec<PathBuf> = (worktrees.into_iter().flatten().flatten())
            .map(|entry| entry.path())
            .collect();
        worktrees.sort();
        for dir in worktrees {
            files.extend(["commondir", "gitdir", "config.worktree"].map(|name| dir.join(name)));
        }
        files
    }

    /// The file of `common` that belongs to [`Wrapped::added`].
    fn absent(&self, common: &Path) -> Option<PathBuf> {
        let file = common.join("commondir");
        (self.os == "linux" && file.symlink_metadata().is_err()).then_some(file)
    }

    /// The settings of `start` and the secrets they mask; the files to remove at its end go to
    /// `added`, those removed before it to `removed`.
    fn settings(
        &self,
        start: &SandboxStart<'_>,
        home: &Path,
        added: &mut Vec<PathBuf>,
        removed: &mut Vec<PathBuf>,
    ) -> Result<(Value, Vec<Secret>), String> {
        let worktree = self.worktree(start, home)?;
        let mut write = vec![worktree.clone(), PathBuf::from("/tmp")];
        write.extend(self.var(start, "TMPDIR").map(PathBuf::from));
        let common = linked_git_dir(&worktree);
        write.extend(common.clone());
        let mut owned = self.account_dirs(start, home);
        owned.extend(start.events_dir.map(Path::to_owned));
        owned.extend(start.write.iter().cloned());
        let caches = self.caches(start, home);
        // A write path is bound back over the hidden drive, so none may lie under it.
        let mut writable = write.iter().chain(&owned).chain(&caches);
        if let Some(dir) = writable.find(|d| self.windows.holding(&canonical(d)).is_some()) {
            return Err(format!(
                "{} is on a Windows drive, which the sandbox hides in WSL; \
                 move it into the WSL file system",
                dir.display()
            ));
        }
        // `srt` leaves out what does not exist, so the directories are made first.
        for dir in &owned {
            let file = dir.extension().is_some_and(|e| e == "json");
            if !file {
                std::fs::create_dir_all(dir)
                    .map_err(|e| format!("{} cannot be created: {e}", dir.display()))?;
            }
        }
        write.append(&mut owned);
        for cache in caches {
            if cache.parent().is_some_and(Path::is_dir) {
                let _ = std::fs::create_dir_all(&cache);
            }
            write.push(cache);
        }
        // These come partly from the environment: none may open the home directory.
        let home_dir = canonical(home);
        // The fixed `/tmp` is left out: it is in every profile.
        let mut chosen = write.iter().filter(|d| *d != Path::new("/tmp"));
        if let Some(dir) = chosen.find(|d| home_dir.starts_with(canonical(d))) {
            return Err(holds_home(dir));
        }
        // Not left to `srt`'s own list: `config` also names the host of the next run.
        let unwritten = |e| format!("the sandbox record cannot be written: {e}");
        *removed = sandbox_roots::remove_added(&self.settings_dir).map_err(unwritten)?;
        let known = sandbox_roots::load_from(&self.settings_dir)?;
        let trusted = sandbox_roots::trusted_repositories(&known, &worktree, common.as_deref());
        let mut deny_write: Vec<PathBuf> = (trusted.iter())
            .flat_map(|dir| self.git_programs(dir))
            .collect();
        if worktree.join(".git").is_file() {
            deny_write.push(worktree.join(".git"));
        }
        added.extend(trusted.iter().filter_map(|dir| self.absent(dir)));
        // Before the process starts: git outside then never opens what it may write as it is.
        let roots = Roots {
            common: trusted,
            write: write.clone(),
        };
        crate::sealed::record_roots(&self.settings_dir, &worktree, roots, added.clone())
            .map_err(unwritten)?;

        let mut deny_read: Vec<PathBuf> = SECRET_DIRS.iter().map(|d| home.join(d)).collect();
        deny_read.extend(self.op_program(start));
        deny_read.extend(self.windows.paths.iter().cloned());
        let allowed = domains(start);
        let exclude = tls_exclude(&allowed, start.secrets);
        let given = credentials(
            &allowed,
            exclude.as_deref().unwrap_or_default(),
            start.secrets,
        );
        let mut network = json!({
            "allowedDomains": allowed,
            "deniedDomains": [],
        });
        if let Some(exclude) = exclude {
            network["tlsTerminate"] = json!({ "excludeDomains": exclude });
        }
        if self.os == "linux" {
            // seccomp cannot filter sockets by path, and the poimen socket is needed; single
            // sockets are hidden instead.
            network["allowAllUnixSockets"] = json!(true);
            deny_read.extend(self.hidden_sockets(start));
        } else {
            // Seatbelt compares real paths, and the default place of the socket is below the link
            // `/var`. By its directory: the socket itself may not be there yet.
            let real = |socket: &Path| match (socket.parent(), socket.file_name()) {
                (Some(dir), Some(name)) => canonical(dir).join(name),
                _ => socket.to_owned(),
            };
            network["allowUnixSockets"] = json!(start.socket.map(real).as_slice());
        }
        let mut allow_read = Vec::new();
        if let Some(dir) = start.server_dir {
            let dir = canonical(dir);
            // Hidden with everything in it, so nothing the process needs may be there.
            if let Some(inside) = write.iter().find(|w| canonical(w).starts_with(&dir)) {
                return Err(format!(
                    "{} is in {}, the directory of poimen's sockets",
                    inside.display(),
                    dir.display()
                ));
            }
            if self.os == "linux" {
                // Also the sockets of the terminals and of other sandboxes, which take input.
                let own = start.socket.and_then(Path::parent);
                allow_read.extend(own.map(canonical));
                deny_read.push(dir);
            } else {
                // Sockets are allowed by path there; none may be put in the place of another.
                deny_write.push(dir);
            }
        }
        let mut settings = json!({
            "network": network,
            "filesystem": {
                "denyRead": deny_read,
                "allowRead": allow_read,
                "allowWrite": write,
                "denyWrite": deny_write,
            },
        });
        if !given.is_empty() {
            // `srt` reads each value from its own environment, gives the command a placeholder
            // and sets the value into requests to the hosts of the entry only.
            let vars: Vec<Value> = (given.iter())
                .map(|(secret, hosts)| {
                    json!({ "name": secret.env, "mode": "mask", "injectHosts": hosts })
                })
                .collect();
            settings["credentials"] = json!({ "envVars": vars });
        }
        let given = given
            .into_iter()
            .map(|(secret, _)| secret.clone())
            .collect();
        Ok((settings, given))
    }
}

impl SandboxEngine for SrtEngine {
    fn wrap(&self, start: &SandboxStart<'_>) -> Result<Wrapped, String> {
        if self.os == "windows" {
            return Err(Missing::Unsupported.to_string());
        }
        let srt = (self.srt)().map_err(|why| match why {
            Missing::Unsupported => why.to_string(),
            _ => format!("srt: {why}; run `poimen sandbox setup`"),
        })?;
        self.require_dependencies(start)?;
        let home = self
            .home
            .as_deref()
            .ok_or("the home directory is not known")?;
        let (mut added, mut removed) = (Vec::new(), Vec::new());
        let (settings, secrets) = self.settings(start, home, &mut added, &mut removed)?;
        let file = self.settings_dir.join(format!("{}.json", start.id));
        crate::sealed::writing(&file)
            .and_then(|_writing| {
                std::fs::create_dir_all(&self.settings_dir)?;
                store::write_private(&file, settings.to_string().as_bytes())
            })
            .map_err(|e| format!("the sandbox settings cannot be written: {e}"))?;
        let mut argv = vec![
            srt.to_string_lossy().into_owned(),
            "--settings".into(),
            file.to_string_lossy().into_owned(),
            "--".into(),
        ];
        if let Some(name) = self.windows.var {
            // `env` takes a first word with `=` for an assignment, also after `--`.
            if start
                .argv
                .first()
                .is_some_and(|program| program.contains('='))
            {
                return Err(format!("{} names no program", start.argv[0]));
            }
            // Unset inside the sandbox; an empty value is not the same as none.
            argv.extend(["env", "-u", name, "--"].map(str::to_owned));
        }
        argv.extend_from_slice(start.argv);
        // An sccache server is not reachable from the sandbox's own network, and cargo
        // takes an empty wrapper for none, also over its config file.
        let mut env = BTreeMap::from([("RUSTC_WRAPPER".to_owned(), String::new())]);
        // Read by poimen's own `srt` (`scripts/srt/entry.mjs`), which the command does not
        // inherit; another `srt` of the version restricts the same and reports nothing.
        if let Some(denials) = start.denials {
            let text = |path: &Path| path.to_string_lossy().into_owned();
            env.insert("POIMEN_SRT_DENIALS".to_owned(), text(denials));
            if start.profile == Profile::Worktree {
                env.insert("POIMEN_SRT_USER_HOSTS".to_owned(), text(&config_path(home)));
            }
        }
        if let Some(secret) = secrets.iter().find(|s| env.contains_key(&s.env)) {
            let _ = std::fs::remove_file(&file);
            return Err(format!(
                "secret {}: {} is a variable of the sandbox itself",
                secret.reference, secret.env
            ));
        }
        Ok(Wrapped {
            argv,
            env,
            files: vec![file],
            added,
            removed,
            profile: start.profile,
            secrets,
            ..Wrapped::default()
        })
    }
}

fn holds_home(dir: &Path) -> String {
    format!(
        "{} holds the home directory, which must stay read-only",
        dir.display()
    )
}

/// The directory of tmux's sockets. Made when absent, as tmux itself would: a path that does not
/// exist cannot be hidden, and a tmux started later would be in reach.
#[cfg(unix)]
fn tmux_dir(base: Option<&str>, home: Option<&Path>) -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let user = home?.metadata().ok()?.uid();
    let dir = Path::new(base.unwrap_or("/tmp")).join(format!("tmux-{user}"));
    let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
    Some(dir)
}

#[cfg(not(unix))]
fn tmux_dir(_: Option<&str>, _: Option<&Path>) -> Option<PathBuf> {
    None
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

/// The common git directory of a linked worktree, which commits write to. A sandboxed process could
/// rewrite the worktree's `.git` file, so the directory counts only when it points back here and is
/// not in the worktree itself.
fn linked_git_dir(worktree: &Path) -> Option<PathBuf> {
    let link = std::fs::read_to_string(worktree.join(".git")).ok()?;
    let admin = worktree.join(link.strip_prefix("gitdir:")?.trim());
    let back = std::fs::read_to_string(admin.join("gitdir")).ok()?;
    if canonical(&admin.join(back.trim())) != canonical(&worktree.join(".git")) {
        return None;
    }
    let admin = canonical(&admin);
    let common = admin.parent()?.parent()?.to_owned();
    let plausible = admin.parent()?.ends_with("worktrees") && !common.starts_with(worktree);
    (plausible && common.join("objects").is_dir()).then_some(common)
}

/// The hosts the profile reaches.
fn domains(start: &SandboxStart<'_>) -> Vec<String> {
    let api: &[&str] = match start.harness {
        "claude" => &[
            "api.anthropic.com",
            "claude.ai",
            "console.anthropic.com",
            "platform.claude.com",
            "statsig.anthropic.com",
        ],
        "codex" => &["api.openai.com", "auth.openai.com", "chatgpt.com"],
        "copilot" => &["api.github.com", "github.com", "*.githubcopilot.com"],
        "gemini" => &[
            "generativelanguage.googleapis.com",
            "cloudcode-pa.googleapis.com",
            "oauth2.googleapis.com",
        ],
        "opencode" => &["api.anthropic.com", "api.openai.com", "opencode.ai"],
        _ => &[],
    };
    let mut hosts: Vec<String> = api.iter().map(|h| (*h).to_owned()).collect();
    if start.profile == Profile::Worktree {
        let cwd = start.cwd.to_string_lossy();
        let origin = git::origin_url(&cwd).and_then(|url| host_of(&url));
        match origin.as_deref() {
            Some("github.com") => hosts.extend(
                ["github.com", "api.github.com", "*.githubusercontent.com"].map(str::to_owned),
            ),
            Some(host) => hosts.push(host.to_owned()),
            None => {}
        }
        hosts.extend(REGISTRIES.map(str::to_owned));
        // `--allow-host` can be typed by hand, and one bad entry makes `srt` refuse all.
        let own = start.hosts.iter().filter_map(|h| valid_host(h).ok());
        hosts.extend(own);
    }
    let mut seen = std::collections::HashSet::new();
    hosts.retain(|host| seen.insert(host.clone()));
    hosts
}

/// `network.tlsTerminate.excludeDomains` for the hosts of the secrets: `srt` terminates every
/// allowed host it does not exclude, so all others are excluded. `None`, and so no termination
/// and no CA in the sandbox, when no allowed host is one of theirs.
fn tls_exclude<'a>(allowed: &'a [String], secrets: &[Secret]) -> Option<Vec<&'a str>> {
    let theirs: Vec<&str> = (secrets.iter().flat_map(|s| &s.hosts))
        .map(String::as_str)
        .collect();
    let mut exclude: Vec<&str> = Vec::new();
    let mut terminated = false;
    for host in allowed.iter().map(|entry| without_port(entry)) {
        if theirs.iter().any(|secret| covers(secret, host)) {
            terminated = true;
        } else if !exclude.contains(&host) {
            // A wildcard wider than a secret's host excludes that host too: tunnelled is the
            // side that intercepts nothing it should not.
            exclude.push(host);
        }
    }
    terminated.then_some(exclude)
}

/// `excludeDomains` and `injectHosts` take no port: an entry holds for every port of its host.
fn without_port(entry: &str) -> &str {
    entry.split_once(':').map_or(entry, |(host, _)| host)
}

/// Each secret the proxy can set into requests, with the allowed and terminated hosts it is
/// for. A secret none of whose hosts is terminated is left out: `srt` refuses to mask what it
/// could never inject, and its value would reach the command unmasked.
fn credentials<'a>(
    allowed: &[String],
    exclude: &[&str],
    secrets: &'a [Secret],
) -> Vec<(&'a Secret, Vec<String>)> {
    let mut out = Vec::new();
    for secret in secrets {
        let mut hosts: Vec<String> = Vec::new();
        for host in allowed.iter().map(|entry| without_port(entry)) {
            let theirs = secret.hosts.iter().any(|own| covers(own, host));
            let tunnelled = exclude.iter().any(|excluded| covers(excluded, host));
            if theirs && !tunnelled && !hosts.iter().any(|h| h == host) {
                hosts.push(host.to_owned());
            }
        }
        if !hosts.is_empty() {
            out.push((secret, hosts));
        }
    }
    out
}

/// Whether every host the pattern `inner` matches is matched by `outer` (`*.d` matches the names
/// below `d`, not `d` itself).
fn covers(outer: &str, inner: &str) -> bool {
    match outer.strip_prefix("*.") {
        Some(base) => {
            let below = inner.strip_prefix("*.").unwrap_or(inner);
            below.ends_with(&format!(".{base}")) || inner == outer
        }
        None => outer == inner,
    }
}

/// The host of a remote URL (`https://h/o/r`, `ssh://git@h:22/o/r`, `git@h:o/r`); `None` for a
/// local path.
pub(super) fn host_of(url: &str) -> Option<String> {
    let url = url.trim();
    let authority = match url.split_once("://") {
        Some(("file", _)) => return None,
        Some((_, rest)) => rest.split('/').next()?,
        None => url
            .split_once(':')
            .map(|(a, _)| a)
            .filter(|a| !a.contains('/'))?,
    };
    let host = authority.rsplit('@').next()?.split(':').next()?;
    let valid = host.contains('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    valid.then(|| host.to_ascii_lowercase())
}
