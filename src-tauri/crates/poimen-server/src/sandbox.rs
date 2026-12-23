//! Sandbox profiles for agent processes (ADR 0044). The server knows profiles; only
//! [`SrtEngine`] knows `srt`, so another engine can replace it behind [`SandboxEngine`].

mod access;
mod denials;
pub mod secrets;
mod srt;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use access::Access;
pub(crate) use access::{Open, admit, dispatch, shows, socket_of};
pub(crate) use denials::{DenialFeed, removed_text};
pub use denials::{DenialSpec, Follower, follow};
pub use poimen_core::sandbox_profile::{Profile, Secret};
pub use srt::SrtEngine;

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
    /// The directory to write instead of the one found from `cwd`: `cwd` may be in the hands of
    /// another sandboxed process.
    pub root: Option<&'a Path>,
    /// The socket the process reaches the server by ([`Access`]); none without a terminal.
    pub socket: Option<&'a Path>,
    /// The directory of the server's own socket and those of the terminals, out of reach.
    pub server_dir: Option<&'a Path>,
    /// The shared event directory the process writes to.
    pub events_dir: Option<&'a Path>,
    /// Further directories the process must write to.
    pub write: &'a [PathBuf],
    /// The file the engine appends refused hosts to, one `{"denied":…,"port":…}` per line.
    pub denials: Option<&'a Path>,
    /// The user's own hosts, reached in `worktree`.
    pub hosts: &'a [String],
    /// The user's secrets: the proxy terminates TLS for their hosts.
    pub secrets: &'a [Secret],
}

/// What to start instead.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wrapped {
    pub argv: Vec<String>,
    /// Set on top of the start's variables.
    pub env: BTreeMap<String, String>,
    /// The engine's files of this start, removed once the process ended.
    pub files: Vec<PathBuf>,
    /// Files of the repository that are not there; when the process adds one, it is removed at the
    /// end and reported ([`DenialSpec::added`]).
    pub added: Vec<PathBuf>,
    /// Those an earlier process had added, removed before this start; still to report.
    pub removed: Vec<PathBuf>,
    /// The refused hosts of this start, read as long as the process runs.
    pub denials: Option<DenialSpec>,
    /// What the process runs under.
    pub profile: Profile,
    /// The secrets the engine masks: their values go into the environment of `argv` (the
    /// engine), never into the command's ([`secrets::environment`]). A secret of the start
    /// that is not here reaches none of its hosts under the profile.
    pub secrets: Vec<Secret>,
    /// The process's way to the server; kept with its terminal.
    pub access: Option<Access>,
    /// The terminal whose sandboxed process started this one.
    pub boxed_by: Option<String>,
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
        Profile::Worktree | Profile::Offline => engine.wrap(start).map(|wrapped| Wrapped {
            profile: start.profile,
            ..wrapped
        }),
    }
}

/// The directory a process started in `cwd` works in: its worktree, else `cwd`.
pub fn root_of(cwd: &Path) -> PathBuf {
    let top = poimen_core::git::toplevel(&cwd.to_string_lossy()).map(PathBuf::from);
    let root = top.unwrap_or_else(|| cwd.to_owned());
    root.canonicalize().unwrap_or(root)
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
