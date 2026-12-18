//! Sandbox profiles for agent processes (ADR 0044). The server knows profiles; only
//! [`SrtEngine`] knows `srt`, so another engine can replace it behind [`SandboxEngine`].

mod denials;
mod network;
mod srt;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use poimen_core::git;

pub use network::Network;
pub(crate) use network::NetworkSpec;
pub use srt::SrtEngine;

/// What an agent process may do (ADR 0044).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// As the user: nothing is wrapped.
    None,
    /// Writes in its worktree, temp, its account and the package caches.
    Worktree,
    /// As `Worktree`; the network reaches the harness API only.
    Offline,
}

impl Profile {
    /// The profile named `name` in a config; `None` for an unknown name.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "none" => Some(Profile::None),
            "worktree" => Some(Profile::Worktree),
            "offline" => Some(Profile::Offline),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Profile::None => "none",
            Profile::Worktree => "worktree",
            Profile::Offline => "offline",
        }
    }
}

/// A process to start under a profile.
#[derive(Debug, Clone, Copy)]
pub struct SandboxStart<'a> {
    pub profile: Profile,
    /// Names the engine's own files of this start.
    pub id: &'a str,
    pub argv: &'a [String],
    pub cwd: &'a Path,
    /// The variables the process gets on top of the server's.
    pub env: &'a BTreeMap<String, String>,
    /// The id of the agent's harness (`claude`, `copilot`, …).
    pub harness: &'a str,
    /// The server's socket, which the process must reach.
    pub socket: &'a Path,
    /// The shared event directory the process writes to.
    pub events_dir: Option<&'a Path>,
    /// Further directories the process must write to.
    pub write: &'a [PathBuf],
    /// The loopback port of the proxy that decides the requests; `None` leaves it to the engine.
    pub proxy: Option<u16>,
}

/// What to start instead.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wrapped {
    pub argv: Vec<String>,
    /// Set on top of the start's variables.
    pub env: BTreeMap<String, String>,
    /// The engine's files of this start, removed once the process ended.
    pub files: Vec<PathBuf>,
    /// The proxy of this start, kept as long as the process runs.
    pub network: Option<Arc<Network>>,
}

pub trait SandboxEngine: Send + Sync {
    /// How to start `start` sandboxed, or the reason in one line why it cannot be; the process
    /// then does not start at all.
    fn wrap(&self, start: &SandboxStart<'_>) -> Result<Wrapped, String>;
}

/// `start` under its profile; `none` never asks an engine and leaves the command unchanged.
pub fn wrap(engine: &dyn SandboxEngine, start: &SandboxStart<'_>) -> Result<Wrapped, String> {
    match start.profile {
        Profile::None => Ok(Wrapped {
            argv: start.argv.to_vec(),
            ..Wrapped::default()
        }),
        Profile::Worktree | Profile::Offline => engine.wrap(start),
    }
}

const REGISTRIES: [&str; 5] = [
    "registry.npmjs.org",
    "crates.io",
    "index.crates.io",
    "static.crates.io",
    "api.nuget.org",
];

/// The hosts the profile reaches, without the user's own ([`poimen_core::sandbox_hosts`]).
pub fn domains(start: &SandboxStart<'_>) -> Vec<String> {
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
    }
    let mut seen = std::collections::HashSet::new();
    hosts.retain(|host| seen.insert(host.clone()));
    hosts
}

/// The host of a remote URL (`https://h/o/r`, `ssh://git@h:22/o/r`, `git@h:o/r`); `None` for a
/// local path.
fn host_of(url: &str) -> Option<String> {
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

/// The command of a terminal whose sandbox is not available: it says why and fails, so the agent
/// never runs unsandboxed instead.
pub fn refusal(os: &str, profile: Profile, reason: &str) -> Vec<String> {
    let line = format!(
        "poimen: not started: sandbox profile {}: {reason}",
        profile.name()
    );
    if os == "windows" {
        // `cmd.exe` parses the line again: nothing of it may act as syntax.
        let line: String = line
            .chars()
            .filter(|c| c.is_alphanumeric() || " .,:;_-".contains(*c))
            .collect();
        let script = format!("echo {line} & exit 126");
        return ["cmd.exe", "/d", "/c", &script].map(str::to_owned).into();
    }
    let script = r#"printf '%s\n' "$1" >&2; exit 126"#;
    ["/bin/sh", "-c", script, "sh", &line]
        .map(str::to_owned)
        .into()
}

#[cfg(test)]
mod tests;
